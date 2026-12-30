//! The Master Rack DSP processor for OpenRB-F38.
//!
//! Provides optional post-master processing, in this signal order:
//! - Input trim
//! - 6-band parametric mastering EQ (low shelf, four bells with Q, high shelf; each band works on
//!   the stereo signal, the mid or the side), low and high cut filters (12/24 dB/oct), output gain,
//!   with the sub-clean infrasonic high-pass filter (24 dB/oct, 20-40 Hz) at its input (task-235)
//! - Stereo management (bass mono maker with a 24 dB/oct crossover + stereo width 0..200%)
//! - Vinyl simulator (off by default): wow and flutter, crackle, hiss and rumble from a fixed-seed
//!   generator (renders are repeatable), and a choice of four cartridges
//! - F38-BCSH bitcrusher (off by default): sample rate and bit depth reduction, in three modes
//!   (hard steps, highs only, rounded sine steps), with mix and level
//! - ORB-Rotary rotary speaker (off by default): tube preamp, crossover, spinning horn and drum
//!   with inertia, Doppler, two microphones (see `rotary.rs`)
//! - Tape / transformer saturation (first-order antiderivative anti-aliased, level compensated)
//! - Master bus compressor (VCA style: log-domain detector, soft knee, program-dependent auto
//!   release, adjustable sidechain high-pass, parallel mix)
//! - ORB-ClassComp stereo compressor (off by default): input and output gain, soft knee switch,
//!   ratio up to ∞:1, adaptive release, sidechain key filter with SOLO (see `classcomp.rs`)
//! - Lookahead brickwall limiter and maximizer (smoothed gain, true-peak estimate)
//! - Metering: peak, gain reduction, momentary and short-term loudness (LUFS), phase correlation
//!
//! Each unit is a module (`modules.rs`, docs/modular_rack.md section 1) that owns its state,
//! with up to [`MAX_COPIES`] copies of each kind and [`MAX_MODULES`] in the rack. The modules,
//! their order and the audio cables between them are a patch ([`RackPatch`], `patch.rs`;
//! insert, move and remove auto-route, hand cables may re-route), compiled off the audio thread
//! into a [`RunPlan`] that [`MasterRack`] runs in slices of up to 32 samples, from the fixed
//! MASTER IN (the input trim) to MASTER OUT and METERS. The default patch is the order above,
//! cabled in series, and sounds as the fixed chain did. [`RackSettings`] holds the POWER, a
//! bank of settings per instance, the patch and the CV cables; [`MasterRack::update`] takes a
//! [`RackUpdate`] in real time (a plan change ducks the output, docs/modular_rack.md 6.3).
//!
//! Third-party modules (`ext.rs`, docs/third_party_modules.md section 2) are modules the engine
//! does not know: prepared instances of the trait [`ExtModule`] that come and go with the
//! updates, in slots of their own.
//!
//! Every knob and switch has a stable key, a range and a curve in the parameter registry
//! ([`params`]), which also holds the CV input rule ([`params::apply_cv`]).
//!
//! # Modulation
//!
//! ORB-LFO2000 (`lfo.rs`, [`LfoUnitSettings`]) runs two LFOs whose CV outputs are patched
//! with cables ([`RackCvPatch`] in [`RackSettings::cv`]) into the controls of the
//! registry. Per control block of [`LFO_BLOCK`] samples (a grid from the start of the
//! render) the rack computes the LFOs, builds an effective copy of the settings with
//! [`params::apply_cv`] on each patched control (the user's settings are never written); only
//! the filters whose parameters moved are computed again. With no cable the audio is the one of
//! the panel's settings, sample for sample as without the unit. A synced LFO follows the song
//! position and tempo the caller sets per call ([`MasterRack::song_ticks`],
//! [`MasterRack::song_tempo`]).
//!
//! # Bypass Rule
//!
//! By default, `settings.active` is false. When false, audio passes through completely
//! untouched with zero latency and zero modification.
//!
//! # Real-time rules
//!
//! [`MasterRack::process_stereo`] and [`MasterRack::update`] never allocate: every buffer is a
//! fixed-size array (the module slots and the port buffers are reserved on the heap by
//! [`MasterRack::new`]), and the boxes of the updates and of the third-party instances go back to
//! the caller ([`MasterRack::take_spent`]). Moving a control does not click (`moving.rs` measures
//! it): the gains are smoothed per sample, the filters' knobs glide (`glide.rs`) and the switches
//! fade ([`OnFade`]).
//!
//! # Latency
//!
//! A limiter in the path delays the audio by [`LOOKAHEAD_SAMPLES`] samples, a vinyl unit by
//! [`VINYL_DELAY`], an ORB-Rotary by [`ROTARY_DELAY`] and a third-party module by its own
//! [`ExtShape::latency`]; every other module is zero-latency.
//! The rack's latency is the delay of the audio at MASTER OUT's input, summed along the cables
//! (see [`MasterRack::latency_samples`], docs/modular_rack.md 5). Where parallel paths (from a
//! splitter) join at a mixer, each input waits on a compensation line until the latest one
//! arrives, and ORB-ClassComp's key waits as long as its audio input. When a switch changes the
//! rack's latency while the audio plays, every one of those waits crosses from the old to the
//! new one in the same 10 ms ([`Crossing`]).

use std::f64::consts::{LN_2, PI};

use crate::frame::Route;

mod classcomp;
#[cfg(test)]
mod equivalence;
mod ext;
mod glide;
#[cfg(test)]
// the frozen copy's API is unused in part, and its `to_norm`/`from_norm` were public API
// (exempt from clippy's naming lint) where they came from
#[allow(dead_code, unused_imports, clippy::wrong_self_convention)]
mod legacy;
mod lfo;
mod modules;
#[cfg(test)]
mod moving;
pub mod params;
mod patch;
mod rotary;

pub use classcomp::{
    CLASSCOMP_KEY_HZ, CLASSCOMP_RATIO_INF, CLASSCOMP_SOFT_KNEE_DB, ClassCompSettings, KeySource,
};
pub use ext::{
    EXT_SLOTS, ExtFault, ExtHold, ExtId, ExtInfo, ExtInfoError, ExtIo, ExtMeter, ExtModule,
    ExtReason, ExtSettings, ExtShape, ExtSlot, ExtSlots, ExtStatus, ExtStop, ExtTransport,
    MAX_EXT_CONTROLS, MAX_EXT_LATENCY, MAX_EXT_METERS, MAX_EXT_OUTPUTS, RackClock,
};
use ext::{ExtPaths, ExtRack};
use glide::{Filter, Glide, Section, Shape, Tone, glide_k, slow_glide_k};
pub use lfo::{
    CV_DEFAULT_TRIM, CvCable, CvOutput, CvPatch, CvSource, LFO_BLOCK, LFO_LAG_MAX_S,
    LFO_RATE_MAX_HZ, LFO_RATE_MIN_HZ, LFO_SEED, LFO_SHUFFLE_MAX, LfoSettings, LfoUnitSettings,
    PatchError, RackCvCable, RackCvPatch, SYNC_DIVISIONS, SYNC_QUARTER, SyncDivision,
    TICKS_PER_BAR, Waveform,
};
use modules::{
    BitcrushModule, ClassCompModule, CompressorModule, EqModule, LfoModule, LimiterModule,
    MasterInModule, MetersModule, MixerModule, ModuleAcc, OutAcc, Path, RackModule, RotaryModule,
    SILENCE, SaturationModule, SliceCtx, SplitterModule, StereoModule, VinylModule, run_module,
};
pub use modules::{SLICE, StereoBuf};
use params::{CvHold, CvTarget};
use patch::Spent;
pub use patch::{
    CLASSCOMP_KEY_IN, DEFAULT_PATCH, ExtPlace, MACHINE_STEP, MACHINES, MASTER_IN_KEY808,
    MASTER_IN_KEY909, MASTER_IN_MIX, MAX_BUFS, MAX_COPIES, MAX_INPUTS, MAX_MODULES, MAX_OUTPUTS,
    MAX_PATH_LATENCY, MAX_STEPS, ModuleKind, ModuleRef, NODES, PortRef, RackPatch, RackSettings,
    RackUpdate, Routed, RunPlan, SPLITTER_OUT_A, SPLITTER_OUT_B, Step, TAP_STEP,
};
pub use rotary::{
    AUTO_JITTER_S, AUTO_MAX_S, AUTO_MIN_S, DRUM_FAST_HZ, DRUM_SLOW_HZ, HORN_FAST_HZ, HORN_SLOW_HZ,
    ROTARY_DELAY, RotarySettings, RotorSpeed, trim_factor,
};

const SAMPLE_RATE: f64 = 44_100.0;
/// The limiter's lookahead, in samples (about 1.45 ms at 44.1 kHz).
pub const LOOKAHEAD_SAMPLES: usize = 64;
/// The true-peak estimator rates a sample `ISP_DELAY` samples after it arrived, because its
/// interpolator needs the samples that follow.
const ISP_DELAY: usize = 5;
/// Taps of the 4x true-peak interpolator: 6 on each side of the interval it rates.
const ISP_TAPS: usize = 12;
/// The window of the limiter's minimum and average filters. The audio is delayed by
/// `LIMITER_WINDOW + ISP_DELAY - 1 = LOOKAHEAD_SAMPLES`, which is what makes the gain reach its
/// full reduction exactly when the peak it was computed for is at the output.
const LIMITER_WINDOW: usize = LOOKAHEAD_SAMPLES - ISP_DELAY + 1;
const EPSILON: f64 = 1e-12;
/// Highest frequency an EQ filter is placed at (Hz): keeps the filters stable near Nyquist.
const EQ_MAX_HZ: f64 = 19_800.0;
/// Number of bands of the parametric EQ: low shelf, four bells, high shelf.
pub const EQ_BANDS: usize = 6;
/// Time constant of the parameter smoothers, in seconds.
const SMOOTH_SECONDS: f64 = 0.010;
/// Sub-block length of the loudness meter: 100 ms.
const LUFS_SUB_BLOCK: usize = 4_410;
/// Completed 100 ms sub-blocks the loudness meter keeps (the 3 s short-term window).
const LUFS_RING: usize = 30;
/// Loudness meter floor in LUFS.
const LUFS_FLOOR: f64 = -70.0;
/// The length of a compensation line (docs/modular_rack.md 5.6): ORB-ClassComp's key line and
/// each input line of the mixer and of a third-party module, above the longest path a patch can
/// have ([`MAX_PATH_LATENCY`]).
const COMP_LINE: usize = 8192;
const _: () = assert!(MAX_PATH_LATENCY + SLICE < COMP_LINE);
// the built-in modules alone never reach the limit: no patch of theirs is refused for it
const _: () =
    assert!(MAX_COPIES * (VINYL_DELAY + ROTARY_DELAY + LOOKAHEAD_SAMPLES) < MAX_PATH_LATENCY);
/// The duck of a plan change (docs/modular_rack.md 6.3): this many samples fade out with the
/// old plan, then as many fade in with the new one.
pub const SWAP_FADE: usize = 64;
/// Peak level of the sine whose RMS the saturator keeps unchanged (about -10 dBFS), so turning
/// Drive up adds harmonics without making the program louder.
const SAT_REFERENCE: f64 = 0.3;

/// Settings for the Sub-Clean infrasonic filter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SubCleanSettings {
    pub enabled: bool,
    /// Cutoff frequency in Hz (20.0, 25.0, 30.0, 40.0). Default 25.0.
    pub cutoff_hz: f32,
}

impl Default for SubCleanSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            cutoff_hz: 25.0,
        }
    }
}

/// Which signal an EQ band works on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EqTarget {
    /// Both channels (left and right) alike.
    #[default]
    Stereo,
    /// The sum (center) only: `(L + R) / 2`.
    Mid,
    /// The difference (sides) only: `(L - R) / 2`.
    Side,
}

/// One band of the parametric EQ. Band 0 is a low shelf, bands 1 to 4 are bells and band 5 is a
/// high shelf (see [`EQ_BANDS`]); for a shelf `q` is the shelf's Q (0.71 is the classic slope).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EqBand {
    pub enabled: bool,
    /// Frequency in Hz (20.0 to 20000.0).
    pub freq: f32,
    /// Gain in dB (-12.0 to +12.0).
    pub gain_db: f32,
    /// Q factor (0.3 to 10.0).
    pub q: f32,
    pub target: EqTarget,
}

/// A high-pass (low cut) or low-pass (high cut) filter of the EQ.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CutSettings {
    pub enabled: bool,
    /// Cutoff frequency in Hz.
    pub freq: f32,
    /// 24 dB/oct when true, 12 dB/oct when false.
    pub steep: bool,
}

/// Settings for the parametric mastering EQ.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MasterEqSettings {
    pub enabled: bool,
    /// High-pass, 20.0 to 400.0 Hz. Default 20 Hz, off.
    pub low_cut: CutSettings,
    /// Low-pass, 3000.0 to 20000.0 Hz. Default 20 kHz, off.
    pub high_cut: CutSettings,
    /// Low shelf, four bells, high shelf.
    pub bands: [EqBand; EQ_BANDS],
    /// Gain after the EQ in dB (-12.0 to +12.0).
    pub output_db: f32,
}

impl Default for MasterEqSettings {
    fn default() -> Self {
        let band = |freq: f32, q: f32| EqBand {
            enabled: true,
            freq,
            gain_db: 0.0,
            q,
            target: EqTarget::Stereo,
        };
        Self {
            enabled: true,
            low_cut: CutSettings {
                enabled: false,
                freq: 20.0,
                steep: false,
            },
            high_cut: CutSettings {
                enabled: false,
                freq: 20_000.0,
                steep: false,
            },
            bands: [
                band(80.0, 0.71),
                band(250.0, 1.0),
                band(900.0, 1.0),
                band(3_000.0, 1.0),
                band(6_500.0, 1.0),
                band(11_000.0, 0.71),
            ],
            output_db: 0.0,
        }
    }
}

/// Settings for stereo width and bass mono sum.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StereoSettings {
    pub enabled: bool,
    /// Frequencies below this are collapsed to mono (60.0 to 150.0 Hz).
    pub bass_mono_freq: f32,
    pub bass_mono_enabled: bool,
    /// Stereo width for mids/highs (0.0 = mono, 1.0 = normal, 2.0 = 200% wide).
    pub width: f32,
}

impl Default for StereoSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            bass_mono_freq: 100.0,
            bass_mono_enabled: true,
            width: 1.0,
        }
    }
}

/// Settings for analog tape / transformer saturation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SaturationSettings {
    pub enabled: bool,
    /// Drive amount (0.0 to 10.0). 0.0 is subtle, 5.0 is warm, 10.0 is driven.
    pub drive: f32,
    /// Warmth (0.0 to 1.0): balance between even (warm) and odd (bright) harmonics.
    pub warmth: f32,
    /// Dry/Wet mix (0.0 to 1.0).
    pub mix: f32,
}

impl Default for SaturationSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            drive: 2.0,
            warmth: 0.7,
            mix: 0.5,
        }
    }
}

/// Settings for the VCA Master Bus Compressor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BusCompressorSettings {
    pub enabled: bool,
    /// Threshold in dB (-30.0 to 0.0).
    pub threshold_db: f32,
    /// Compression ratio (1.5 to 10.0).
    pub ratio: f32,
    /// Attack time in ms (0.1 to 30.0).
    pub attack_ms: f32,
    /// Release time in ms (50.0 to 800.0, or negative for Auto: program dependent).
    pub release_ms: f32,
    /// Sidechain high-pass filter so the bass does not pump the whole mix.
    pub sidechain_hpf: bool,
    /// Sidechain high-pass cutoff in Hz (20.0 to 300.0). Default 90.0.
    pub sidechain_hz: f32,
    /// Make-up gain in dB (0.0 to 15.0).
    pub makeup_db: f32,
    /// Parallel compression mix (0.0 = Dry, 1.0 = Wet).
    pub mix: f32,
    /// Soft knee width in dB (0.0 = hard knee, up to 12.0).
    pub knee_db: f32,
}

impl Default for BusCompressorSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            threshold_db: -12.0,
            ratio: 2.0,
            attack_ms: 10.0,
            release_ms: 200.0,
            sidechain_hpf: true,
            sidechain_hz: 90.0,
            makeup_db: 2.0,
            mix: 1.0,
            knee_db: 6.0,
        }
    }
}

/// Settings for the lookahead brickwall limiter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LimiterSettings {
    pub enabled: bool,
    /// Input drive boost in dB (0.0 to +12.0).
    pub boost_db: f32,
    /// Output ceiling in dB (-1.0 to -0.1 dBTP).
    pub ceiling_db: f32,
    /// Release time in ms (10.0 to 200.0).
    pub release_ms: f32,
    /// Also look for the peaks between the samples (4x cubic interpolation).
    pub true_peak: bool,
    /// Round off the peaks before the brickwall stage ([`soft_clip`]): the limiter then has
    /// less to pull down, and the loud parts get a warmer, denser edge.
    pub soft_clip: bool,
    /// How much of the range below the ceiling the soft clip bends (0.0 to 1.0).
    pub soft_clip_amount: f32,
}

impl Default for LimiterSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            boost_db: 0.0,
            ceiling_db: -0.1,
            release_ms: 50.0,
            true_peak: true,
            soft_clip: false,
            soft_clip_amount: 0.5,
        }
    }
}

/// The limiter's soft clip: `x` is untouched below the knee `ceiling * (1 - 0.7 * amount)`,
/// and above it bends on a tanh curve toward `ceiling`, which it never reaches. The slope is 1
/// at the knee, so the curve has no corner; with `amount` 0 it is the identity.
pub fn soft_clip(x: f64, ceiling: f64, amount: f64) -> f64 {
    let knee = ceiling * (1.0 - 0.7 * amount.clamp(0.0, 1.0));
    let a = x.abs();
    if a <= knee || ceiling <= knee {
        return x;
    }
    let room = ceiling - knee;
    let y = knee + room * ((a - knee) / room).tanh();
    y.copysign(x)
}

/// The pickup cartridge the vinyl unit plays through: an EQ curve, a light saturation, and the
/// color the record's noise gets from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Cartridge {
    /// Classic moving magnet: warm mids, soft highs.
    #[default]
    MovingMagnet,
    /// Moving coil: more detail and air.
    MovingCoil,
    /// A cheap ceramic cartridge (a portable player): narrow band, pushed mids, some grit.
    Ceramic,
    /// A 78 rpm shellac record: a very narrow band (about 300 Hz to 5 kHz) and much noise.
    Shellac,
}

impl Cartridge {
    /// Every cartridge, in the order of the unit's selector.
    pub const ALL: [Cartridge; 4] = [
        Cartridge::MovingMagnet,
        Cartridge::MovingCoil,
        Cartridge::Ceramic,
        Cartridge::Shellac,
    ];

    /// The cartridge's voicing.
    fn voice(self) -> CartridgeVoice {
        let v = |hp_hz, lp_hz, peak_hz, peak_db, peak_q, drive, noise| CartridgeVoice {
            hp_hz,
            lp_hz,
            peak_hz,
            peak_db,
            peak_q,
            drive,
            noise,
        };
        match self {
            Cartridge::MovingMagnet => v(25.0, 15_000.0, 2_500.0, 1.5, 0.8, 0.15, 1.0),
            Cartridge::MovingCoil => v(20.0, 19_000.0, 9_000.0, 2.0, 0.7, 0.05, 0.9),
            Cartridge::Ceramic => v(120.0, 7_000.0, 1_500.0, 5.0, 1.2, 0.6, 1.3),
            Cartridge::Shellac => v(300.0, 5_000.0, 1_800.0, 3.0, 1.0, 0.4, 2.0),
        }
    }
}

/// What a [`Cartridge`] does to the sound.
#[derive(Debug, Clone, Copy)]
struct CartridgeVoice {
    /// The low end it does not reach (a 12 dB/oct high-pass), Hz.
    hp_hz: f64,
    /// Where its highs roll off (a 12 dB/oct low-pass), Hz.
    lp_hz: f64,
    /// Its resonance: a bell's frequency, gain and Q.
    peak_hz: f64,
    peak_db: f64,
    peak_q: f64,
    /// Its saturation (0 is clean).
    drive: f64,
    /// How much it brings out the record's noise.
    noise: f64,
}

/// Settings for the vinyl simulator: the record's noise (crackle, hiss, rumble), the turntable's
/// wow and flutter, the cartridge, and the wear of the record.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VinylSettings {
    /// Off by default, also in a rack that is on: a preset without the unit sounds as before.
    pub enabled: bool,
    pub cartridge: Cartridge,
    /// The crackle's level (0.0 to 1.0).
    pub crackle: f32,
    /// How many crackles (0.0 to 1.0: about 2 to 120 a second).
    pub density: f32,
    /// The groove's hiss (0.0 to 1.0).
    pub hiss: f32,
    /// The motor's rumble (0.0 to 1.0).
    pub rumble: f32,
    /// The slow pitch drift, once per turn of the record (0.0 to 1.0: up to 1.2 %, about 20
    /// cents, on a 1.5 power curve).
    pub wow: f32,
    /// The fast pitch wobble, 6.2 and 10.7 Hz (0.0 to 1.0: up to 0.6 %, same curve).
    pub flutter: f32,
    /// The record's age (0.0 to 1.0): more noise, fewer highs, more flutter and grit.
    pub wear: f32,
    /// The record's speed: 45 rpm when true, 33 1/3 when false (the wow's rate).
    pub rpm45: bool,
    /// Dry/wet mix (0.0 to 1.0).
    pub mix: f32,
}

impl Default for VinylSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            cartridge: Cartridge::MovingMagnet,
            crackle: 0.4,
            density: 0.4,
            hiss: 0.25,
            rumble: 0.2,
            wow: 0.35,
            flutter: 0.3,
            wear: 0.2,
            rpm45: false,
            mix: 1.0,
        }
    }
}

/// The F38-BCSH bitcrusher's three ways of crushing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CrushMode {
    /// The whole signal: sample and hold at the RATE, a hard staircase of 2^BITS steps.
    #[default]
    Bitcrush,
    /// Only what is above [`HIGH_CRUSH_HZ`]: the bass stays clean and solid.
    HighCrush,
    /// A rounded staircase (`x - sin(2 pi x / step) * step / 2 pi`): softer, fewer harsh
    /// harmonics than the hard steps.
    SineCrush,
}

impl CrushMode {
    pub const ALL: [CrushMode; 3] = [Self::Bitcrush, Self::HighCrush, Self::SineCrush];
}

/// The crossover of [`CrushMode::HighCrush`], in Hz.
pub const HIGH_CRUSH_HZ: f64 = 250.0;
/// The lowest and the highest sample rate of the bitcrusher's RATE, in Hz.
pub const CRUSH_MIN_HZ: f64 = 1_000.0;
pub const CRUSH_MAX_HZ: f64 = SAMPLE_RATE;

/// Settings for the F38-BCSH bitcrusher: sample rate and bit depth reduction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BitcrushSettings {
    /// Off by default, also in a rack that is on: a preset without the unit sounds as before.
    pub enabled: bool,
    pub mode: CrushMode,
    /// The sample rate it holds the signal at (0.0 to 1.0: 44.1 kHz down to 1 kHz, on an
    /// exponential curve).
    pub rate: f32,
    /// The bit depth (1.0 to 16.0; fractional depths step smoothly between the whole ones).
    pub bits: f32,
    /// Dry/wet mix (0.0 to 1.0).
    pub mix: f32,
    /// Output level of the unit, in dB (-24.0 to +6.0).
    pub level_db: f32,
}

impl Default for BitcrushSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: CrushMode::Bitcrush,
            rate: 0.35,
            bits: 8.0,
            mix: 0.5,
            level_db: 0.0,
        }
    }
}

impl BitcrushSettings {
    /// The sample rate the RATE knob holds the signal at, in Hz.
    pub fn rate_hz(&self) -> f64 {
        let t = (self.rate as f64).clamp(0.0, 1.0);
        CRUSH_MAX_HZ * (CRUSH_MIN_HZ / CRUSH_MAX_HZ).powf(t)
    }
}

/// Quantizes `x` to `levels` steps over -1..1, hard (a staircase) or rounded (sine crush).
pub fn crush_sample(x: f64, levels: f64, sine: bool) -> f64 {
    let step = 2.0 / levels.max(2.0);
    if sine {
        x - (2.0 * PI * x / step).sin() * step / (2.0 * PI)
    } else {
        (x / step).round() * step
    }
}

/// The range of MASTER IN's TRIM in dB (task-265); the rack itself does not clamp it.
pub const INPUT_TRIM_MIN_DB: f32 = -24.0;
/// The top of MASTER IN's TRIM.
pub const INPUT_TRIM_MAX_DB: f32 = 3.0;
/// What MASTER IN's PAD takes off the input while it is on, in dB, on top of TRIM (task-268).
pub const INPUT_PAD_DB: f32 = 10.0;

/// The mixer's channels.
pub const MIXER_CHANNELS: usize = 4;
/// The bottom of a mixer channel's LEVEL: off, an exact zero gain (docs/modular_rack.md 1.5).
pub const MIXER_OFF_DB: f32 = -60.0;
/// The top of a mixer channel's LEVEL.
pub const MIXER_MAX_DB: f32 = 6.0;

/// One channel of the 4-channel mixer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MixerChannel {
    /// LEVEL in dB, [`MIXER_OFF_DB`] (off) to [`MIXER_MAX_DB`].
    pub level_db: f32,
    /// PAN as a balance, -1.0 (left only) to 1.0 (right only); 0.0 passes both sides whole.
    pub pan: f32,
}

impl Default for MixerChannel {
    fn default() -> Self {
        Self {
            level_db: 0.0,
            pan: 0.0,
        }
    }
}

impl MixerChannel {
    /// The channel's gains on the left and the right side: the level (an exact 0.0 at
    /// [`MIXER_OFF_DB`] and below, exactly 1.0 at 0 dB) times the balance
    /// `min(1, 1 - pan)` and `min(1, 1 + pan)` (both exactly 1.0 centered).
    pub fn gains(&self) -> [f64; 2] {
        let db = self.level_db as f64;
        let g = if db <= MIXER_OFF_DB as f64 {
            0.0
        } else {
            10.0f64.powf(db / 20.0)
        };
        let p = (self.pan as f64).clamp(-1.0, 1.0);
        [g * (1.0 - p).min(1.0), g * (1.0 + p).min(1.0)]
    }
}

/// The 4-channel mixer's settings: LEVEL and PAN per channel (task-213).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MixerSettings {
    pub ch: [MixerChannel; MIXER_CHANNELS],
}

/// The settings of one instance of each unit: a bank of [`RackSettings`] (docs/modular_rack.md
/// 7.1), and the single-bank panel of orb-ui and the `.rbr` versions 1 and 2
/// ([`RackSettings::from_panel`]).
///
/// `active` and `cables` are the panel's only: the rack reads the POWER and the CV cables from
/// [`RackSettings`], never from a bank (they leave this type once orb-ui holds
/// [`RackSettings`], task-206/207).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MasterRackSettings {
    /// Global Master Power: false = Bypass (100% clean ReBirth original).
    pub active: bool,
    /// Pre-gain / input trim in dB ([`INPUT_TRIM_MIN_DB`] to [`INPUT_TRIM_MAX_DB`]).
    pub input_trim_db: f32,
    /// MASTER IN's PAD: [`INPUT_PAD_DB`] off the input, on top of the trim. Off by default.
    pub input_pad: bool,
    pub sub_clean: SubCleanSettings,
    pub eq: MasterEqSettings,
    pub stereo: StereoSettings,
    pub vinyl: VinylSettings,
    pub bitcrush: BitcrushSettings,
    pub rotary: RotarySettings,
    pub saturation: SaturationSettings,
    pub compressor: BusCompressorSettings,
    pub classcomp: ClassCompSettings,
    pub limiter: LimiterSettings,
    /// The 4-channel mixer (task-213).
    pub mixer: MixerSettings,
    /// ORB-LFO2000: two LFOs (CV only, no audio).
    pub lfo: LfoUnitSettings,
    /// The CV cables from ORB-LFO2000's outputs into the controls (none by default).
    pub cables: CvPatch,
}

impl Default for MasterRackSettings {
    fn default() -> Self {
        Self {
            lfo: LfoUnitSettings::default(),
            cables: CvPatch::default(),
            active: false, // MUST BE FALSE BY DEFAULT FOR ALL RBS FILES
            input_trim_db: 0.0,
            input_pad: false,
            sub_clean: SubCleanSettings::default(),
            eq: MasterEqSettings::default(),
            stereo: StereoSettings::default(),
            vinyl: VinylSettings::default(),
            bitcrush: BitcrushSettings::default(),
            rotary: RotarySettings::default(),
            saturation: SaturationSettings::default(),
            compressor: BusCompressorSettings::default(),
            classcomp: ClassCompSettings::default(),
            limiter: LimiterSettings::default(),
            mixer: MixerSettings::default(),
        }
    }
}

/// The ON switches whose units delay the audio (the vinyl unit, ORB-Rotary, the limiter).
const DELAY_SWITCH_KEYS: [&str; 3] = ["vinyl.enabled", "rotary.enabled", "limiter.enabled"];

/// Per kind and instance, whether a CV cable of `cv` drives the instance's ON switch, for the
/// kinds that delay the audio. Such a module stays in the path while the cable switches it
/// off (its dry signal goes through the same delay), so a cable never moves the timeline: the
/// rack's latency, the sidechain key's delay and the export's compensation stay put
/// (docs/modular_rack.md 5.3).
fn on_cabled(cv: &RackCvPatch) -> [[bool; MAX_COPIES]; ModuleKind::COUNT] {
    let mut cabled = [[false; MAX_COPIES]; ModuleKind::COUNT];
    for to in cv.cables().filter_map(|c| c.to.param()) {
        let key = to.id().key();
        for (kind, k) in [ModuleKind::Vinyl, ModuleKind::Rotary, ModuleKind::Limiter]
            .into_iter()
            .zip(DELAY_SWITCH_KEYS)
        {
            cabled[kind.index()][to.inst() as usize] |= key == k;
        }
    }
    cabled
}

/// Per bank, whether a cable of `cv` goes into one of its controls.
fn modulated_banks(cv: &RackCvPatch) -> [bool; MAX_COPIES] {
    let mut modulated = [false; MAX_COPIES];
    for to in cv.cables().filter_map(|c| c.to.param()) {
        modulated[to.inst() as usize] = true;
    }
    modulated
}

/// The timeline of a plan (docs/modular_rack.md 5.1 to 5.3): per step, whether its module is
/// in the path, `A`, the latency of the audio at its inputs (ORB-ClassComp's key waits that
/// long, 5.2), and per input `d = A - L_in`, how long that input waits on its compensation
/// line so that paths of different latency meet in time (only where paths join, at the
/// mixer, at a third-party module with several inputs and at an ORB-ClassComp with a cable in
/// its KEY IN); and the rack's latency, `L_in(MASTER OUT)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Timeline {
    in_path: [bool; MAX_STEPS],
    at_input: [usize; MAX_STEPS],
    delay: [[usize; MAX_INPUTS]; MAX_STEPS],
    latency: usize,
}

/// The timeline the rack runs, and the change to another one (task-270).
///
/// The ACTIVE of a delaying unit, switched by hand, adds or takes away its delay: the audio
/// after it, the other inputs of a mixer below and an ORB-ClassComp's key would all jump to
/// another moment. Instead they cross together, in [`ON_FADE`] samples, from where the old
/// timeline has them to where the new one does. (A duck, as a plan change's, would be 3 ms of
/// silence.) A change that comes during a crossing waits for its end.
#[derive(Debug, Clone, Default)]
struct Crossing {
    /// The timeline in use, or the new one during a crossing. `None` before the first sample
    /// and after a plan change, which ducks: the next timeline is taken at once.
    now: Option<Timeline>,
    /// The old one during a crossing.
    old: Option<Timeline>,
    /// The samples left of the crossing.
    left: usize,
}

impl Crossing {
    /// Forgets the timeline: the next one is taken without a crossing.
    fn forget(&mut self) {
        *self = Self::default();
    }

    /// Whether the rack runs another timeline than `want`.
    fn differs(&self, want: &Timeline) -> bool {
        self.now.as_ref() != Some(want)
    }

    /// Starts a slice of `n` samples; `want` is the timeline to go to, if it differs. During a
    /// crossing `share` takes the new timeline's share of each sample.
    fn slice(&mut self, want: &mut Option<&Timeline>, n: usize, share: &mut [f64; SLICE]) {
        if self.left == 0 {
            if self.old.is_some() {
                self.old = None;
            }
            if let Some(&want) = want.take() {
                self.old = self.now.replace(want);
                self.left = if self.old.is_some() { ON_FADE } else { 0 };
            }
        }
        if self.left > 0 {
            for (i, s) in share[..n].iter_mut().enumerate() {
                *s = fade_curve((ON_FADE - self.left + i + 1).min(ON_FADE));
            }
            self.left = self.left.saturating_sub(n);
        }
    }

    /// What step `s` of the plan does with its delay.
    fn path(&self, s: usize) -> Path {
        match self.both(|t| t.in_path[s]) {
            [true, true] => Path::In,
            [true, false] => Path::Leaving,
            [false, true] => Path::Entering,
            [false, false] => Path::Out,
        }
    }

    /// The old and the new value of `f` (equal at rest).
    fn both<T: Copy + Default>(&self, f: impl Fn(&Timeline) -> T) -> [T; 2] {
        let new = self.now.as_ref().map_or_else(T::default, &f);
        [self.old.as_ref().map_or(new, &f), new]
    }
}

impl Timeline {
    /// `ext` says where the third-party slots are ([`ExtRack::paths`]).
    fn new(
        plan: &RunPlan,
        banks: &[MasterRackSettings; MAX_COPIES],
        cv: &RackCvPatch,
        ext: ExtPaths,
    ) -> Self {
        let cabled = on_cabled(cv);
        let mut t = Timeline {
            in_path: [false; MAX_STEPS],
            at_input: [0; MAX_STEPS],
            delay: [[0; MAX_INPUTS]; MAX_STEPS],
            latency: 0,
        };
        // `L_out` per step; a step's outputs all have the same (the splitter's two)
        let mut l_out = [0usize; MAX_STEPS];
        for (s, step) in plan.steps().iter().enumerate() {
            let m = step.module;
            // `A`: the largest latency over the inputs with a cable, and each one's wait
            // (a machine comes with no latency)
            let l_in = step.inputs.map(|i| {
                i.map(|(src, _)| match src {
                    MACHINE_STEP | TAP_STEP => 0,
                    _ => l_out[src as usize],
                })
            });
            let mut a = l_in.iter().flatten().copied().max().unwrap_or(0);
            let (in_path, latency) = match plan.ext(m.inst).filter(|_| m.kind == ModuleKind::Ext) {
                Some(shape) => {
                    if ext.present >> m.inst & 1 == 0 {
                        // no instance, so no lines either: the main input passes as it comes
                        a = l_in[0].unwrap_or(0);
                    }
                    (ext.in_path >> m.inst & 1 != 0, shape.latency())
                }
                None => {
                    let i = m.inst as usize;
                    let on_cabled = cabled[m.kind.index()][i];
                    (m.kind.in_path(&banks[i], on_cabled), m.kind.latency())
                }
            };
            for (d, l) in t.delay[s].iter_mut().zip(l_in) {
                *d = l.map_or(0, |l| a.saturating_sub(l));
            }
            t.in_path[s] = in_path;
            t.at_input[s] = a;
            l_out[s] = a + if in_path { latency } else { 0 };
            if m.kind == ModuleKind::MasterOut {
                t.latency = a;
            }
        }
        t
    }
}

/// Live feedback metrics from the master rack.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MasterRackMeters {
    /// Input peaks (linear) of the last block, after the input trim.
    pub input_peak_l: f32,
    pub input_peak_r: f32,
    /// Output peaks (linear) of the last block.
    pub output_peak_l: f32,
    pub output_peak_r: f32,
    /// Output RMS levels (linear) of the last block, for the VU mode of the output meter.
    pub output_rms_l: f32,
    pub output_rms_r: f32,
    /// Largest compressor gain reduction of the last block, in dB (positive).
    pub compressor_gr_db: f32,
    /// Largest limiter gain reduction of the last block, in dB (positive).
    pub limiter_gr_db: f32,
    /// Momentary loudness (about 400 ms) of the output, in LUFS.
    pub lufs_momentary: f32,
    /// Short-term loudness (about 3 s) of the output, in LUFS.
    pub lufs_short: f32,
    /// Stereo phase correlation of the output, -1.0 (out of phase) to +1.0 (mono).
    pub correlation: f32,
    /// Where the vinyl unit's record is in its turn (0.0 to 1.0), for the spinning record.
    pub vinyl_turn: f32,
    /// Peak (linear) of the bitcrusher's crushed signal in the last block, for its LEDs.
    pub crush_peak: f32,
    /// Largest ORB-ClassComp gain reduction of the last block, in dB (positive).
    pub classcomp_gr_db: f32,
    /// Where ORB-Rotary's horn and drum are in their turn (0.0 to 1.0), for the spinning rotors.
    pub rotary_horn: f32,
    pub rotary_drum: f32,
    /// Whether ORB-Rotary's rotors head for the fast speed (the lever, or the automatic switch
    /// when it is on), for the lever.
    pub rotary_fast: bool,
    /// ORB-LFO2000: each LFO's output in the last control block (-1.0 to 1.0, after LEVEL and
    /// LAG; 0 when off), for its LEDs, and the LFO 1+2 sum jack's.
    pub lfo: [f32; 2],
    pub lfo_sum: f32,
    /// Per output jack ([`CvOutput::index`]), its cable's control and that control's
    /// effective normalized value (0.0 to 1.0 on its curve) in the last control block, for
    /// the rings on the front knobs. `None` for a jack without a cable.
    pub cv: [Option<CvMeter>; CvOutput::COUNT],
    /// Each module instance's meters (docs/modular_rack.md 1.5). The fields above that are a
    /// module's (`compressor_gr_db`, `limiter_gr_db`, `vinyl_turn`, `crush_peak`,
    /// `classcomp_gr_db`, `rotary_*`, `lfo`, `lfo_sum`, `cv`) are those of the lowest-numbered
    /// instance of its kind in the rack (their defaults when there is none).
    pub modules: ModuleMeters,
}

/// The meters of every module instance: per kind, an array by instance (`[0]` is #1). An
/// instance that is not in the rack reads its default.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModuleMeters {
    /// Largest gain reduction of the last block, in dB (positive).
    pub compressor_gr_db: [f32; MAX_COPIES],
    pub classcomp_gr_db: [f32; MAX_COPIES],
    pub limiter_gr_db: [f32; MAX_COPIES],
    /// Peak (linear) of the bitcrusher's crushed signal in the last block.
    pub crush_peak: [f32; MAX_COPIES],
    /// Where the vinyl unit's record is in its turn (0.0 to 1.0).
    pub vinyl_turn: [f32; MAX_COPIES],
    pub rotary: [RotaryMeter; MAX_COPIES],
    pub lfo: [LfoMeter; MAX_COPIES],
    /// The third-party modules', by slot. Their status is up to date in bypass too.
    pub ext: [ExtMeter; EXT_SLOTS],
}

impl Default for ModuleMeters {
    fn default() -> Self {
        Self {
            compressor_gr_db: [0.0; MAX_COPIES],
            classcomp_gr_db: [0.0; MAX_COPIES],
            limiter_gr_db: [0.0; MAX_COPIES],
            crush_peak: [0.0; MAX_COPIES],
            vinyl_turn: [0.0; MAX_COPIES],
            rotary: [RotaryMeter::default(); MAX_COPIES],
            lfo: [LfoMeter::default(); MAX_COPIES],
            ext: [ExtMeter::default(); EXT_SLOTS],
        }
    }
}

/// One ORB-Rotary's rotors ([`MasterRackMeters::rotary_horn`] and the fields after it).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RotaryMeter {
    pub horn: f32,
    pub drum: f32,
    pub fast: bool,
}

impl Default for RotaryMeter {
    fn default() -> Self {
        Self {
            horn: 0.0,
            drum: 0.25,
            fast: false,
        }
    }
}

/// One ORB-LFO2000's outputs ([`MasterRackMeters::lfo`], `lfo_sum` and `cv`): `cv` by its own
/// output jack ([`CvOutput::index`]), the cables out of this instance ([`RackSettings::cv`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LfoMeter {
    pub out: [f32; 2],
    pub sum: f32,
    pub cv: [Option<CvMeter>; CvOutput::COUNT],
}

impl Default for LfoMeter {
    fn default() -> Self {
        Self {
            out: [0.0; 2],
            sum: 0.0,
            cv: [None; CvOutput::COUNT],
        }
    }
}

/// A modulated control in [`MasterRackMeters::cv`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CvMeter {
    /// The control and its instance, or its third-party slot.
    pub to: CvTarget,
    /// The effective value's position on the control's curve (0.0 to 1.0).
    pub norm: f32,
}

impl Default for MasterRackMeters {
    fn default() -> Self {
        Self {
            lfo: [0.0; 2],
            lfo_sum: 0.0,
            cv: [None; CvOutput::COUNT],
            input_peak_l: 0.0,
            input_peak_r: 0.0,
            output_peak_l: 0.0,
            output_peak_r: 0.0,
            output_rms_l: 0.0,
            output_rms_r: 0.0,
            compressor_gr_db: 0.0,
            limiter_gr_db: 0.0,
            lufs_momentary: LUFS_FLOOR as f32,
            lufs_short: LUFS_FLOOR as f32,
            correlation: 0.0,
            vinyl_turn: 0.0,
            crush_peak: 0.0,
            classcomp_gr_db: 0.0,
            rotary_horn: 0.0,
            rotary_drum: 0.25,
            rotary_fast: false,
            modules: ModuleMeters::default(),
        }
    }
}

/// Second-order IIR Biquad filter state and coefficients.
#[derive(Debug, Clone, Copy)]
struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
}

impl Default for Biquad {
    /// The identity filter.
    fn default() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1: 0.0,
            z2: 0.0,
        }
    }
}

impl Biquad {
    fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    #[inline]
    fn process(&mut self, x: f64) -> f64 {
        let out = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * out + self.z2;
        self.z2 = self.b2 * x - self.a2 * out;
        out
    }

    /// The magnitude of the frequency response at `fc` Hz.
    fn magnitude(&self, fc: f64) -> f64 {
        let w = 2.0 * PI * fc / SAMPLE_RATE;
        let (s1, c1) = w.sin_cos();
        let (s2, c2) = (2.0 * w).sin_cos();
        // z^-1 = cos(w) - j sin(w), z^-2 = cos(2w) - j sin(2w)
        let nr = self.b0 + self.b1 * c1 + self.b2 * c2;
        let ni = -(self.b1 * s1 + self.b2 * s2);
        let dr = 1.0 + self.a1 * c1 + self.a2 * c2;
        let di = -(self.a1 * s1 + self.a2 * s2);
        ((nr * nr + ni * ni) / (dr * dr + di * di).max(EPSILON)).sqrt()
    }

    /// Second-order Butterworth high-pass filter.
    fn set_highpass(&mut self, fc: f64) {
        let omega = 2.0 * PI * fc / SAMPLE_RATE;
        let sn = omega.sin();
        let cs = omega.cos();
        let alpha = sn / (2.0 * std::f64::consts::FRAC_1_SQRT_2);
        let a0 = 1.0 + alpha;
        self.b0 = ((1.0 + cs) / 2.0) / a0;
        self.b1 = (-(1.0 + cs)) / a0;
        self.b2 = ((1.0 + cs) / 2.0) / a0;
        self.a1 = (-2.0 * cs) / a0;
        self.a2 = (1.0 - alpha) / a0;
    }

    /// Second-order Butterworth low-pass filter.
    fn set_lowpass(&mut self, fc: f64) {
        let omega = 2.0 * PI * fc / SAMPLE_RATE;
        let sn = omega.sin();
        let cs = omega.cos();
        let alpha = sn / (2.0 * std::f64::consts::FRAC_1_SQRT_2);
        let a0 = 1.0 + alpha;
        self.b0 = ((1.0 - cs) / 2.0) / a0;
        self.b1 = (1.0 - cs) / a0;
        self.b2 = ((1.0 - cs) / 2.0) / a0;
        self.a1 = (-2.0 * cs) / a0;
        self.a2 = (1.0 - alpha) / a0;
    }

    /// Makes the coefficients the identity filter, keeping the state.
    fn set_identity(&mut self) {
        self.b0 = 1.0;
        self.b1 = 0.0;
        self.b2 = 0.0;
        self.a1 = 0.0;
        self.a2 = 0.0;
    }

    /// Peaking bell filter.
    fn set_peaking(&mut self, fc: f64, gain_db: f64, q: f64) {
        let a = 10.0f64.powf(gain_db / 40.0);
        let omega = 2.0 * PI * fc / SAMPLE_RATE;
        let sn = omega.sin();
        let cs = omega.cos();
        let alpha = sn / (2.0 * q.max(0.1));
        let a0 = 1.0 + alpha / a;
        self.b0 = (1.0 + alpha * a) / a0;
        self.b1 = (-2.0 * cs) / a0;
        self.b2 = (1.0 - alpha * a) / a0;
        self.a1 = (-2.0 * cs) / a0;
        self.a2 = (1.0 - alpha / a) / a0;
    }

    /// Low shelf filter.
    fn set_low_shelf(&mut self, fc: f64, gain_db: f64, q: f64) {
        let a = 10.0f64.powf(gain_db / 40.0);
        let omega = 2.0 * PI * fc / SAMPLE_RATE;
        let sn = omega.sin();
        let cs = omega.cos();
        let alpha = sn / (2.0 * q.max(0.1));
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;
        let a0 = (a + 1.0) + (a - 1.0) * cs + two_sqrt_a_alpha;
        self.b0 = (a * ((a + 1.0) - (a - 1.0) * cs + two_sqrt_a_alpha)) / a0;
        self.b1 = (2.0 * a * ((a - 1.0) - (a + 1.0) * cs)) / a0;
        self.b2 = (a * ((a + 1.0) - (a - 1.0) * cs - two_sqrt_a_alpha)) / a0;
        self.a1 = (-2.0 * ((a - 1.0) + (a + 1.0) * cs)) / a0;
        self.a2 = ((a + 1.0) + (a - 1.0) * cs - two_sqrt_a_alpha) / a0;
    }

    /// High shelf filter.
    fn set_high_shelf(&mut self, fc: f64, gain_db: f64, q: f64) {
        let a = 10.0f64.powf(gain_db / 40.0);
        let omega = 2.0 * PI * fc / SAMPLE_RATE;
        let sn = omega.sin();
        let cs = omega.cos();
        let alpha = sn / (2.0 * q.max(0.1));
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;
        let a0 = (a + 1.0) - (a - 1.0) * cs + two_sqrt_a_alpha;
        self.b0 = (a * ((a + 1.0) + (a - 1.0) * cs + two_sqrt_a_alpha)) / a0;
        self.b1 = (-2.0 * a * ((a - 1.0) + (a + 1.0) * cs)) / a0;
        self.b2 = (a * ((a + 1.0) + (a - 1.0) * cs - two_sqrt_a_alpha)) / a0;
        self.a1 = (2.0 * ((a - 1.0) - (a + 1.0) * cs)) / a0;
        self.a2 = ((a + 1.0) - (a - 1.0) * cs - two_sqrt_a_alpha) / a0;
    }

    /// Stage 1 of the ITU-R BS.1770 K-weighting: the head-related high shelf.
    fn set_k_shelf(&mut self) {
        let f0 = 1681.974450955533;
        let gain_db = 3.999843853973347;
        let q = 0.7071752369554196;
        let k = (PI * f0 / SAMPLE_RATE).tan();
        let vh = 10.0f64.powf(gain_db / 20.0);
        let vb = vh.powf(0.499666774155);
        let a0 = 1.0 + k / q + k * k;
        self.b0 = (vh + vb * k / q + k * k) / a0;
        self.b1 = 2.0 * (k * k - vh) / a0;
        self.b2 = (vh - vb * k / q + k * k) / a0;
        self.a1 = 2.0 * (k * k - 1.0) / a0;
        self.a2 = (1.0 - k / q + k * k) / a0;
    }

    /// Stage 2 of the ITU-R BS.1770 K-weighting: the revised low-frequency B-curve high-pass.
    fn set_k_highpass(&mut self) {
        let f0 = 38.13547087602444;
        let q = 0.5003270373238773;
        let k = (PI * f0 / SAMPLE_RATE).tan();
        let a0 = 1.0 + k / q + k * k;
        self.b0 = 1.0 / a0;
        self.b1 = -2.0 / a0;
        self.b2 = 1.0 / a0;
        self.a1 = 2.0 * (k * k - 1.0) / a0;
        self.a2 = (1.0 - k / q + k * k) / a0;
    }
}

/// Runs `x` through two cascaded sections (a 24 dB/oct filter).
#[inline]
fn cascade(pair: &mut [Biquad; 2], x: f64) -> f64 {
    let y = pair[0].process(x);
    pair[1].process(y)
}

/// One-pole parameter smoother.
#[derive(Debug, Clone, Copy, Default)]
struct Smooth {
    cur: f64,
}

impl Smooth {
    #[inline]
    fn step(&mut self, target: f64, k: f64) -> f64 {
        self.cur += (target - self.cur) * k;
        self.cur
    }
}

/// `ln(cosh(u))` without overflow.
#[inline]
fn ln_cosh(u: f64) -> f64 {
    let a = u.abs();
    a + (-2.0 * a).exp().ln_1p() - LN_2
}

/// The saturator's transfer curve, `k * (tanh(d x + c) - tanh(c))`: a tanh whose bias `c` makes
/// the curve asymmetric (even harmonics, the "warmth") and whose gain `k` makes the AC RMS of a
/// sine at [`SAT_REFERENCE`] come out unchanged.
#[derive(Debug, Clone, Copy, Default)]
struct Shaper {
    d: f64,
    c: f64,
    k: f64,
    tanh_c: f64,
}

impl Shaper {
    fn new(drive: f64, warmth: f64) -> Self {
        let d = 10.0f64.powf(drive * 1.5 / 20.0);
        let c = warmth * 0.4;
        let mut shaper = Self {
            d,
            c,
            k: 1.0,
            tanh_c: c.tanh(),
        };
        // the gain that keeps the reference sine's RMS (the DC the bias makes is blocked later)
        const POINTS: usize = 64;
        let (mut sum, mut sum_sq) = (0.0, 0.0);
        for i in 0..POINTS {
            let x = SAT_REFERENCE * (2.0 * PI * i as f64 / POINTS as f64).sin();
            let y = shaper.shape(x);
            sum += y;
            sum_sq += y * y;
        }
        let mean = sum / POINTS as f64;
        let ac_rms = (sum_sq / POINTS as f64 - mean * mean).max(EPSILON).sqrt();
        shaper.k = SAT_REFERENCE * std::f64::consts::FRAC_1_SQRT_2 / ac_rms;
        shaper
    }

    #[inline]
    fn shape(&self, x: f64) -> f64 {
        self.k * ((self.d * x + self.c).tanh() - self.tanh_c)
    }

    /// The antiderivative of [`Shaper::shape`].
    #[inline]
    fn antiderivative(&self, x: f64) -> f64 {
        self.k * (ln_cosh(self.d * x + self.c) / self.d - x * self.tanh_c)
    }
}

/// First-order antiderivative anti-aliasing (ADAA) state of one channel: the saturator's
/// aliasing drops without oversampling and without latency.
#[derive(Debug, Clone, Copy, Default)]
struct Adaa {
    x1: f64,
    f1: f64,
    primed: bool,
}

impl Adaa {
    #[inline]
    fn process(&mut self, x: f64, shaper: &Shaper) -> f64 {
        let f = shaper.antiderivative(x);
        let y = if self.primed {
            let dx = x - self.x1;
            if dx.abs() < 1e-6 {
                shaper.shape(0.5 * (x + self.x1))
            } else {
                (f - self.f1) / dx
            }
        } else {
            self.primed = true;
            shaper.shape(x)
        };
        self.x1 = x;
        self.f1 = f;
        y
    }
}

/// The samples a saturator's curve takes to cross to the next one while a knob glides.
const CURVE_BLOCK: usize = 32;

/// The saturator of both channels: its curve, and the glide of DRIVE and WARMTH (task-269).
///
/// The two knobs glide like the rack's gains (one-pole, [`SMOOTH_SECONDS`]), a step every
/// [`CURVE_BLOCK`] samples, because a [`Shaper`] is dear; within a step the output crosses
/// linearly from the curve in use to the next. Each curve has its own [`Adaa`] history: the
/// antiderivative kept from one curve and differenced against another's gives a spike
/// (`(F2(x) - F1(x1)) / (x - x1)`). At rest there is one curve, computed once.
#[derive(Debug, Clone, Copy, Default)]
struct Saturator {
    /// DRIVE and WARMTH of the curve in use or, during a step, of the next one.
    knobs: [f64; 2],
    curve: Shaper,
    hist: [Adaa; 2],
    next: Shaper,
    next_hist: [Adaa; 2],
    /// The samples left of the step to `next`; 0 at rest.
    left: usize,
}

impl Saturator {
    /// Starts anew on the curve of `knobs` (DRIVE and WARMTH), without a history.
    fn start(&mut self, knobs: [f64; 2]) {
        *self = Self {
            knobs,
            curve: Shaper::new(knobs[0], knobs[1]),
            ..Self::default()
        };
    }

    /// The next step of the glide toward `target`: a curve, with the history it would have.
    fn glide(&mut self, target: [f64; 2]) {
        let k = 1.0 - (-(CURVE_BLOCK as f64) / (SMOOTH_SECONDS * SAMPLE_RATE)).exp();
        for (cur, t) in self.knobs.iter_mut().zip(target) {
            *cur += (t - *cur) * k;
            if (t - *cur).abs() < 1e-4 {
                *cur = t;
            }
        }
        self.next = Shaper::new(self.knobs[0], self.knobs[1]);
        self.next_hist = self.hist.map(|h| Adaa {
            f1: self.next.antiderivative(h.x1),
            ..h
        });
        self.left = CURVE_BLOCK;
    }

    /// One stereo sample, the knobs at `target`.
    #[inline]
    fn process(&mut self, x: [f64; 2], target: [f64; 2]) -> [f64; 2] {
        if self.left == 0 && self.knobs != target {
            self.glide(target);
        }
        let mut y = [0.0; 2];
        for ((y, h), x) in y.iter_mut().zip(&mut self.hist).zip(x) {
            *y = h.process(x, &self.curve);
        }
        if self.left > 0 {
            self.left -= 1;
            let g = (CURVE_BLOCK - self.left) as f64 / CURVE_BLOCK as f64;
            for ((y, h), x) in y.iter_mut().zip(&mut self.next_hist).zip(x) {
                *y += (h.process(x, &self.next) - *y) * g;
            }
            if self.left == 0 {
                self.curve = self.next;
                self.hist = self.next_hist;
            }
        }
        y
    }
}

/// The samples of an [`OnFade`]: [`SMOOTH_SECONDS`].
const ON_FADE: usize = 441;

/// The fade of a unit's effect when it switches on or off (task-269), so the switch does not
/// jump between the dry and the wet signal.
#[derive(Debug, Clone, Copy, Default)]
struct OnFade {
    /// 0 off, to [`ON_FADE`] on.
    pos: usize,
    /// Where the fade under way goes: a switch turned back in the middle waits for its end,
    /// because turning the fade around there would be a corner (task-270).
    up: bool,
    primed: bool,
}

impl OnFade {
    /// Starts a slice with the switch at `on` (the first slice of a render does not fade), and
    /// says whether the unit comes on after being out of the signal: its state is stale.
    fn begin(&mut self, on: bool) -> bool {
        let fresh = on && self.pos == 0;
        if !self.primed {
            self.primed = true;
            self.pos = if on { ON_FADE } else { 0 };
        }
        fresh
    }

    /// The effect's share in the next sample: exactly 1.0 on and 0.0 off, else a smooth step.
    #[inline]
    fn step(&mut self, on: bool) -> f64 {
        if self.pos == 0 || self.pos == ON_FADE {
            self.up = on;
        }
        if self.up {
            self.pos = (self.pos + 1).min(ON_FADE);
        } else {
            self.pos = self.pos.saturating_sub(1);
        }
        fade_curve(self.pos)
    }

    /// Whether no slice has begun yet.
    fn is_unused(&self) -> bool {
        !self.primed
    }

    /// Whether the effect is out of the signal.
    fn is_out(&self) -> bool {
        self.pos == 0
    }

    /// Whether the effect is all of the signal.
    fn is_full(&self) -> bool {
        self.pos == ON_FADE
    }

    /// Out of the signal at once, for a unit that is not heard.
    fn cut(&mut self) {
        *self = Self {
            pos: 0,
            up: false,
            primed: true,
        };
    }
}

/// The share of what fades in at `pos` samples of [`ON_FADE`]: a smooth step, exactly 1.0 at
/// its end.
#[inline]
fn fade_curve(pos: usize) -> f64 {
    if pos == ON_FADE {
        return 1.0;
    }
    let t = pos as f64 / ON_FADE as f64;
    t * t * (3.0 - 2.0 * t)
}

/// `dry` to `wet` by the share `w` ([`OnFade::step`]): exactly `wet` at 1.0.
#[inline]
fn fade_to(dry: f64, wet: f64, w: f64) -> f64 {
    if w >= 1.0 { wet } else { dry + (wet - dry) * w }
}

/// A DC blocker (one-pole high-pass at about 5 Hz): the saturator's asymmetry makes a DC offset.
#[derive(Debug, Clone, Copy, Default)]
struct DcBlock {
    x1: f64,
    y1: f64,
}

impl DcBlock {
    #[inline]
    fn process(&mut self, x: f64) -> f64 {
        let r = 1.0 - 2.0 * PI * 5.0 / SAMPLE_RATE;
        let y = x - self.x1 + r * self.y1;
        self.x1 = x;
        self.y1 = y;
        y
    }
}

/// The compressor's static curve: the gain reduction in dB (positive) of a level of `level_db`.
fn gain_reduction_db(level_db: f64, threshold_db: f64, ratio: f64, knee_db: f64) -> f64 {
    let over = level_db - threshold_db;
    let slope = 1.0 - 1.0 / ratio;
    if knee_db > 0.0 && 2.0 * over.abs() <= knee_db {
        let t = over + knee_db * 0.5;
        slope * t * t / (2.0 * knee_db)
    } else if over > 0.0 {
        slope * over
    } else {
        0.0
    }
}

/// The zeroth-order modified Bessel function of the first kind (for the Kaiser window).
fn bessel_i0(x: f64) -> f64 {
    let q = x * x / 4.0;
    let (mut sum, mut term) = (1.0, 1.0);
    for k in 1..40 {
        term *= q / (k * k) as f64;
        sum += term;
    }
    sum
}

/// The 4x oversampling interpolator the limiter rates true peaks with: for the interval between
/// the two middle samples of a window of [`ISP_TAPS`], the three points at 1/4, 1/2 and 3/4, by
/// a Kaiser-windowed sinc. (A cubic through four points underestimates a tone near fs/4 by
/// about 1 dB.)
#[derive(Debug, Clone, Copy)]
struct IspFir {
    taps: [[f64; ISP_TAPS]; 3],
}

impl IspFir {
    fn new() -> Self {
        let half = (ISP_TAPS / 2) as f64;
        let beta = 6.0;
        let i0_beta = bessel_i0(beta);
        let mut taps = [[0.0; ISP_TAPS]; 3];
        for (p, row) in taps.iter_mut().enumerate() {
            let frac = (p + 1) as f64 / 4.0;
            let mut sum = 0.0;
            for (i, tap) in row.iter_mut().enumerate() {
                // the rated interval is between window entries `half - 1` and `half`
                let t = i as f64 - (half - 1.0 + frac);
                let sinc = if t.abs() < 1e-12 {
                    1.0
                } else {
                    (PI * t).sin() / (PI * t)
                };
                let window = if t.abs() < half {
                    bessel_i0(beta * (1.0 - (t / half) * (t / half)).sqrt()) / i0_beta
                } else {
                    0.0
                };
                *tap = sinc * window;
                sum += *tap;
            }
            // unity gain at DC: a constant signal has no peak above itself
            for tap in row.iter_mut() {
                *tap /= sum;
            }
        }
        Self { taps }
    }

    /// The largest absolute value between the two middle samples of `window`, including both.
    #[inline]
    fn peak(&self, window: &[f64; ISP_TAPS]) -> f64 {
        let mid = ISP_TAPS / 2;
        let mut peak = window[mid - 1].abs().max(window[mid].abs());
        for row in &self.taps {
            let v: f64 = row.iter().zip(window).map(|(c, x)| c * x).sum();
            peak = peak.max(v.abs());
        }
        peak
    }
}

/// The knobs of an EQ band's filter (`None` for a band that is off or has no gain).
fn band_tone(band: &EqBand) -> Option<Tone> {
    (band.enabled && band.gain_db.abs() >= 0.01).then(|| Tone {
        hz: (band.freq as f64).clamp(20.0, EQ_MAX_HZ),
        db: band.gain_db as f64,
        q: (band.q as f64).clamp(0.1, 18.0),
    })
}

/// The knobs of a cut's filter (`None` for a cut that is off).
fn cut_tone(cut: &CutSettings) -> Option<Tone> {
    cut.enabled
        .then(|| Tone::cut((cut.freq as f64).clamp(20.0, EQ_MAX_HZ)))
}

/// What EQ band `index` is: a low shelf, bells and a high shelf.
fn band_shape(index: usize) -> Shape {
    match index {
        0 => Shape::LowShelf,
        i if i + 1 == EQ_BANDS => Shape::HighShelf,
        _ => Shape::Bell,
    }
}

/// The filter of EQ band `index` (identity for a band that is off or has no gain).
fn band_filter(index: usize, band: &EqBand) -> Biquad {
    let mut f = Biquad::default();
    let Some(Tone {
        hz: fc,
        db: gain,
        q,
    }) = band_tone(band)
    else {
        return f;
    };
    match index {
        0 => f.set_low_shelf(fc, gain, q),
        i if i + 1 == EQ_BANDS => f.set_high_shelf(fc, gain, q),
        _ => f.set_peaking(fc, gain, q),
    }
    f
}

/// Sets the two sections of a cut filter: 12 dB/oct uses the first section only.
fn set_cut(pair: &mut [Biquad; 2], cut: &CutSettings, low_cut: bool) {
    let fc = (cut.freq as f64).clamp(20.0, EQ_MAX_HZ);
    for (i, b) in pair.iter_mut().enumerate() {
        if i == 1 && !cut.steep {
            b.set_identity();
        } else if low_cut {
            b.set_highpass(fc);
        } else {
            b.set_lowpass(fc);
        }
    }
}

fn magnitude_db(f: &Biquad, freq_hz: f64) -> f64 {
    20.0 * f.magnitude(freq_hz).max(EPSILON).log10()
}

/// The response of EQ band `index` alone at `freq_hz`, in dB.
pub fn band_response_db(index: usize, band: &EqBand, freq_hz: f64) -> f64 {
    magnitude_db(&band_filter(index, band), freq_hz)
}

/// The EQ and sub-clean response of `settings` at `freq_hz`, in dB (0 for a stage that is off).
///
/// The same filters the rack runs, so the panel's curve is what the audio does. A band that
/// works on the mid or the side only is drawn like the others.
pub fn response_db(settings: &MasterRackSettings, freq_hz: f64) -> f64 {
    let mut db = 0.0;
    if settings.sub_clean.enabled {
        let mut hp = Biquad::default();
        hp.set_highpass(settings.sub_clean.cutoff_hz as f64);
        // two cascaded sections
        db += 2.0 * magnitude_db(&hp, freq_hz);
    }
    if settings.eq.enabled {
        let eq = &settings.eq;
        for (cut, low) in [(&eq.low_cut, true), (&eq.high_cut, false)] {
            if cut.enabled {
                let mut pair = [Biquad::default(); 2];
                set_cut(&mut pair, cut, low);
                db += pair.iter().map(|b| magnitude_db(b, freq_hz)).sum::<f64>();
            }
        }
        for (i, band) in eq.bands.iter().enumerate() {
            db += band_response_db(i, band, freq_hz);
        }
        db += eq.output_db as f64;
    }
    db
}

/// The vinyl unit's delay, in samples: the dry and the wowed signal are both read this far back,
/// so the wow can move the read point both ways and the dry/wet mix does not comb.
pub const VINYL_DELAY: usize = 192;
/// The vinyl unit's delay line (a power of two, more than twice `VINYL_DELAY`: the read point
/// swings up to `VINYL_MAX_MOD` both ways).
const VINYL_BUF: usize = 512;
/// The largest read offset the wow and flutter may reach, in samples (keeps the 4-point
/// interpolator inside the samples already written).
const VINYL_MAX_MOD: f64 = VINYL_DELAY as f64 - 3.0;
/// The seed of the vinyl unit's noise: fixed, so two renders of the same song are equal.
const VINYL_SEED: u64 = 0x0338_F38D_1C5E_ED01;
/// The flutter's rate, Hz, and the rate of its second, faster part (the idler's).
const FLUTTER_HZ: f64 = 6.2;
const FLUTTER2_HZ: f64 = 10.7;
/// The largest pitch deviations: the wow's (1.2 %, about 20 cents) and the flutter's (0.6 %).
const WOW_MAX_DEV: f64 = 0.012;
const FLUTTER_MAX_DEV: f64 = 0.006;
/// The rate of the slow drift that makes the wow irregular, Hz.
const DRIFT_HZ: f64 = 0.13;
/// The time constant of each of the two one-poles the depths of the wow and the flutter glide
/// through: a jump of WOW from a quarter to three quarters bends the pitch by 1.3 % at most,
/// about what the wow itself does.
const VINYL_DEPTH_SECONDS: f64 = 0.050;

/// The vinyl unit's noise generator (xorshift64*): deterministic from [`VINYL_SEED`].
#[derive(Debug, Clone, Copy)]
struct Rng(u64);

impl Rng {
    #[inline]
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Uniform in `[0, 1)`.
    #[inline]
    fn uniform(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Uniform in `[-1, 1)`.
    #[inline]
    fn bipolar(&mut self) -> f64 {
        2.0 * self.uniform() - 1.0
    }
}

/// The 4-point Hermite interpolation between `x0` and `x1` at `t` (0 to 1).
#[inline]
fn hermite(xm1: f64, x0: f64, x1: f64, x2: f64, t: f64) -> f64 {
    let c1 = 0.5 * (x1 - xm1);
    let c2 = xm1 - 2.5 * x0 + 2.0 * x1 - 0.5 * x2;
    let c3 = 0.5 * (x2 - xm1) + 1.5 * (x0 - x1);
    ((c3 * t + c2) * t + c1) * t + x0
}

/// What the vinyl unit does in one block, from its settings.
#[derive(Debug, Clone, Copy)]
struct VinylParams {
    /// The chance of a crackle in a sample, and a crackle's largest level.
    click_prob: f64,
    click_amp: f64,
    /// How fast a crackle dies (per sample).
    click_decay: f64,
    hiss_amp: f64,
    rumble_amp: f64,
    /// The wow and the flutter: depth in samples and phase step per sample (radians).
    wow_depth: f64,
    wow_inc: f64,
    flutter_depth: f64,
    flutter_inc: f64,
    flutter2_depth: f64,
    flutter2_inc: f64,
    drift_inc: f64,
    /// The cartridge's high-pass, resonance and low-pass.
    cart: [Tone; 3],
    /// The cartridge's saturation gain (1 is clean).
    drive_gain: f64,
    mix: f64,
    /// 1 while the transport plays (the record turns), 0 while it is stopped.
    gate: f64,
}

impl VinylParams {
    fn new(v: &VinylSettings, playing: bool) -> Self {
        let voice = v.cartridge.voice();
        let wear = (v.wear as f64).clamp(0.0, 1.0);
        let turn_hz = if v.rpm45 { 45.0 } else { 100.0 / 3.0 } / 60.0;
        // the pitch deviations: the knobs follow a 1.5 power curve (fine control at the low end,
        // a seasick record at the top); the wear adds a quarter of the flutter's range
        let curve = |k: f32| (k as f64).clamp(0.0, 1.0).powf(1.5);
        let wow_dev = WOW_MAX_DEV * curve(v.wow);
        let flutter_dev = FLUTTER_MAX_DEV * (curve(v.flutter) + 0.25 * wear);
        // a delay moving by `depth * sin(2 pi f t)` bends the pitch by `depth * 2 pi f / fs`
        let depth = |dev: f64, hz: f64| dev * SAMPLE_RATE / (2.0 * PI * hz);
        let rate = 2.0 * 60.0f64.powf((v.density as f64).clamp(0.0, 1.0)) * (1.0 + 2.0 * wear);
        let click_ms = 0.35 + 0.5 * wear;
        Self {
            click_prob: rate / SAMPLE_RATE,
            click_amp: 0.25 * (v.crackle as f64).clamp(0.0, 1.0) * voice.noise * (1.0 + wear),
            click_decay: (-1.0 / (click_ms * 0.001 * SAMPLE_RATE)).exp(),
            hiss_amp: 0.03 * (v.hiss as f64).clamp(0.0, 1.0) * voice.noise * (1.0 + 1.5 * wear),
            rumble_amp: 0.6 * (v.rumble as f64).clamp(0.0, 1.0) * (1.0 + wear),
            wow_depth: depth(wow_dev, turn_hz),
            wow_inc: 2.0 * PI * turn_hz / SAMPLE_RATE,
            // the flutter is 70 % the capstan's 6.2 Hz and 30 % the idler's 10.7 Hz
            flutter_depth: depth(0.7 * flutter_dev, FLUTTER_HZ),
            flutter_inc: 2.0 * PI * FLUTTER_HZ / SAMPLE_RATE,
            flutter2_depth: depth(0.3 * flutter_dev, FLUTTER2_HZ),
            flutter2_inc: 2.0 * PI * FLUTTER2_HZ / SAMPLE_RATE,
            drift_inc: 2.0 * PI * DRIFT_HZ / SAMPLE_RATE,
            cart: [
                Tone::cut(voice.hp_hz),
                Tone {
                    hz: voice.peak_hz,
                    db: voice.peak_db,
                    q: voice.peak_q,
                },
                Tone::cut((voice.lp_hz * (1.0 - 0.55 * wear)).clamp(1_000.0, EQ_MAX_HZ)),
            ],
            drive_gain: 1.0 + 3.0 * (voice.drive + 0.5 * wear),
            mix: (v.mix as f64).clamp(0.0, 1.0),
            gate: if playing { 1.0 } else { 0.0 },
        }
    }
}

/// The vinyl simulator's state: the delay line of the wow and flutter, the noise, and the
/// cartridge's filters per channel.
#[derive(Debug, Clone)]
struct Vinyl {
    buf: [[f64; VINYL_BUF]; 2],
    pos: usize,
    wow_phase: f64,
    flutter_phase: f64,
    flutter2_phase: f64,
    drift_phase: f64,
    rng: Rng,
    /// The crackle sounding in each channel.
    click: [f64; 2],
    click_hp: [Biquad; 2],
    hiss_hp: [Biquad; 2],
    /// The rumble is the motor's: one signal for both channels.
    rumble_lp: [Biquad; 2],
    /// The cartridge's high-pass, resonance and low-pass ([`VinylParams::cart`]), and its
    /// saturation gain.
    cart: [Filter; 3],
    drive: Glide,
    /// The depths of the wow, the flutter and its second part.
    depths: [Glide; 3],
    sm_mix: Smooth,
    sm_gate: Smooth,
    primed: bool,
}

impl Default for Vinyl {
    fn default() -> Self {
        let mut v = Self {
            buf: [[0.0; VINYL_BUF]; 2],
            pos: 0,
            wow_phase: 0.0,
            flutter_phase: 0.0,
            flutter2_phase: 0.0,
            drift_phase: 0.0,
            rng: Rng(VINYL_SEED),
            click: [0.0; 2],
            click_hp: [Biquad::default(); 2],
            hiss_hp: [Biquad::default(); 2],
            rumble_lp: [Biquad::default(); 2],
            cart: [Shape::HighPass, Shape::Bell, Shape::LowPass].map(Filter::new),
            drive: Glide::default(),
            depths: [Glide::default(); 3],
            sm_mix: Smooth::default(),
            sm_gate: Smooth::default(),
            primed: false,
        };
        for b in &mut v.click_hp {
            b.set_highpass(800.0);
        }
        for b in &mut v.hiss_hp {
            b.set_highpass(2_000.0);
        }
        for b in &mut v.rumble_lp {
            b.set_lowpass(40.0);
        }
        v
    }
}

impl Vinyl {
    /// Takes the first `n` samples of `inp` into the delay line, while the unit is off: it
    /// comes on with what went before, not with silence.
    fn feed(&mut self, inp: &StereoBuf, n: usize) {
        for (&l, &r) in inp[0][..n].iter().zip(&inp[1][..n]) {
            self.buf[0][self.pos] = l;
            self.buf[1][self.pos] = r;
            self.pos = (self.pos + 1) & (VINYL_BUF - 1);
        }
    }

    /// A unit switched on: as new, but for the delay line, which goes on.
    fn start_warm(&mut self) {
        *self = Self {
            buf: self.buf,
            pos: self.pos,
            ..Self::default()
        };
    }

    /// The sample `delay` samples (fractional) before the one written last in channel `ch`.
    #[inline]
    fn read(&self, ch: usize, delay: f64) -> f64 {
        const MASK: usize = VINYL_BUF - 1;
        let rp = self.pos as f64 - delay;
        let ip = rp.floor();
        let t = rp - ip;
        // `rp` may be negative: wrap through the buffer's length
        let i = (ip as i64).rem_euclid(VINYL_BUF as i64) as usize;
        let b = &self.buf[ch];
        hermite(
            b[(i + MASK) & MASK],
            b[i],
            b[(i + 1) & MASK],
            b[(i + 2) & MASK],
            t,
        )
    }

    /// The first `n` samples of `inp` into `out`. The depths of the wow and the flutter glide
    /// slowly ([`VINYL_DEPTH_SECONDS`]): they are a delay, so their speed is a pitch.
    fn process(
        &mut self,
        inp: &StereoBuf,
        out: &mut StereoBuf,
        n: usize,
        p: &VinylParams,
        k: f64,
        k_gate: f64,
    ) {
        let depths = [p.wow_depth, p.flutter_depth, p.flutter2_depth];
        // the first sample primes it, not an empty call
        if !self.primed && n > 0 {
            self.sm_mix.cur = p.mix;
            self.sm_gate.cur = p.gate;
            self.drive = Glide::at(p.drive_gain);
            self.depths = depths.map(Glide::at);
            for (f, t) in self.cart.iter_mut().zip(p.cart) {
                f.start(t, None);
            }
            self.primed = true;
        }
        let k_depth = slow_glide_k(VINYL_DEPTH_SECONDS);
        let k_drive = glide_k();
        let mut mix = [0.0; SLICE];
        let mut wet = SILENCE;
        for i in 0..n {
            let x = [inp[0][i], inp[1][i]];
            mix[i] = self.sm_mix.step(p.mix, k);
            let mut d = depths;
            for (g, d) in self.depths.iter_mut().zip(&mut d) {
                *d = g.step(*d, k_depth);
            }
            let (dry, groove) = self.groove(x, d, p, k_gate);
            for ch in 0..2 {
                out[ch][i] = dry[ch];
                wet[ch][i] = groove[ch];
            }
        }
        // the cartridge picks up the groove: the music and the noise alike
        let [wl, wr] = &mut wet;
        for (f, t) in self.cart.iter_mut().zip(p.cart) {
            f.run(t, [&mut wl[..n], &mut wr[..n]]);
        }
        for i in 0..n {
            let drive = self.drive.step(p.drive_gain, k_drive);
            for (out, wet) in out.iter_mut().zip(&wet) {
                let wet = (drive * wet[i]).tanh() / drive;
                out[i] += mix[i] * (wet - out[i]);
            }
        }
    }

    /// One sample `[l, r]` into the record: the dry signal and the groove's, with the noise,
    /// both [`VINYL_DELAY`] late. `depths` are the wow's, the flutter's and its second part's.
    #[inline]
    fn groove(
        &mut self,
        [l, r]: [f64; 2],
        [wow_depth, flutter_depth, flutter2_depth]: [f64; 3],
        p: &VinylParams,
        k_gate: f64,
    ) -> ([f64; 2], [f64; 2]) {
        let gate = self.sm_gate.step(p.gate, k_gate);
        self.buf[0][self.pos] = l;
        self.buf[1][self.pos] = r;
        let dry_l = self.read(0, VINYL_DELAY as f64);
        let dry_r = self.read(1, VINYL_DELAY as f64);

        // the turntable: the record turns only while the transport plays
        let tau = 2.0 * PI;
        self.wow_phase = (self.wow_phase + p.wow_inc * gate) % tau;
        self.flutter_phase = (self.flutter_phase + p.flutter_inc * gate) % tau;
        self.flutter2_phase = (self.flutter2_phase + p.flutter2_inc * gate) % tau;
        self.drift_phase = (self.drift_phase + p.drift_inc * gate) % tau;
        let wow = (self.wow_phase.sin() + 0.3 * self.drift_phase.sin()) / 1.3;
        let flutter =
            flutter_depth * self.flutter_phase.sin() + flutter2_depth * self.flutter2_phase.sin();
        let m = (wow_depth * wow + flutter) * gate;
        let d = VINYL_DELAY as f64 + m.clamp(-VINYL_MAX_MOD, VINYL_MAX_MOD);
        let wl = self.read(0, d);
        let wr = self.read(1, d);
        self.pos = (self.pos + 1) & (VINYL_BUF - 1);

        // the record's noise; the generator runs every sample, so it does not depend on the gate
        if self.rng.uniform() < p.click_prob {
            let u = self.rng.uniform();
            let sign = if self.rng.uniform() < 0.5 { -1.0 } else { 1.0 };
            let a = sign * p.click_amp * u * u * u;
            let pan = self.rng.uniform();
            self.click[0] += a * (1.0 - 0.6 * pan);
            self.click[1] += a * (0.4 + 0.6 * pan);
        }
        let mut noise = [0.0; 2];
        let rumble = cascade(&mut self.rumble_lp, self.rng.bipolar() * p.rumble_amp);
        for (c, n) in noise.iter_mut().enumerate() {
            let click = self.click_hp[c].process(self.click[c]);
            self.click[c] *= p.click_decay;
            let hiss = self.hiss_hp[c].process(self.rng.bipolar() * p.hiss_amp);
            *n = (click + hiss + rumble) * gate;
        }

        ([dry_l, dry_r], [wl + noise[0], wr + noise[1]])
    }
}

/// The meters' accumulators over one call (its control blocks and slices add to them in
/// order): MASTER IN's IN peaks, METERS' and each module instance's, by node.
#[derive(Debug, Clone, Copy)]
struct Acc {
    input_peak: [f32; 2],
    out: OutAcc,
    modules: [ModuleAcc; NODES],
}

impl Default for Acc {
    fn default() -> Self {
        Self {
            input_peak: [0.0; 2],
            out: OutAcc::default(),
            modules: [ModuleAcc::default(); NODES],
        }
    }
}

/// The duck of a plan change (docs/modular_rack.md 6.3): fading out the old plan, or in the
/// new one, `k` samples done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Duck {
    None,
    Out(usize),
    In(usize),
}

/// The gain of sample `j` (0-based) of a [`SWAP_FADE`] fade: a raised cosine from 1 to 0
/// (`out`) or from 0 to 1. The two are mirror images, so a fade turned around halfway
/// continues from the same gain: [`duck_turn`] maps `Out(k)` to `In(SWAP_FADE - 1 - k)` and
/// back, whose first sample repeats the last gain applied.
fn duck_gain(out: bool, j: usize) -> f64 {
    let g = 0.5 * (1.0 + (PI * (j + 1) as f64 / SWAP_FADE as f64).cos());
    if out { g } else { 1.0 - g }
}

/// The position of a fade turned around after `k` samples: `duck_gain(!out, duck_turn(k))`
/// equals `duck_gain(out, k - 1)`, the last gain applied (`1 - g(63 - k) = g(k - 1)`, since
/// `cos(π - x) = -cos x`). A fade out ended (`k` = [`SWAP_FADE`], gain 0, the swap not yet
/// done) turns into the start of the fade in.
fn duck_turn(k: usize) -> usize {
    (SWAP_FADE - 1).saturating_sub(k)
}

/// The slots of the movable modules: an array per kind, by instance, reserved whole on the
/// heap (docs/modular_rack.md 1.3 and 6.5). A module is always its slot `(kind, instance)`, so
/// it keeps its state across any patch change (6.4).
#[derive(Debug, Clone)]
struct Slots {
    lfo: Box<[LfoModule; MAX_COPIES]>,
    eq: Box<[EqModule; MAX_COPIES]>,
    stereo: Box<[StereoModule; MAX_COPIES]>,
    vinyl: Box<[VinylModule; MAX_COPIES]>,
    bitcrush: Box<[BitcrushModule; MAX_COPIES]>,
    rotary: Box<[RotaryModule; MAX_COPIES]>,
    saturation: Box<[SaturationModule; MAX_COPIES]>,
    compressor: Box<[CompressorModule; MAX_COPIES]>,
    classcomp: Box<[ClassCompModule; MAX_COPIES]>,
    limiter: Box<[LimiterModule; MAX_COPIES]>,
    splitter: Box<[SplitterModule; MAX_COPIES]>,
    mixer: Box<[MixerModule; MAX_COPIES]>,
}

/// `MAX_COPIES` fresh modules, built on the heap.
fn slots<M: Clone + Default>() -> Box<[M; MAX_COPIES]> {
    vec![M::default(); MAX_COPIES]
        .into_boxed_slice()
        .try_into()
        .unwrap_or_else(|_| unreachable!())
}

/// Runs `$body` with `$x` bound to the slot of the movable module `$m` (nothing for a fixed
/// kind, nor for a third-party module, which [`ExtRack`] runs).
macro_rules! with_slot {
    ($slots:expr, $m:expr, $x:ident => $body:expr) => {{
        let i = $m.inst as usize;
        match $m.kind {
            ModuleKind::MasterIn
            | ModuleKind::MasterOut
            | ModuleKind::Machine
            | ModuleKind::Ext => {}
            ModuleKind::Lfo => {
                let $x = &mut $slots.lfo[i];
                $body
            }
            ModuleKind::Eq => {
                let $x = &mut $slots.eq[i];
                $body
            }
            ModuleKind::Stereo => {
                let $x = &mut $slots.stereo[i];
                $body
            }
            ModuleKind::Vinyl => {
                let $x = &mut $slots.vinyl[i];
                $body
            }
            ModuleKind::Bitcrush => {
                let $x = &mut $slots.bitcrush[i];
                $body
            }
            ModuleKind::Rotary => {
                let $x = &mut $slots.rotary[i];
                $body
            }
            ModuleKind::Saturation => {
                let $x = &mut $slots.saturation[i];
                $body
            }
            ModuleKind::Compressor => {
                let $x = &mut $slots.compressor[i];
                $body
            }
            ModuleKind::ClassComp => {
                let $x = &mut $slots.classcomp[i];
                $body
            }
            ModuleKind::Limiter => {
                let $x = &mut $slots.limiter[i];
                $body
            }
            ModuleKind::Splitter => {
                let $x = &mut $slots.splitter[i];
                $body
            }
            ModuleKind::Mixer => {
                let $x = &mut $slots.mixer[i];
                $body
            }
        }
    }};
}

impl Slots {
    fn new() -> Self {
        Self {
            lfo: slots(),
            eq: slots(),
            stereo: slots(),
            vinyl: slots(),
            bitcrush: slots(),
            rotary: slots(),
            saturation: slots(),
            compressor: slots(),
            classcomp: slots(),
            limiter: slots(),
            splitter: slots(),
            mixer: slots(),
        }
    }

    /// Back to a fresh module, keeping the filters' coefficients.
    fn reset(&mut self, m: ModuleRef) {
        with_slot!(self, m, x => x.reset())
    }

    fn set_filters(&mut self, m: ModuleRef, bank: &MasterRackSettings, force: bool) {
        with_slot!(self, m, x => x.set_filters(bank, force))
    }

    /// One slice of the movable module `m` from its inputs `ins` into its outputs `outs`.
    fn process(
        &mut self,
        m: ModuleRef,
        ctx: &SliceCtx,
        bank: &MasterRackSettings,
        ins: &[&StereoBuf],
        outs: &mut [StereoBuf],
        acc: &mut ModuleAcc,
    ) {
        with_slot!(self, m, x => run_module(x, ctx, bank, ins, outs, acc))
    }
}

/// Where the song is for the offline path ([`process_interleaved_i16_keyed`]): its tempo
/// (BPM * 1000) and the position of the first frame, in ticks (the sequencer's position before
/// the first block renders: the loop start for the export).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SongTransport {
    pub tempo: u32,
    pub start_ticks: f64,
}

impl Default for SongTransport {
    /// 120 BPM from the song's start.
    fn default() -> Self {
        Self {
            tempo: 120_000,
            start_ticks: 0.0,
        }
    }
}

impl SongTransport {
    /// The export's: the song's tempo from its loop start ([`crate::frame::export`] locates
    /// there; a negative tick is 0).
    pub fn export(globals: &crate::song::Globals) -> Self {
        Self {
            tempo: globals.tempo,
            start_ticks: (globals.loop_start as i32).max(0) as f64,
        }
    }
}

/// The machines' clean outputs over a call, left and right, or their taps, as
/// `Engine::render_tapped` writes them; `None` for a machine it did not write, which is silence.
pub type MachineIn<'a> = [Option<[&'a [f32]; 2]>; MACHINES];

/// What comes into the rack beside the mix, frame for frame with it: the sidechain key, the
/// machines out of the mix and the machines' taps. A buffer shorter than the mix is silence past
/// its end.
#[derive(Clone, Copy, Default)]
struct Side<'a> {
    key: Option<[&'a [f32]; 2]>,
    machines: MachineIn<'a>,
    taps: MachineIn<'a>,
}

impl Side<'_> {
    /// The frames `r` of it.
    fn part(&self, r: std::ops::Range<usize>) -> Self {
        let cut = |b: Option<[_; 2]>| {
            b.map(|b| b.map(|b: &[f32]| &b[r.start.min(b.len())..r.end.min(b.len())]))
        };
        Self {
            key: cut(self.key),
            machines: self.machines.map(cut),
            taps: self.taps.map(cut),
        }
    }
}

/// The first `n` samples of `bufs` from sample `o` on into `to`, silence past their end.
fn read_slice(bufs: [&[f32]; 2], o: usize, n: usize, to: &mut StereoBuf) {
    for (to, from) in to.iter_mut().zip(bufs) {
        for (i, x) in to[..n].iter_mut().enumerate() {
            *x = from.get(o + i).copied().unwrap_or(0.0) as f64;
        }
    }
}

/// The stateful Master Rack processor.
///
/// It is not `Clone`: a third-party instance cannot be cloned.
#[derive(Debug)]
#[cfg_attr(test, derive(Clone))]
pub struct MasterRack {
    /// The settings the rack runs with. Its patch is the one the plan was compiled from: set a
    /// bank or the POWER here, but change the patch through [`MasterRack::set_settings`] or
    /// [`MasterRack::update`].
    pub settings: RackSettings,
    pub meters: MasterRackMeters,
    /// Whether the transport plays: the vinyl unit's record turns and makes its noise only
    /// then. The player sets it every call; an offline render leaves it true.
    pub transport_playing: bool,
    /// The song's tempo, BPM * 1000, and its position in ticks at the first frame of the next
    /// call (the sequencer's position before the call renders): a synced LFO follows them.
    /// The player sets them every call, the export per chunk ([`SongTransport`]); within a
    /// call the position moves on at the tempo while the transport plays.
    pub song_tempo: u32,
    pub song_ticks: f64,

    /// The samples left in the current control block (0: a block starts with the next sample).
    ctl_left: usize,
    /// The effective banks of the current control block, when cables are plugged, and the
    /// live cables they were made with (which say what is in the path until the next block,
    /// as the fixed chain's effective copy did).
    eff: [MasterRackSettings; MAX_COPIES],
    eff_cv: RackCvPatch,
    eff_valid: bool,
    /// Whether the transport played in the last call (play from the start resets the LFOs).
    was_playing: bool,

    /// The plan compiled from `settings.patch`.
    plan: RunPlan,
    /// A plan change waiting for the end of the duck's fade out (docs/modular_rack.md 6.3), or
    /// instances waiting for it.
    next: Option<Box<RackUpdate>>,
    /// The updates the rack is done with, for [`MasterRack::take_spent`].
    spent: Spent,
    duck: Duck,
    /// The most each machine came with into the last call, [`Route::Direct`] on its own or
    /// [`Route::Tap`] on its tap only: a change that takes it back waits until the engine has
    /// done it.
    fed: [Route; MACHINES],
    /// Whether a call went by since the start or the reset, in bypass too: before, a switch of
    /// POWER has nothing to duck.
    heard: bool,
    /// The timeline in use, and the change of a delaying unit's switch.
    crossing: Crossing,

    // The modules (docs/modular_rack.md section 1): the fixed MASTER IN and METERS, the slots
    // of the movable ones, and a buffer per output of a step
    master_in: MasterInModule,
    metering: MetersModule,
    slots: Slots,
    bufs: Box<[StereoBuf; MAX_BUFS]>,
    /// The third-party modules, and where in the call the part being processed starts, for
    /// their transport.
    ext: ExtRack,
    part_at: usize,
}

impl Default for MasterRack {
    fn default() -> Self {
        let settings = RackSettings::default();
        let mut rack = Self {
            settings,
            meters: MasterRackMeters::default(),
            transport_playing: true,
            song_tempo: 120_000,
            song_ticks: 0.0,
            ctl_left: 0,
            eff: settings.banks,
            eff_cv: RackCvPatch::default(),
            eff_valid: false,
            was_playing: false,
            plan: RunPlan::default(),
            next: None,
            spent: Spent::default(),
            duck: Duck::None,
            fed: [Route::Mix; MACHINES],
            heard: false,
            crossing: Crossing::default(),
            master_in: MasterInModule::default(),
            metering: MetersModule::default(),
            slots: Slots::new(),
            bufs: vec![SILENCE; MAX_BUFS]
                .into_boxed_slice()
                .try_into()
                .unwrap_or_else(|_| unreachable!()),
            ext: ExtRack::default(),
            part_at: 0,
        };
        rack.recalculate_filters();
        rack
    }
}

impl MasterRack {
    /// A rack with the default settings (bypassed, the default patch), its memory reserved.
    pub fn new() -> Self {
        Self::default()
    }

    /// A rack with `settings`: the plan compiled, the filters computed (off the audio thread;
    /// the offline export's way).
    pub fn with_settings(settings: RackSettings) -> Result<Self, PatchError> {
        Self::with_ext(settings, ExtSlots::default())
    }

    /// [`MasterRack::with_settings`] with the instances of its third-party modules
    /// ([`RackUpdate::with_ext`]).
    pub fn with_ext(settings: RackSettings, ext: ExtSlots) -> Result<Self, PatchError> {
        let mut rack = Self::new();
        rack.set_now(RackUpdate::with_ext(settings, ext)?);
        Ok(rack)
    }

    /// Gives a rack that plays live its clock, for the overload guard
    /// (docs/third_party_modules.md 2.3) and the load in the meters; the guard starts at 0.
    /// Without one, as in an export, there is neither: the output must not depend on the
    /// computer's speed.
    pub fn set_clock(&mut self, clock: Option<RackClock>) {
        self.ext.set_clock(clock);
    }

    /// Takes `settings` now, without a duck: compiles its plan (the modules that come in start
    /// fresh, those that stay keep their state) and recalculates the filters. Off the audio
    /// thread; the audio thread takes a [`RackUpdate`] ([`MasterRack::update`]).
    pub fn set_settings(&mut self, settings: RackSettings) -> Result<(), PatchError> {
        self.set_now(RackUpdate::new(settings)?);
        Ok(())
    }

    fn set_now(&mut self, mut update: Box<RackUpdate>) {
        self.replace_next(&mut update);
        self.duck = Duck::None;
        self.swap_in(&mut update);
        self.spend(update);
    }

    /// The plan the rack runs.
    pub fn plan(&self) -> &RunPlan {
        &self.plan
    }

    /// Takes `u` in real time, without allocating (docs/modular_rack.md 6.3). Every update
    /// replaces the one pending: the UI always sends the whole state, so the last one wins for
    /// the settings and the plan together.
    ///
    /// - The same plan: only the settings, now (copy, recalculate the filters), without a duck;
    ///   also when a plan change and its undo arrive one after the other.
    /// - A plan that differs in the machines' cables only: no duck either. What moves a machine
    ///   between the mix and its cable is the engine's fade ([`MasterRack::direct`]).
    /// - Another plan, POWER, or an instance of a third-party module: the next call fades out what
    ///   is heard over [`SWAP_FADE`] samples, swaps, and fades in what comes over as many.
    /// - Another plan with the rack bypassed before and after, or POWER before the first call: no
    ///   output of the rack to duck, the swap is now.
    ///
    /// A swap that takes a machine out of its cable first waits until the engine has it back in
    /// the mix (a call or two), so it is never missing.
    ///
    /// The instances of an update still pending come in with the one that replaces it, if their
    /// modules are still in the rack: the caller sends each instance once. Nothing is freed here:
    /// ask [`MasterRack::take_spent`] afterwards.
    pub fn update(&mut self, mut u: Box<RackUpdate>) {
        let on = u.settings.active;
        let same_power = on == self.settings.active;
        self.replace_next(&mut u);
        if u.plan == self.plan && same_power && !u.brings() {
            self.unduck();
            self.take_settings(&u.settings);
            self.recalculate_filters();
            self.spend(u);
        } else if (same_power && !on) || (!same_power && !self.heard) {
            self.duck = Duck::None;
            self.swap_in(&mut u);
            self.spend(u);
        } else {
            self.next = Some(u);
            if self.leaving() {
                self.unduck();
            } else {
                self.start_swap();
            }
        }
    }

    /// Lets go of the update pending, if there is one: `u` takes its place.
    fn replace_next(&mut self, u: &mut RackUpdate) {
        if let Some(mut old) = self.next.take() {
            u.inherit(&mut old);
            self.spend(old);
        }
    }

    /// Keeps `u`, which the rack is done with, for [`MasterRack::take_spent`].
    fn spend(&mut self, u: Box<RackUpdate>) {
        self.spent.push(u);
    }

    /// An update the rack is done with, with the instances that left ([`RackUpdate::into_ext`]);
    /// `None` when there is no more.
    ///
    /// The caller's part: ask until `None` after each [`MasterRack::update`] (two at most), after
    /// each call that processes and after a reset (one each), and free the boxes off the audio
    /// thread. The rack itself never frees one. Those nobody asks for stay in it, however many,
    /// and are freed with it: a caller that never asks only uses more and more memory.
    pub fn take_spent(&mut self) -> Option<Box<RackUpdate>> {
        self.spent.pop()
    }

    /// Turns a fade out under way around (a fade in goes on).
    fn unduck(&mut self) {
        if let Duck::Out(k) = self.duck {
            self.duck = if k == 0 {
                Duck::None
            } else {
                Duck::In(duck_turn(k))
            };
        }
    }

    /// Whether the update pending takes out a machine that still comes in on its own, or on its
    /// tap.
    fn leaving(&self) -> bool {
        let stays = self.direct();
        let runs = self.plan.routes();
        self.next.is_some()
            && self.settings.active
            && (0..MACHINES).any(|c| self.fed[c].min(runs[c]) > stays[c])
    }

    /// Starts the update pending: now if only machines' cables change, else by the duck.
    fn start_swap(&mut self) {
        let on = self.settings.active;
        let Some(u) = self.next.take_if(|u| {
            on && u.settings.active && !u.brings() && u.plan.differs_in_machines_only(&self.plan)
        }) else {
            return self.start_duck();
        };
        self.unduck();
        // the timeline goes on: a wait that changes at a mixer's input crosses
        self.plan = u.plan;
        self.take_settings(&u.settings);
        self.recalculate_filters();
        self.spend(u);
    }

    /// Fades out for the update pending.
    fn start_duck(&mut self) {
        if self.next.is_none() {
            return;
        }
        self.duck = match self.duck {
            Duck::None => Duck::Out(0),
            Duck::Out(k) => Duck::Out(k),
            Duck::In(k) => Duck::Out(duck_turn(k)),
        };
    }

    /// Where the engine is to have each machine (`Engine::set_direct`), asked before each call
    /// renders: the lesser of what the plan that runs takes of it and of what the one pending
    /// does, and nothing while the rack is off.
    pub fn direct(&self) -> [Route; MACHINES] {
        let of = |active: bool, plan: &RunPlan| {
            if active {
                plan.routes()
            } else {
                [Route::Mix; MACHINES]
            }
        };
        let mut out = of(self.settings.active, &self.plan);
        if let Some(u) = &self.next {
            for (out, next) in out.iter_mut().zip(of(u.settings.active, &u.plan)) {
                *out = next.min(*out);
            }
        }
        out
    }

    /// Whether the rack has something to do with the audio of the next call: it is on, or POWER
    /// is about to switch it, or just did. Otherwise the audio does not need to come in.
    pub fn running(&self) -> bool {
        self.settings.active || self.next.is_some() || self.duck != Duck::None
    }

    /// POWER, as the update pending has it if there is one.
    pub fn power(&self) -> bool {
        let next = self.next.as_ref().map(|u| u.settings.active);
        next.unwrap_or(self.settings.active)
    }

    /// A call whose audio went by outside, the rack not [`running`](MasterRack::running).
    pub fn pass(&mut self) {
        self.heard = true;
        self.fed = [Route::Mix; MACHINES];
        // back on, the rack starts on the timeline of then
        self.crossing.forget();
    }

    /// Takes new settings. Within a control block with cables, a bank a cable modulates keeps
    /// the block's effective copy until the next block (at most [`LFO_BLOCK`] samples), as the
    /// fixed chain always did for a settings change; the effective copies of the other banks
    /// are the new banks at once (a module coming in with a plan change runs with its new bank
    /// from its first sample).
    fn take_settings(&mut self, s: &RackSettings) {
        self.settings = *s;
        let modulated = modulated_banks(&self.eff_cv);
        for (i, eff) in self.eff.iter_mut().enumerate() {
            if !modulated[i] {
                *eff = s.banks[i];
            }
        }
    }

    /// Whether a plan change waits for its duck.
    pub fn swap_pending(&self) -> bool {
        self.next.is_some()
    }

    /// Runs `u`: the plan and the settings; the slots that come into the rack start fresh
    /// (reset, filters computed, primed on their first slice), the others keep their state. The
    /// third-party instances that leave go into `u`.
    fn swap_in(&mut self, u: &mut RackUpdate) {
        let entering = u.plan.occupied() & !self.plan.occupied();
        let power_on = u.settings.active && !self.settings.active;
        self.plan = u.plan;
        self.crossing.forget();
        self.take_settings(&u.settings);
        self.ext.swap(&self.plan, &mut u.ext);
        if power_on {
            // what they hold is from before the bypass
            self.ext.restart();
        }
        self.ext.show_status(&mut self.meters.modules.ext);
        for m in self.plan.modules() {
            if entering & (1 << m.node()) != 0 {
                // an ORB-LFO2000's reset forgets its cables' inputs too (`LfoModule::reset`);
                // the LFOs that stay keep their state and their cables
                self.slots.reset(m);
                if m.kind == ModuleKind::Lfo {
                    // it starts on the panel's controls of its bank
                    let i = m.inst as usize;
                    self.slots.lfo[i].settings = self.settings.banks[i].lfo;
                }
            }
        }
        self.recalculate_filters();
    }

    /// The delay the rack adds to the audio, in samples, while the rack is active: the delay
    /// of the audio at MASTER OUT's input, summed along the cables over the modules that delay
    /// (a limiter [`LOOKAHEAD_SAMPLES`], a vinyl unit [`VINYL_DELAY`], an ORB-Rotary
    /// [`ROTARY_DELAY`], a third-party module its own) and are in the path. A module whose ON
    /// switch a CV cable drives counts as on: the latency stays the same while it toggles
    /// (docs/modular_rack.md 5).
    pub fn latency_samples(&self) -> usize {
        let s = &self.settings;
        if !s.active {
            return 0;
        }
        let cv = self.live_cv();
        let ext = self.ext.paths(&s.ext, &cv);
        Timeline::new(&self.plan, &s.banks, &cv, ext).latency
    }

    /// Reset all internal filter memories, delay lines, envelopes and meters (every module's
    /// state; the filters keep their coefficients). A plan change waiting for its duck is
    /// taken now. A third-party module that stopped stays stopped until another instance comes
    /// in for it.
    pub fn reset(&mut self) {
        if let Some(mut u) = self.next.take() {
            self.swap_in(&mut u);
            self.spend(u);
        }
        self.duck = Duck::None;
        self.fed = [Route::Mix; MACHINES];
        self.heard = false;
        self.crossing.forget();
        self.master_in.reset();
        for kind in ModuleKind::MOVABLE {
            for inst in 0..MAX_COPIES as u8 {
                self.slots.reset(ModuleRef::new(kind, inst));
            }
        }
        self.ext.restart();
        self.metering.reset();
        self.meters = MasterRackMeters::default();
        self.ext.show_status(&mut self.meters.modules.ext);
        self.reset_modulation();
        self.was_playing = false;
    }

    /// Back to the start of a render for ORB-LFO2000 and the cables: the LFOs, the control
    /// block grid and the CV inputs' state.
    fn reset_modulation(&mut self) {
        for lfo in self.slots.lfo.iter_mut() {
            lfo.reset_modulation();
        }
        self.ctl_left = 0;
        self.eff_valid = false;
    }

    /// Recompute all filter coefficients from current settings.
    pub fn recalculate_filters(&mut self) {
        let banks = self.settings.banks;
        self.set_filters(&banks, true);
        self.metering.set_filters();
    }

    /// Sets the coefficients of the filters of the modules in the rack (the EQ's sub clean,
    /// cuts and bands, bass mono, the compressor's sidechain) from their banks, keeping their
    /// state: all of them with `force`, else only those whose parameters differ from the ones
    /// each module computed them for.
    fn set_filters(&mut self, banks: &[MasterRackSettings; MAX_COPIES], force: bool) {
        for m in self.plan.modules().filter(|m| m.kind != ModuleKind::Ext) {
            self.slots.set_filters(m, &banks[m.inst as usize], force);
        }
    }

    /// Whether a cable is live: the ORB-LFO2000 instance it leaves is in the rack.
    fn is_live(&self, c: &RackCvCable) -> bool {
        self.plan
            .contains(ModuleRef::new(ModuleKind::Lfo, c.from.inst()))
    }

    /// Whether the CV cables run: some cable is live.
    fn patched(&self) -> bool {
        self.settings.cv.cables().any(|c| self.is_live(c))
    }

    /// The live cables (docs/modular_rack.md 7.3).
    fn live_cv(&self) -> RackCvPatch {
        let mut cv = self.settings.cv;
        cv.retain(|c| self.is_live(c));
        cv
    }

    /// The song position `offset` samples after the call's first.
    fn ticks_at(&self, offset: usize) -> f64 {
        let mut ticks = self.song_ticks;
        if self.transport_playing {
            // the sequencer moves `tempo * TEMPO_STEP` ticks per 64-sample block
            let per_sample = self.song_tempo as f64 * crate::seq::TEMPO_STEP / 64.0;
            ticks += offset as f64 * per_sample;
        }
        ticks
    }

    /// Starts a control block `offset` samples into the call: the LFOs' outputs, and with
    /// cables (`patched`) the block's effective settings and the filters that moved.
    fn control_block(&mut self, offset: usize, patched: bool) {
        let ticks = self.ticks_at(offset);
        // the live cables, and the banks they modulate: an LFO whose bank a cable modulates
        // runs on the last block's effective controls, the others on the panel's
        let live = if patched {
            self.live_cv()
        } else {
            RackCvPatch::default()
        };
        let modulated = modulated_banks(&live);
        let mut outs = [[0.0; 2]; MAX_COPIES];
        for &inst in self.plan.lfos() {
            let i = inst as usize;
            let lfo = &mut self.slots.lfo[i];
            if !modulated[i] {
                lfo.settings = self.settings.banks[i].lfo;
            }
            let out = lfo.step(ticks);
            let meter = &mut self.meters.modules.lfo[i];
            meter.out = out.map(|v| v as f32);
            meter.sum = CvOutput::SUM.value(out) as f32;
            meter.cv = [None; CvOutput::COUNT];
            outs[i] = out;
        }
        if patched {
            // each cable from its LFO's outputs into its instance's bank (7.3), by the CV rule
            // on the panel's position in that bank
            let base = &self.settings.banks;
            let mut eff = *base;
            for &inst in self.plan.lfos() {
                let i = inst as usize;
                let lfo = &mut self.slots.lfo[i];
                let cv_meters = &mut self.meters.modules.lfo[i].cv;
                let slots = &live.slots()[i * CvOutput::COUNT..(i + 1) * CvOutput::COUNT];
                for (j, slot) in slots.iter().enumerate() {
                    if lfo.cv_cables[j].map(|c| (c.from, c.to)) != slot.map(|c| (c.from, c.to)) {
                        // a new cable (or none): its input starts fresh
                        lfo.cv_hold[j].reset();
                    }
                    lfo.cv_cables[j] = *slot;
                    cv_meters[j] = slot.and_then(|c| {
                        let cv = c.from.out().value(outs[i]);
                        let (trim, hold) = (c.trim as f64, &mut lfo.cv_hold[j]);
                        let norm = match c.to {
                            CvTarget::Param(to) => {
                                let b = to.inst() as usize;
                                let v = params::apply_cv(&base[b], to.id(), cv, trim, hold);
                                let p = to.param();
                                p.set(&mut eff[b], v);
                                p.get_norm(&eff[b])
                            }
                            CvTarget::Ext(to) => self.ext.apply_cv(to, cv, trim, hold)?,
                        };
                        Some(CvMeter {
                            to: c.to,
                            norm: norm as f32,
                        })
                    });
                }
            }
            self.ext.end_cables();
            self.set_filters(&eff, false);
            for &inst in self.plan.lfos() {
                let i = inst as usize;
                if modulated[i] {
                    self.slots.lfo[i].settings = eff[i].lfo;
                }
            }
            self.eff = eff;
            self.eff_cv = live;
            self.eff_valid = true;
        } else {
            self.eff_valid = false;
        }
        self.ctl_left = LFO_BLOCK;
    }

    /// Process a stereo block in-place.
    ///
    /// If `self.settings.active` is false, returns immediately without modifying
    /// any sample, preserving exact 100% classic ReBirth behavior.
    pub fn process_stereo(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.process_stereo_keyed(left, right, None);
    }

    /// [`MasterRack::process_stereo`] with the sidechain key: `key` is the TR-808's and the
    /// TR-909's channel bus, frame for frame with `left` and `right` (`Engine::render_keyed`);
    /// `None` (or a short key) is silence. Only ORB-ClassComp listens to it, when its KEY picks a
    /// drum machine.
    pub fn process_stereo_keyed(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        key: Option<[&[f32]; 2]>,
    ) {
        self.process_stereo_routed(left, right, key, [None; MACHINES]);
    }

    /// [`MasterRack::process_stereo_keyed`] with the machines that are out of the mix, as the
    /// engine rendered them for [`MasterRack::direct`]. In bypass they are not listened to: the
    /// caller has them in the mix.
    pub fn process_stereo_routed(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        key: Option<[&[f32]; 2]>,
        machines: MachineIn,
    ) {
        self.process_stereo_tapped(left, right, key, machines, [None; MACHINES]);
    }

    /// [`MasterRack::process_stereo_routed`] with the machines' taps too, for what only listens
    /// to a machine (`Engine::render_tapped`): without them a KEY IN with a machine hears
    /// nothing.
    pub fn process_stereo_tapped(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        key: Option<[&[f32]; 2]>,
        machines: MachineIn,
        taps: MachineIn,
    ) {
        assert_eq!(left.len(), right.len());
        if !self.running() {
            self.pass();
            return;
        }
        self.heard = true;
        self.fed = std::array::from_fn(|c| match (&machines[c], &taps[c]) {
            (Some(_), _) => Route::Direct,
            (None, Some(_)) => Route::Tap,
            (None, None) => Route::Mix,
        });
        if self.next.is_some() && !matches!(self.duck, Duck::Out(_)) && !self.leaving() {
            self.start_swap();
        }
        let side = Side {
            key,
            machines,
            taps,
        };
        debug_assert_eq!(
            RunPlan::compile(&self.settings.patch).as_ref(),
            Ok(&self.plan),
            "the patch changed without its plan (MasterRack::set_settings)"
        );
        // play from the start: the LFOs and the CV inputs start over, as a render does
        if self.transport_playing && !self.was_playing && self.song_ticks <= 0.0 {
            self.reset_modulation();
        }
        self.was_playing = self.transport_playing;
        let n = left.len();
        let mut acc = Acc::default();
        // whether the rack is heard at the end of the call: POWER's duck may switch it within
        let was_on = self.settings.active;
        // the call in parts: one, or around the duck's fades and the swap
        let mut o = 0;
        loop {
            if let Duck::Out(k) = self.duck
                && k >= SWAP_FADE
            {
                // faded out: the new plan comes in, and fades in
                if let Some(mut u) = self.next.take() {
                    self.swap_in(&mut u);
                    self.spend(u);
                }
                self.duck = Duck::In(0);
            }
            let fade = match self.duck {
                Duck::None => None,
                Duck::Out(k) => Some((true, k)),
                Duck::In(k) => Some((false, k)),
            };
            let end = fade.map_or(n, |(_, k)| (o + SWAP_FADE - k).min(n));
            // in bypass, before or after POWER's swap, the mix goes by
            if self.settings.active {
                self.part_at = o;
                self.process_part(
                    &mut left[o..end],
                    &mut right[o..end],
                    side.part(o..end),
                    &mut acc,
                );
            }
            if let Some((out, k)) = fade {
                for (j, i) in (o..end).enumerate() {
                    let g = duck_gain(out, k + j);
                    left[i] = (left[i] as f64 * g) as f32;
                    right[i] = (right[i] as f64 * g) as f32;
                }
                let k = k + (end - o);
                self.duck = match (out, k >= SWAP_FADE) {
                    (true, _) => Duck::Out(k),
                    (false, false) => Duck::In(k),
                    (false, true) => Duck::None,
                };
            }
            o = end;
            if o >= n {
                break;
            }
        }
        if was_on || self.settings.active {
            self.finish_meters(&acc, n);
        }
    }

    /// One part of a call: the control blocks and the audio over `left` and `right`.
    fn process_part(&mut self, left: &mut [f32], right: &mut [f32], side: Side, acc: &mut Acc) {
        let n = left.len();
        if self.plan.has_ext() {
            self.ext.take_panels(&self.settings.ext);
        }
        if !self.patched() {
            // no cable: the LFOs only move on (for their LEDs), and the audio is the panel's,
            // in one pass over the call as before the modulation existed
            self.eff_valid = false;
            if self.plan.has_ext() {
                self.ext.end_cables();
            }
            let mut o = 0;
            while o < n {
                if self.ctl_left == 0 {
                    self.control_block(o, false);
                }
                let m = self.ctl_left.min(n - o);
                self.ctl_left -= m;
                o += m;
            }
            self.run(left, right, side, 0, false, acc);
        } else {
            if !self.eff_valid {
                // the cables were just plugged: a control block starts now, the LFOs with the
                // panel's controls
                self.ctl_left = 0;
                for &inst in self.plan.lfos() {
                    let lfo = &mut self.slots.lfo[inst as usize];
                    lfo.settings = self.settings.banks[inst as usize].lfo;
                    // every cable is new: no switch or step state from an earlier patch
                    lfo.forget_cables();
                }
            }
            let mut o = 0;
            while o < n {
                if self.ctl_left == 0 {
                    self.control_block(o, true);
                }
                let m = self.ctl_left.min(n - o);
                self.run(
                    &mut left[o..o + m],
                    &mut right[o..o + m],
                    side.part(o..o + m),
                    o,
                    true,
                    acc,
                );
                self.ctl_left -= m;
                o += m;
            }
        }
    }

    /// The rack's audio over `left` and `right`: the plan's steps slice by slice, each module
    /// with its bank (the panel's, or with `effective` the control block's), adding to the
    /// meters' accumulators. `at` is where in the part `left` begins.
    fn run(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        side: Side,
        at: usize,
        effective: bool,
        acc: &mut Acc,
    ) {
        // the song position of the first sample and of each one after, for the third-party modules
        let ticks = self.ticks_at(self.part_at + at);
        let per_sample = self.ticks_at(1) - self.song_ticks;
        let mut transport = ExtTransport {
            playing: self.transport_playing,
            tempo: self.song_tempo as f64 / 1000.0,
            ticks,
        };
        let Self {
            settings,
            eff,
            eff_cv,
            plan,
            master_in,
            metering,
            slots,
            bufs,
            transport_playing,
            crossing,
            ext,
            ..
        } = self;
        // the panel's banks without cables running, else the control block's with its cables
        let none = RackCvPatch::default();
        let (banks, cv) = if effective {
            (&*eff, &*eff_cv)
        } else {
            (&settings.banks, &none)
        };
        // the modules in the path (on, or switched by a cable: a cable never changes the delay)
        // and the latency at each input, ORB-ClassComp's key delay
        let has_ext = plan.has_ext();
        let paths = if has_ext {
            ext.paths(&settings.ext, cv)
        } else {
            ExtPaths::default()
        };
        let timeline = Timeline::new(plan, banks, cv, paths);
        // compared once per call: it is some KB
        let mut want = crossing.differs(&timeline).then_some(&timeline);
        let smooth_k = modules::smooth_k();
        let mut share = [1.0; SLICE];
        // the machines that come in and the taps, in rack floats: only the cabled ones cost
        // anything
        let mut machines = [SILENCE; MACHINES];
        let mut taps = [SILENCE; MACHINES];
        let mut fed = side.machines;
        for (fed, route) in fed.iter_mut().zip(plan.routes()) {
            *fed = fed.filter(|_| route == Route::Direct);
        }
        let mut fed_taps = side.taps;
        for (fed, heard) in fed_taps.iter_mut().zip(plan.taps()) {
            *fed = fed.filter(|_| heard);
        }

        let n = left.len();
        let mut o = 0;
        // at least one slice: an empty call still primes the modules and does their per-slice
        // setup, as the fixed chain did before its loop
        loop {
            let m = SLICE.min(n - o);
            crossing.slice(&mut want, m, &mut share);
            // MASTER IN's key buses (silence past a short key's end)
            let mut key_buf = SILENCE;
            if let Some(k) = side.key {
                read_slice(k, o, m, &mut key_buf);
            }
            let to = machines.iter_mut().chain(&mut taps);
            for (to, from) in to.zip(fed.into_iter().chain(fed_taps)) {
                if let Some(from) = from {
                    read_slice(from, o, m, to);
                }
            }
            for (s, step) in plan.steps().iter().enumerate() {
                let module = step.module;
                let ctx = SliceCtx {
                    n: m,
                    transport_playing: *transport_playing,
                    smooth_k,
                    path: crossing.path(s),
                    share: &share,
                    key: &key_buf,
                    key_delay: crossing.both(|t| t.at_input[s]),
                    in_delay: crossing.both(|t| t.delay[s]),
                };
                // a step's inputs come from earlier steps, whose buffers are below its own
                let (done, own) = bufs.split_at_mut(step.out_base as usize);
                let ins = step.inputs.map(|i| match i {
                    Some((MACHINE_STEP, machine)) => &machines[machine as usize],
                    Some((TAP_STEP, machine)) => &taps[machine as usize],
                    Some((from, port)) => {
                        &done[(plan.steps()[from as usize].out_base + port) as usize]
                    }
                    None => &SILENCE,
                });
                let src = ins[0];
                match module.kind {
                    ModuleKind::MasterIn => {
                        let [mix, key808, key909, ..] = own else {
                            unreachable!("MASTER IN has three outputs")
                        };
                        master_in.process(
                            &ctx,
                            &banks[0],
                            &left[o..o + m],
                            &right[o..o + m],
                            mix,
                            &mut acc.input_peak,
                        );
                        // the key outputs: each bus on both channels
                        for (out, bus) in [key808, key909].into_iter().zip(&key_buf) {
                            out[0][..m].copy_from_slice(&bus[..m]);
                            out[1][..m].copy_from_slice(&bus[..m]);
                        }
                    }
                    ModuleKind::MasterOut => {
                        // METERS, and MASTER OUT, which stores the floats (silence without a
                        // cable)
                        metering.process(&ctx, src, &mut acc.out);
                        for i in 0..m {
                            left[o + i] = src[0][i] as f32;
                            right[o + i] = src[1][i] as f32;
                        }
                    }
                    ModuleKind::Ext => {
                        let outputs = plan.ext(module.inst).map_or(0, |s| s.outputs());
                        let own = &mut own[..outputs];
                        ext.run(module.inst as usize, &ctx, &ins, own, transport);
                    }
                    _ => {
                        let bank = &banks[module.inst as usize];
                        let acc = &mut acc.modules[module.node()];
                        slots.process(module, &ctx, bank, &ins, own, acc);
                    }
                }
            }
            if has_ext {
                ext.end_of_slice(m);
            }
            o += m;
            if o >= n {
                break;
            }
            transport.ticks = ticks + o as f64 * per_sample;
        }
    }

    /// The meters of a call of `n` frames, from its accumulators.
    fn finish_meters(&mut self, acc: &Acc, n: usize) {
        let OutAcc {
            peak: out_peak,
            sum_ll,
            sum_rr,
            sum_lr,
        } = acc.out;
        let metering = &mut self.metering;
        let denom = (sum_ll * sum_rr).sqrt();
        if denom > 1e-12 {
            metering.correlation += 0.3 * (sum_lr / denom - metering.correlation);
        } else {
            metering.correlation *= 0.9;
        }

        self.meters.input_peak_l = acc.input_peak[0];
        self.meters.input_peak_r = acc.input_peak[1];
        self.meters.output_peak_l = out_peak[0];
        self.meters.output_peak_r = out_peak[1];
        let frames = n;
        let n = n.max(1) as f64;
        self.meters.output_rms_l = (sum_ll / n).sqrt() as f32;
        self.meters.output_rms_r = (sum_rr / n).sqrt() as f32;
        self.meters.lufs_momentary = metering.loudness(4) as f32;
        self.meters.lufs_short = metering.loudness(LUFS_RING) as f32;
        self.meters.correlation = metering.correlation.clamp(-1.0, 1.0) as f32;

        // each instance's, its default when it is not in the rack
        let mut mm = ModuleMeters {
            lfo: self.meters.modules.lfo,
            ext: self.meters.modules.ext,
            ..ModuleMeters::default()
        };
        if self.plan.has_ext() {
            self.ext.show_meters(frames, &mut mm.ext);
        }
        for i in 0..MAX_COPIES {
            let here = |kind| self.plan.contains(ModuleRef::new(kind, i as u8));
            let max = |kind| acc.modules[ModuleRef::new(kind, i as u8).node()].max;
            if here(ModuleKind::Compressor) {
                mm.compressor_gr_db[i] = max(ModuleKind::Compressor);
            }
            if here(ModuleKind::ClassComp) {
                mm.classcomp_gr_db[i] = max(ModuleKind::ClassComp);
            }
            if here(ModuleKind::Limiter) {
                mm.limiter_gr_db[i] = max(ModuleKind::Limiter);
            }
            if here(ModuleKind::Bitcrush) {
                mm.crush_peak[i] = max(ModuleKind::Bitcrush);
            }
            if here(ModuleKind::Vinyl) {
                mm.vinyl_turn[i] = (self.slots.vinyl[i].vinyl.wow_phase / (2.0 * PI)) as f32;
            }
            if here(ModuleKind::Rotary) {
                let rotary = &self.slots.rotary[i].rotary;
                mm.rotary[i] = RotaryMeter {
                    horn: (rotary.horn_phase / (2.0 * PI)) as f32,
                    drum: (rotary.drum_phase / (2.0 * PI)) as f32,
                    fast: rotary.fast,
                };
            }
            if !here(ModuleKind::Lfo) {
                mm.lfo[i] = LfoMeter::default();
            }
        }
        // the fields of one instance: the lowest-numbered in the rack
        let low = |kind| self.plan.lowest(kind);
        let d = MasterRackMeters::default();
        let m = &mut self.meters;
        m.compressor_gr_db =
            low(ModuleKind::Compressor).map_or(d.compressor_gr_db, |i| mm.compressor_gr_db[i]);
        m.limiter_gr_db = low(ModuleKind::Limiter).map_or(d.limiter_gr_db, |i| mm.limiter_gr_db[i]);
        m.classcomp_gr_db =
            low(ModuleKind::ClassComp).map_or(d.classcomp_gr_db, |i| mm.classcomp_gr_db[i]);
        m.crush_peak = low(ModuleKind::Bitcrush).map_or(d.crush_peak, |i| mm.crush_peak[i]);
        m.vinyl_turn = low(ModuleKind::Vinyl).map_or(d.vinyl_turn, |i| mm.vinyl_turn[i]);
        let rotary = low(ModuleKind::Rotary).map_or_else(RotaryMeter::default, |i| mm.rotary[i]);
        (m.rotary_horn, m.rotary_drum, m.rotary_fast) = (rotary.horn, rotary.drum, rotary.fast);
        let lfo = low(ModuleKind::Lfo).map_or_else(LfoMeter::default, |i| mm.lfo[i]);
        (m.lfo, m.lfo_sum, m.cv) = (lfo.out, lfo.sum, lfo.cv);
        m.modules = mm;
    }
}

/// Runs rendered audio through a rack, the way the audio callback would: `samples` is interleaved
/// 16-bit stereo (what `orb render` and the export produce) and the result has the same length.
///
/// With `settings.active` false the samples come back untouched. The rack's delay
/// ([`MasterRack::latency_samples`]) is compensated: the first output frames of the delay are
/// dropped and the tail is flushed with silence, so the audio stays in time with the original
/// and nothing is cut.
pub fn process_interleaved_i16(settings: &RackSettings, samples: &[i16]) -> Vec<i16> {
    process_interleaved_i16_keyed(settings, samples, &[], SongTransport::default())
}

/// [`process_interleaved_i16`] with the sidechain key: per frame, the TR-808's and the TR-909's
/// channel bus (`export_keyed`). A key shorter than the audio is silence past its end.
/// `transport` is the song's tempo and start position, for a synced LFO.
pub fn process_interleaved_i16_keyed(
    settings: &RackSettings,
    samples: &[i16],
    keys: &[[f32; 2]],
    transport: SongTransport,
) -> Vec<i16> {
    process_interleaved_i16_routed(settings, samples, keys, [&[]; MACHINES], transport)
}

/// [`process_interleaved_i16_keyed`] with the machines that are out of the mix, per frame
/// (`export_song_routed` for [`RackSettings::direct`]); an empty one is silence.
pub fn process_interleaved_i16_routed(
    settings: &RackSettings,
    samples: &[i16],
    keys: &[[f32; 2]],
    machines: [&[[f32; 2]]; MACHINES],
    transport: SongTransport,
) -> Vec<i16> {
    let none = ExtSlots::default();
    process_interleaved_i16_ext(settings, none, samples, keys, machines, transport).0
}

/// [`process_interleaved_i16_routed`] with the instances of the third-party modules, as
/// [`process_interleaved_f32_ext`].
pub fn process_interleaved_i16_ext(
    settings: &RackSettings,
    ext: ExtSlots,
    samples: &[i16],
    keys: &[[f32; 2]],
    machines: [&[[f32; 2]]; MACHINES],
    transport: SongTransport,
) -> (Vec<i16>, [ExtMeter; EXT_SLOTS]) {
    if !settings.active {
        return (samples.to_vec(), Default::default());
    }
    let (out, meters) =
        process_interleaved_f32_ext(settings, ext, samples, keys, machines, transport);
    let mut out: Vec<i16> = out
        .into_iter()
        .map(|v| (v * 32768.0).round().clamp(-32768.0, 32767.0) as i16)
        .collect();
    // an odd trailing sample (not a frame) is kept as it was
    out.extend_from_slice(&samples[samples.len() / 2 * 2..]);
    (out, meters)
}

/// [`process_interleaved_i16`] without the rounding to 16 bits: the rack's output as interleaved
/// stereo floats (full scale 1.0) of the same number of frames, for a 24-bit export. An odd
/// trailing sample is dropped. With `settings.active` false the samples are only converted.
pub fn process_interleaved_f32(settings: &RackSettings, samples: &[i16]) -> Vec<f32> {
    process_interleaved_f32_keyed(settings, samples, &[], SongTransport::default())
}

/// [`process_interleaved_f32`] with the sidechain key and the transport of
/// [`process_interleaved_i16_keyed`].
pub fn process_interleaved_f32_keyed(
    settings: &RackSettings,
    samples: &[i16],
    keys: &[[f32; 2]],
    transport: SongTransport,
) -> Vec<f32> {
    process_interleaved_f32_routed(settings, samples, keys, [&[]; MACHINES], transport)
}

/// [`process_interleaved_i16_routed`] without the rounding to 16 bits.
pub fn process_interleaved_f32_routed(
    settings: &RackSettings,
    samples: &[i16],
    keys: &[[f32; 2]],
    machines: [&[[f32; 2]]; MACHINES],
    transport: SongTransport,
) -> Vec<f32> {
    let none = ExtSlots::default();
    process_interleaved_f32_ext(settings, none, samples, keys, machines, transport).0
}

/// [`process_interleaved_f32_routed`] with the instances of the third-party modules, by slot,
/// made for this render; a module without one passes the audio. The rack has no clock, so no
/// module is stopped for its time. Returns the slots' meters too, at the end of the render:
/// [`ExtStatus::Stopped`] says which module failed, and at what song position.
///
/// Panics on an instance of another module than the patch has in its slot.
pub fn process_interleaved_f32_ext(
    settings: &RackSettings,
    ext: ExtSlots,
    samples: &[i16],
    keys: &[[f32; 2]],
    machines: [&[[f32; 2]]; MACHINES],
    transport: SongTransport,
) -> (Vec<f32>, [ExtMeter; EXT_SLOTS]) {
    let frames = samples.len() / 2;
    if !settings.active {
        let out = samples[..frames * 2].iter().map(|&v| v as f32 / 32768.0);
        return (out.collect(), Default::default());
    }
    // the plan, compiled once: the export never changes it (docs/modular_rack.md 6.7)
    let mut rack = MasterRack::with_ext(*settings, ext)
        .expect("a RackPatch is valid by construction, and each instance is of its slot's module");
    let delay = rack.latency_samples();
    let mut left = Vec::with_capacity(frames + delay);
    let mut right = Vec::with_capacity(frames + delay);
    for [l, r] in samples.as_chunks::<2>().0 {
        left.push(*l as f32 / 32768.0);
        right.push(*r as f32 / 32768.0);
    }
    left.resize(frames + delay, 0.0);
    right.resize(frames + delay, 0.0);
    let chunks = left.chunks_mut(4096).zip(right.chunks_mut(4096));
    // the key's and the machines' part of a chunk, as the callback has them
    let mut key = [[0.0; 4096]; 2];
    let mut outs = vec![[[0.0; 4096]; 2]; MACHINES];
    let read = |from: &[[f32; 2]], c: usize, to: &mut [[f32; 4096]; 2]| {
        let [l, r] = to;
        for (i, to) in l.iter_mut().zip(r).enumerate() {
            let x = from.get(c * 4096 + i).copied().unwrap_or([0.0; 2]);
            (*to.0, *to.1) = (x[0], x[1]);
        }
    };
    // the song position of each chunk's first frame: the sequencer moves `tempo * TEMPO_STEP`
    // ticks per 64-frame block
    let per_frame = transport.tempo as f64 * crate::seq::TEMPO_STEP / 64.0;
    rack.song_tempo = transport.tempo;
    for (c, (l, r)) in chunks.enumerate() {
        rack.song_ticks = transport.start_ticks + (c * 4096) as f64 * per_frame;
        read(keys, c, &mut key);
        for (from, to) in machines.iter().zip(&mut outs) {
            if !from.is_empty() {
                read(from, c, to);
            }
        }
        let ins: MachineIn = std::array::from_fn(|m| {
            (!machines[m].is_empty()).then(|| outs[m].each_ref().map(|b| &b[..]))
        });
        // the routes hold for the whole render, so a machine's tap is what its output is
        let key = Some(key.each_ref().map(|b| &b[..]));
        rack.process_stereo_tapped(l, r, key, ins, ins);
    }
    let mut out = Vec::with_capacity(frames * 2);
    for i in delay..frames + delay {
        out.push(left[i]);
        out.push(right[i]);
    }
    (out, rack.meters.modules.ext)
}

#[cfg(test)]
mod tests;
