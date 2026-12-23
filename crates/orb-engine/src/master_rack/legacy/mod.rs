//! FROZEN, test only (task-203, docs/modular_rack.md section 9): the fixed-chain Master Rack
//! of main `e4fcb4f`, `master_rack.rs` and `master_rack/{classcomp,lfo,params,rotary}.rs`
//! copied as they were, with their own settings types and registry and no use of the live rack
//! code. Only their unit tests were left out. The equivalence test (`master_rack/equivalence.rs`)
//! renders the modular rack's default patch against it bit for bit. Do not edit: a change here
//! is a change of the reference.
//!
//! One exception (task-265): the range of `input.trim_db` in `params.rs` is the live registry's
//! (-24 to +3 dB, it was -12 to +12), so that a scenario sets the same trim on both sides. The
//! processing is untouched.
//!
//! The original module comment follows.
//!
//! The Master Rack DSP processor for OpenRB-F38.
//!
//! Provides optional post-master processing, in this signal order:
//! - Input trim
//! - Sub-clean infrasonic high-pass filter (24 dB/oct, 20-40 Hz)
//! - 6-band parametric mastering EQ (low shelf, four bells with Q, high shelf; each band works on
//!   the stereo signal, the mid or the side), low and high cut filters (12/24 dB/oct), output gain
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
//! Every knob and switch has a stable key, a range and a curve in the parameter registry
//! ([`params`]), which also holds the CV input rule ([`params::apply_cv`]).
//!
//! # Modulation
//!
//! ORB-LFO2000 (`lfo.rs`, [`LfoUnitSettings`]) runs two LFOs whose CV outputs are patched
//! with cables ([`CvPatch`] in [`MasterRackSettings::cables`]) into the controls of the
//! registry. Per control block of [`LFO_BLOCK`] samples (a grid from the start of the
//! render) the rack computes the LFOs, builds an effective copy of the settings with
//! [`params::apply_cv`] on each patched control (the user's settings are never written), and
//! recalculates only the filters whose parameters moved. With no cable the audio is the one of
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
//! [`MasterRack::process_stereo`] never allocates: every buffer is a fixed-size array, and the
//! user-facing gains are smoothed per sample so moving a knob does not click.
//!
//! # Latency
//!
//! With the limiter enabled the output is delayed by [`LOOKAHEAD_SAMPLES`] samples, with
//! the vinyl unit on by [`VINYL_DELAY`] more, and with ORB-Rotary on by [`ROTARY_DELAY`] more
//! (see [`MasterRack::latency_samples`]); every other stage is zero-latency.

use std::f64::consts::{LN_2, PI};

mod classcomp;
mod lfo;
pub mod params;
mod rotary;

pub use classcomp::{
    CLASSCOMP_KEY_HZ, CLASSCOMP_RATIO_INF, CLASSCOMP_SOFT_KNEE_DB, ClassCompSettings, KeySource,
};
use classcomp::{ClassComp, ClassCompParams};
pub use lfo::{
    CV_DEFAULT_TRIM, CvCable, CvOutput, CvPatch, LFO_BLOCK, LFO_LAG_MAX_S, LFO_RATE_MAX_HZ,
    LFO_RATE_MIN_HZ, LFO_SEED, LFO_SHUFFLE_MAX, LfoSettings, LfoUnitSettings, PatchError,
    SYNC_DIVISIONS, SYNC_QUARTER, SyncDivision, TICKS_PER_BAR, Waveform,
};
use lfo::{Clock, Lfo};
use params::{CvHold, ParamId};
pub use rotary::{
    AUTO_JITTER_S, AUTO_MAX_S, AUTO_MIN_S, DRUM_FAST_HZ, DRUM_SLOW_HZ, HORN_FAST_HZ, HORN_SLOW_HZ,
    ROTARY_DELAY, RotarySettings, RotorSpeed, trim_factor,
};
use rotary::{Rotary, RotaryParams};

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
/// The length of the sidechain key's delay line: above the vinyl unit's and ORB-Rotary's
/// delays together.
const KEY_LINE: usize = 256;
const _: () = assert!(VINYL_DELAY + ROTARY_DELAY < KEY_LINE);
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

/// Overall Master Rack Settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MasterRackSettings {
    /// Global Master Power: false = Bypass (100% clean ReBirth original).
    pub active: bool,
    /// Pre-gain / input trim in dB (-12.0 to +12.0).
    pub input_trim_db: f32,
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
        }
    }
}

/// Which of the units that delay the audio are in the signal path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DelayPaths {
    pub vinyl: bool,
    pub rotary: bool,
    pub limiter: bool,
}

/// The ON switches whose units delay the audio (the vinyl unit, ORB-Rotary, the limiter).
const DELAY_SWITCH_KEYS: [&str; 3] = ["vinyl.enabled", "rotary.enabled", "limiter.enabled"];

impl MasterRackSettings {
    /// The units that delay the audio and are in the path: those that are on, and those whose
    /// ON switch a CV cable drives. Such a unit stays in the path while the cable switches it
    /// off (its dry signal goes through the same delay), so a cable never moves the timeline:
    /// the rack's latency, the sidechain key's delay and the export's compensation stay put.
    pub fn delay_paths(&self) -> DelayPaths {
        let mut cabled = [false; 3];
        for c in self.cables.cables() {
            let key = c.to.key();
            for (flag, k) in cabled.iter_mut().zip(DELAY_SWITCH_KEYS) {
                *flag |= key == k;
            }
        }
        DelayPaths {
            vinyl: self.vinyl.enabled || cabled[0],
            rotary: self.rotary.enabled || cabled[1],
            limiter: self.limiter.enabled || cabled[2],
        }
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
}

/// A modulated control in [`MasterRackMeters::cv`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CvMeter {
    pub to: ParamId,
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
#[derive(Debug, Clone, Copy)]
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

/// The filter of EQ band `index` (identity for a band that is off or has no gain).
fn band_filter(index: usize, band: &EqBand) -> Biquad {
    let mut f = Biquad::default();
    if !band.enabled || band.gain_db.abs() < 0.01 {
        return f;
    }
    let fc = (band.freq as f64).clamp(20.0, EQ_MAX_HZ);
    let (gain, q) = (band.gain_db as f64, (band.q as f64).clamp(0.1, 18.0));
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
    /// Per channel: the cartridge's high-pass, resonance and low-pass.
    cart: [[Biquad; 3]; 2],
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
            cart: [[Biquad::default(); 3]; 2],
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
    /// Sets the cartridge's filters for `v` (the state is kept).
    fn set_cartridge(&mut self, v: &VinylSettings) {
        let voice = v.cartridge.voice();
        let wear = (v.wear as f64).clamp(0.0, 1.0);
        let lp = (voice.lp_hz * (1.0 - 0.55 * wear)).clamp(1_000.0, EQ_MAX_HZ);
        for ch in &mut self.cart {
            ch[0].set_highpass(voice.hp_hz);
            ch[1].set_peaking(voice.peak_hz, voice.peak_db, voice.peak_q);
            ch[2].set_lowpass(lp);
        }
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

    #[inline]
    fn process(&mut self, l: f64, r: f64, p: &VinylParams, k: f64, k_gate: f64) -> (f64, f64) {
        if !self.primed {
            self.sm_mix.cur = p.mix;
            self.sm_gate.cur = p.gate;
            self.primed = true;
        }
        let mix = self.sm_mix.step(p.mix, k);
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
        let flutter = p.flutter_depth * self.flutter_phase.sin()
            + p.flutter2_depth * self.flutter2_phase.sin();
        let m = (p.wow_depth * wow + flutter) * gate;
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

        // the cartridge picks up the groove: the music and the noise alike
        let mut wet = [wl + noise[0], wr + noise[1]];
        for (x, ch) in wet.iter_mut().zip(self.cart.iter_mut()) {
            let mut y = *x;
            for b in ch.iter_mut() {
                y = b.process(y);
            }
            *x = (p.drive_gain * y).tanh() / p.drive_gain;
        }
        (
            dry_l + mix * (wet[0] - dry_l),
            dry_r + mix * (wet[1] - dry_r),
        )
    }
}

/// The meters' accumulators over one call (its control blocks add to them in order).
#[derive(Debug, Clone, Copy, Default)]
struct Acc {
    in_pk_l: f32,
    in_pk_r: f32,
    out_pk_l: f32,
    out_pk_r: f32,
    max_comp_gr: f32,
    max_lim_gr: f32,
    crush_pk: f32,
    max_cc_gr: f32,
    sum_ll: f64,
    sum_rr: f64,
    sum_lr: f64,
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

/// The stateful Master Rack processor.
#[derive(Debug, Clone)]
pub struct MasterRack {
    pub settings: MasterRackSettings,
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

    // ORB-LFO2000 and the CV cables
    lfo: Lfo,
    /// The LFO controls the LFOs ran with in the last control block (the panel's, or modulated
    /// by a cable in the block before).
    lfo_settings: LfoUnitSettings,
    /// The samples left in the current control block (0: a block starts with the next sample).
    ctl_left: usize,
    /// The effective settings of the current control block, when cables are plugged.
    eff: MasterRackSettings,
    eff_valid: bool,
    /// The settings the filters' coefficients were computed from.
    filters_for: MasterRackSettings,
    /// Per output jack: the state of its cable's CV input, and the cable it belongs to (a
    /// new cable starts from a fresh state).
    cv_hold: [CvHold; CvOutput::COUNT],
    cv_cables: [Option<CvCable>; CvOutput::COUNT],
    /// Whether the transport played in the last call (play from the start resets the LFOs).
    was_playing: bool,

    // Vinyl simulator
    vinyl: Vinyl,
    vinyl_was_on: bool,

    // Bitcrusher: the held samples, the hold phase, the high crush's crossover low-pass
    crush_hold: [f64; 2],
    crush_phase: f64,
    crush_low: [f64; 2],

    // Sub-clean: two cascaded sections per channel
    sub_clean_l: [Biquad; 2],
    sub_clean_r: [Biquad; 2],

    // EQ: the cut filters per channel (two sections each); per band the filter of the left or
    // mid path (`[0]`) and of the right or side path (`[1]`)
    eq_low_cut: [[Biquad; 2]; 2],
    eq_high_cut: [[Biquad; 2]; 2],
    eq_bands: [[Biquad; 2]; EQ_BANDS],

    // Bass mono: a 24 dB/oct high-pass (two cascaded sections) on the side signal
    side_hp: [Biquad; 2],

    // Saturation
    sat_l: Adaa,
    sat_r: Adaa,
    dc_l: DcBlock,
    dc_r: DcBlock,

    // Compressor
    comp_sidechain_l: Biquad,
    comp_sidechain_r: Biquad,
    /// The smoothed gain reduction in dB (positive).
    comp_gr: f64,
    /// A slow average of the gain reduction, for the auto release.
    comp_slow: f64,

    // ORB-Rotary and ORB-ClassComp
    rotary: Rotary,
    rotary_was_on: bool,
    classcomp: ClassComp,
    /// The sidechain key (the TR-808's and the TR-909's channel) delayed as much as the audio
    /// is before ORB-ClassComp (the vinyl unit's and ORB-Rotary's delays), so the key stays in
    /// time with what it compresses.
    key_line: [[f64; 2]; KEY_LINE],
    key_pos: usize,

    // Limiter
    limiter_audio_l: [f64; LOOKAHEAD_SAMPLES + 1],
    limiter_audio_r: [f64; LOOKAHEAD_SAMPLES + 1],
    limiter_audio_pos: usize,
    limiter_target: [f64; LIMITER_WINDOW],
    limiter_smooth: [f64; LIMITER_WINDOW],
    limiter_pos: usize,
    limiter_env: f64,
    limiter_hist_l: [f64; ISP_TAPS],
    limiter_hist_r: [f64; ISP_TAPS],
    isp: IspFir,

    // Parameter smoothers
    sm_trim: Smooth,
    sm_width: Smooth,
    sm_sat_mix: Smooth,
    sm_comp_makeup: Smooth,
    sm_comp_mix: Smooth,
    sm_boost: Smooth,
    sm_eq_out: Smooth,
    sm_crush_mix: Smooth,
    sm_crush_level: Smooth,
    sm_cc_in: Smooth,
    sm_cc_out: Smooth,
    primed: bool,

    // Loudness meter (BS.1770 K-weighting, 100 ms sub-blocks)
    k_shelf_l: Biquad,
    k_shelf_r: Biquad,
    k_high_l: Biquad,
    k_high_r: Biquad,
    lufs_ring: [f64; LUFS_RING],
    lufs_head: usize,
    lufs_filled: usize,
    lufs_part_sum: f64,
    lufs_part_n: usize,
    correlation: f64,
}

impl Default for MasterRack {
    fn default() -> Self {
        let mut rack = Self {
            settings: MasterRackSettings::default(),
            meters: MasterRackMeters::default(),
            transport_playing: true,
            song_tempo: 120_000,
            song_ticks: 0.0,
            lfo: Lfo::default(),
            lfo_settings: LfoUnitSettings::default(),
            ctl_left: 0,
            eff: MasterRackSettings::default(),
            eff_valid: false,
            filters_for: MasterRackSettings::default(),
            cv_hold: [CvHold::default(); CvOutput::COUNT],
            cv_cables: [None; CvOutput::COUNT],
            was_playing: false,
            vinyl: Vinyl::default(),
            vinyl_was_on: false,
            crush_hold: [0.0; 2],
            crush_phase: 1.0,
            crush_low: [0.0; 2],
            sub_clean_l: [Biquad::default(); 2],
            sub_clean_r: [Biquad::default(); 2],
            eq_low_cut: [[Biquad::default(); 2]; 2],
            eq_high_cut: [[Biquad::default(); 2]; 2],
            eq_bands: [[Biquad::default(); 2]; EQ_BANDS],
            side_hp: [Biquad::default(); 2],
            sat_l: Adaa::default(),
            sat_r: Adaa::default(),
            dc_l: DcBlock::default(),
            dc_r: DcBlock::default(),
            comp_sidechain_l: Biquad::default(),
            comp_sidechain_r: Biquad::default(),
            comp_gr: 0.0,
            comp_slow: 0.0,
            rotary: Rotary::default(),
            rotary_was_on: false,
            classcomp: ClassComp::default(),
            key_line: [[0.0; 2]; KEY_LINE],
            key_pos: 0,
            limiter_audio_l: [0.0; LOOKAHEAD_SAMPLES + 1],
            limiter_audio_r: [0.0; LOOKAHEAD_SAMPLES + 1],
            limiter_audio_pos: 0,
            limiter_target: [1.0; LIMITER_WINDOW],
            limiter_smooth: [1.0; LIMITER_WINDOW],
            limiter_pos: 0,
            limiter_env: 1.0,
            limiter_hist_l: [0.0; ISP_TAPS],
            limiter_hist_r: [0.0; ISP_TAPS],
            isp: IspFir::new(),
            sm_trim: Smooth::default(),
            sm_width: Smooth::default(),
            sm_sat_mix: Smooth::default(),
            sm_comp_makeup: Smooth::default(),
            sm_comp_mix: Smooth::default(),
            sm_boost: Smooth::default(),
            sm_eq_out: Smooth::default(),
            sm_crush_mix: Smooth::default(),
            sm_crush_level: Smooth::default(),
            sm_cc_in: Smooth::default(),
            sm_cc_out: Smooth::default(),
            primed: false,
            k_shelf_l: Biquad::default(),
            k_shelf_r: Biquad::default(),
            k_high_l: Biquad::default(),
            k_high_r: Biquad::default(),
            lufs_ring: [0.0; LUFS_RING],
            lufs_head: 0,
            lufs_filled: 0,
            lufs_part_sum: 0.0,
            lufs_part_n: 0,
            correlation: 0.0,
        };
        rack.recalculate_filters();
        rack
    }
}

impl MasterRack {
    pub fn new() -> Self {
        Self::default()
    }

    /// The delay the rack adds to the audio, in samples, while the rack is active: the limiter's
    /// lookahead when the limiter is on, plus [`VINYL_DELAY`] when the vinyl unit is on and
    /// [`ROTARY_DELAY`] when ORB-Rotary is. A unit whose ON switch a CV cable drives counts as
    /// on ([`MasterRackSettings::delay_paths`]): the latency stays the same while it toggles.
    pub fn latency_samples(&self) -> usize {
        let s = &self.settings;
        if !s.active {
            return 0;
        }
        let p = s.delay_paths();
        let limiter = if p.limiter { LOOKAHEAD_SAMPLES } else { 0 };
        let vinyl = if p.vinyl { VINYL_DELAY } else { 0 };
        let rotary = if p.rotary { ROTARY_DELAY } else { 0 };
        limiter + vinyl + rotary
    }

    /// Reset all internal filter memories, delay lines, envelopes and meters.
    pub fn reset(&mut self) {
        for b in self
            .sub_clean_l
            .iter_mut()
            .chain(self.sub_clean_r.iter_mut())
        {
            b.reset();
        }
        for b in [
            &mut self.comp_sidechain_l,
            &mut self.comp_sidechain_r,
            &mut self.k_shelf_l,
            &mut self.k_shelf_r,
            &mut self.k_high_l,
            &mut self.k_high_r,
        ] {
            b.reset();
        }
        for b in &mut self.side_hp {
            b.reset();
        }
        for b in self
            .eq_low_cut
            .iter_mut()
            .chain(self.eq_high_cut.iter_mut())
            .flatten()
            .chain(self.eq_bands.iter_mut().flatten())
        {
            b.reset();
        }
        self.vinyl = Vinyl::default();
        self.vinyl_was_on = false;
        self.crush_hold = [0.0; 2];
        self.crush_phase = 1.0;
        self.crush_low = [0.0; 2];
        self.sat_l = Adaa::default();
        self.sat_r = Adaa::default();
        self.dc_l = DcBlock::default();
        self.dc_r = DcBlock::default();
        self.comp_gr = 0.0;
        self.comp_slow = 0.0;
        self.rotary = Rotary::default();
        self.rotary_was_on = false;
        self.classcomp = ClassComp::default();
        self.key_line = [[0.0; 2]; KEY_LINE];
        self.key_pos = 0;
        self.limiter_audio_l.fill(0.0);
        self.limiter_audio_r.fill(0.0);
        self.limiter_audio_pos = 0;
        self.limiter_target.fill(1.0);
        self.limiter_smooth.fill(1.0);
        self.limiter_pos = 0;
        self.limiter_env = 1.0;
        self.limiter_hist_l = [0.0; ISP_TAPS];
        self.limiter_hist_r = [0.0; ISP_TAPS];
        self.primed = false;
        self.lufs_ring.fill(0.0);
        self.lufs_head = 0;
        self.lufs_filled = 0;
        self.lufs_part_sum = 0.0;
        self.lufs_part_n = 0;
        self.correlation = 0.0;
        self.meters = MasterRackMeters::default();
        self.reset_modulation();
        self.was_playing = false;
    }

    /// Back to the start of a render for ORB-LFO2000 and the cables: the LFOs, the control
    /// block grid and the CV inputs' state.
    fn reset_modulation(&mut self) {
        self.lfo.reset();
        self.ctl_left = 0;
        self.eff_valid = false;
        self.cv_hold = [CvHold::default(); CvOutput::COUNT];
        self.cv_cables = [None; CvOutput::COUNT];
    }

    /// Recompute all filter coefficients from current settings.
    pub fn recalculate_filters(&mut self) {
        let s = self.settings;
        self.set_filters(&s, None);
        self.k_shelf_l.set_k_shelf();
        self.k_shelf_r.set_k_shelf();
        self.k_high_l.set_k_highpass();
        self.k_high_r.set_k_highpass();
    }

    /// Sets the coefficients of the filters `s` sets (sub clean, the EQ's cuts and bands, bass
    /// mono, the compressor's sidechain), keeping their state; with `old`, only those whose
    /// parameters differ from `old`'s.
    fn set_filters(&mut self, s: &MasterRackSettings, old: Option<&MasterRackSettings>) {
        let moved = |f: &dyn Fn(&MasterRackSettings) -> bool| old.is_none_or(f);
        if moved(&|o| o.sub_clean.cutoff_hz != s.sub_clean.cutoff_hz) {
            let sub_fc = s.sub_clean.cutoff_hz as f64;
            for b in self
                .sub_clean_l
                .iter_mut()
                .chain(self.sub_clean_r.iter_mut())
            {
                b.set_highpass(sub_fc);
            }
        }

        let eq = s.eq;
        if moved(&|o| o.eq.low_cut != eq.low_cut) {
            for ch in 0..2 {
                set_cut(&mut self.eq_low_cut[ch], &eq.low_cut, true);
            }
        }
        if moved(&|o| o.eq.high_cut != eq.high_cut) {
            for ch in 0..2 {
                set_cut(&mut self.eq_high_cut[ch], &eq.high_cut, false);
            }
        }
        for (i, (pair, band)) in self.eq_bands.iter_mut().zip(&eq.bands).enumerate() {
            // the target (stereo, mid, side) picks the path, not the coefficients
            let same = |o: &MasterRackSettings| {
                let b = &o.eq.bands[i];
                (b.enabled, b.freq, b.gain_db, b.q)
                    == (band.enabled, band.freq, band.gain_db, band.q)
            };
            if old.is_some_and(same) {
                continue;
            }
            let f = band_filter(i, band);
            for b in pair {
                // keep the state, take the new coefficients
                (b.b0, b.b1, b.b2, b.a1, b.a2) = (f.b0, f.b1, f.b2, f.a1, f.a2);
            }
        }

        if moved(&|o| o.stereo.bass_mono_freq != s.stereo.bass_mono_freq) {
            let cross_fc = s.stereo.bass_mono_freq as f64;
            for b in &mut self.side_hp {
                b.set_highpass(cross_fc);
            }
        }

        if moved(&|o| o.compressor.sidechain_hz != s.compressor.sidechain_hz) {
            let sc_fc = (s.compressor.sidechain_hz as f64).clamp(20.0, 300.0);
            self.comp_sidechain_l.set_highpass(sc_fc);
            self.comp_sidechain_r.set_highpass(sc_fc);
        }
        self.filters_for = *s;
    }

    /// Starts a control block `offset` samples into the call: the LFOs' outputs, and with
    /// cables (`patched`) the block's effective settings and the filters that moved.
    fn control_block(&mut self, offset: usize, patched: bool) {
        let mut ticks = self.song_ticks;
        if self.transport_playing {
            // the sequencer moves `tempo * TEMPO_STEP` ticks per 64-sample block
            let per_sample = self.song_tempo as f64 * crate::seq::TEMPO_STEP / 64.0;
            ticks += offset as f64 * per_sample;
        }
        if !patched {
            self.lfo_settings = self.settings.lfo;
        }
        let out = self.lfo.step(&self.lfo_settings, Clock { ticks });
        self.meters.lfo = out.map(|v| v as f32);
        self.meters.lfo_sum = CvOutput::SUM.value(out) as f32;
        if patched {
            let base = self.settings;
            let mut eff = base;
            for (i, slot) in base.cables.slots().iter().enumerate() {
                if self.cv_cables[i].map(|c| (c.from, c.to)) != slot.map(|c| (c.from, c.to)) {
                    // a new cable (or none): its input starts fresh
                    self.cv_hold[i].reset();
                }
                self.cv_cables[i] = *slot;
                self.meters.cv[i] = slot.map(|c| {
                    let cv = c.from.value(out);
                    let v = params::apply_cv(&base, c.to, cv, c.trim as f64, &mut self.cv_hold[i]);
                    let p = c.to.param();
                    p.set(&mut eff, v);
                    CvMeter {
                        to: c.to,
                        norm: p.get_norm(&eff) as f32,
                    }
                });
            }
            let old = self.filters_for;
            self.set_filters(&eff, Some(&old));
            self.lfo_settings = eff.lfo;
            self.eff = eff;
            self.eff_valid = true;
        } else {
            self.meters.cv = [None; CvOutput::COUNT];
            self.eff_valid = false;
        }
        self.ctl_left = LFO_BLOCK;
    }

    /// The loudness in LUFS over the last `blocks` 100 ms sub-blocks: the completed ones and the
    /// one being filled, so the window is between `blocks - 1` and `blocks` sub-blocks long.
    fn loudness(&self, blocks: usize) -> f64 {
        let done = self.lufs_filled.min(blocks.saturating_sub(1));
        let mut sum = self.lufs_part_sum;
        let mut count = self.lufs_part_n as f64;
        for i in 0..done {
            let idx = (self.lufs_head + LUFS_RING - 1 - i) % LUFS_RING;
            sum += self.lufs_ring[idx];
            count += LUFS_SUB_BLOCK as f64;
        }
        if count < 1.0 {
            return LUFS_FLOOR;
        }
        let mean_square = sum / count;
        if mean_square <= 1e-12 {
            return LUFS_FLOOR;
        }
        (-0.691 + 10.0 * mean_square.log10()).max(LUFS_FLOOR)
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
        assert_eq!(left.len(), right.len());
        if !self.settings.active {
            return;
        }
        // play from the start: the LFOs and the CV inputs start over, as a render does
        if self.transport_playing && !self.was_playing && self.song_ticks <= 0.0 {
            self.reset_modulation();
        }
        self.was_playing = self.transport_playing;
        let n = left.len();
        let mut acc = Acc::default();
        if self.settings.cables.is_empty() {
            // no cable: the LFOs only move on (for their LEDs), and the audio is the panel's,
            // in one pass over the call as before the modulation existed
            self.eff_valid = false;
            let mut o = 0;
            while o < n {
                if self.ctl_left == 0 {
                    self.control_block(o, false);
                }
                let m = self.ctl_left.min(n - o);
                self.ctl_left -= m;
                o += m;
            }
            let s = self.settings;
            self.run(left, right, key, &s, &mut acc);
        } else {
            if !self.eff_valid {
                // the cables were just plugged: a control block starts now, the LFOs with the
                // panel's controls
                self.ctl_left = 0;
                self.lfo_settings = self.settings.lfo;
                // every cable is new: no switch or step state from an earlier patch
                self.cv_hold = [CvHold::default(); CvOutput::COUNT];
                self.cv_cables = [None; CvOutput::COUNT];
            }
            let mut o = 0;
            while o < n {
                if self.ctl_left == 0 {
                    self.control_block(o, true);
                }
                let m = self.ctl_left.min(n - o);
                let part =
                    |k: &[f32]| -> std::ops::Range<usize> { o.min(k.len())..(o + m).min(k.len()) };
                let key_part = key.map(|[a, b]| [&a[part(a)], &b[part(b)]]);
                let s = self.eff;
                self.run(
                    &mut left[o..o + m],
                    &mut right[o..o + m],
                    key_part,
                    &s,
                    &mut acc,
                );
                self.ctl_left -= m;
                o += m;
            }
        }
        self.finish_meters(&acc, n);
    }

    /// The rack's audio over `left` and `right` with the settings `s` (the panel's, or a
    /// control block's effective ones), adding to the meters' accumulators.
    fn run(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        key: Option<[&[f32]; 2]>,
        s: &MasterRackSettings,
        acc: &mut Acc,
    ) {
        let s = *s;
        let key_ch = match s.classcomp.key {
            KeySource::Mix => None,
            KeySource::Tr808 => Some(0),
            KeySource::Tr909 => Some(1),
        };
        // the units in the path: those on, and those a cable switches (a cable never changes
        // the delay; with no cable these are the ON switches)
        let paths = s.delay_paths();
        // the key waits as long as the audio does before ORB-ClassComp
        let key_delay =
            if paths.vinyl { VINYL_DELAY } else { 0 } + if paths.rotary { ROTARY_DELAY } else { 0 };

        let trim_t = 10.0f64.powf(s.input_trim_db as f64 / 20.0);
        let width_t = s.stereo.width as f64;
        let smooth_k = 1.0 - (-1.0 / (SMOOTH_SECONDS * SAMPLE_RATE)).exp();

        let sc_enabled = s.sub_clean.enabled;
        let eq_enabled = s.eq.enabled;
        let eq_low_cut = s.eq.low_cut.enabled;
        let eq_high_cut = s.eq.high_cut.enabled;
        let eq_out_t = 10.0f64.powf(s.eq.output_db as f64 / 20.0);
        let mut eq_target = [None; EQ_BANDS];
        for (t, band) in eq_target.iter_mut().zip(&s.eq.bands) {
            if band.enabled && band.gain_db.abs() >= 0.01 {
                *t = Some(band.target);
            }
        }
        let eq_ms = eq_target
            .iter()
            .any(|t| matches!(t, Some(EqTarget::Mid | EqTarget::Side)));
        let stereo_enabled = s.stereo.enabled;
        let bass_mono = s.stereo.bass_mono_enabled;

        let vinyl_enabled = paths.vinyl;
        // switched off by a cable: still in the path, all dry (the mix glides to 0)
        let mut vinyl_s = s.vinyl;
        if !vinyl_s.enabled {
            vinyl_s.mix = 0.0;
        }
        let vinyl = VinylParams::new(&vinyl_s, self.transport_playing);
        // the record starts and stops in about 150 ms
        let vinyl_gate_k = 1.0 - (-1.0 / (0.150 * SAMPLE_RATE)).exp();
        if vinyl_enabled && !self.vinyl_was_on {
            // a unit switched on starts clean: no stale audio in its delay line
            self.vinyl = Vinyl::default();
        }
        self.vinyl_was_on = vinyl_enabled;
        if vinyl_enabled {
            self.vinyl.set_cartridge(&vinyl_s);
        }

        let crush_enabled = s.bitcrush.enabled;
        let crush_step = s.bitcrush.rate_hz() / SAMPLE_RATE;
        let crush_levels = 2.0f64.powf((s.bitcrush.bits as f64).clamp(1.0, 16.0));
        let crush_mode = s.bitcrush.mode;
        let crush_mix_t = (s.bitcrush.mix as f64).clamp(0.0, 1.0);
        let crush_level_t = 10.0f64.powf((s.bitcrush.level_db as f64).clamp(-24.0, 6.0) / 20.0);
        let crush_lp_k = 1.0 - (-2.0 * PI * HIGH_CRUSH_HZ / SAMPLE_RATE).exp();

        let sat_enabled = s.saturation.enabled && s.saturation.drive > 0.01;
        let shaper = Shaper::new(
            (s.saturation.drive as f64).clamp(0.0, 20.0),
            (s.saturation.warmth as f64).clamp(0.0, 1.0),
        );
        let sat_mix_t = (s.saturation.mix as f64).clamp(0.0, 1.0);

        let comp_enabled = s.compressor.enabled;
        let comp_thresh = s.compressor.threshold_db as f64;
        let comp_ratio = (s.compressor.ratio as f64).max(1.0);
        let comp_knee = (s.compressor.knee_db as f64).clamp(0.0, 24.0);
        let comp_makeup_t = 10.0f64.powf(s.compressor.makeup_db as f64 / 20.0);
        let comp_mix_t = (s.compressor.mix as f64).clamp(0.0, 1.0);
        let comp_att =
            (-1.0 / ((s.compressor.attack_ms as f64).max(0.1) * 0.001 * SAMPLE_RATE)).exp();
        let comp_auto = s.compressor.release_ms < 0.0;
        let comp_rel_fixed =
            (-1.0 / ((s.compressor.release_ms as f64).max(10.0) * 0.001 * SAMPLE_RATE)).exp();
        // auto release: 60 ms for a transient, up to 900 ms after sustained compression
        let comp_rel_fast = (-1.0 / (0.060 * SAMPLE_RATE)).exp();
        let comp_rel_slow = (-1.0 / (0.900 * SAMPLE_RATE)).exp();
        let comp_slow_k = 1.0 - (-1.0 / (2.0 * SAMPLE_RATE)).exp();
        let comp_sc_hpf = s.compressor.sidechain_hpf;

        let rotary_enabled = paths.rotary;
        // switched off by a cable: still in the path, dry at unity (mix and volume glide)
        let mut rotary_s = s.rotary;
        if !rotary_s.enabled {
            rotary_s.mix = 0.0;
            rotary_s.volume_db = 0.0;
        }
        let rotary = RotaryParams::new(&rotary_s);
        if rotary_enabled && !self.rotary_was_on {
            // a unit switched on starts clean: no stale audio in its delay lines
            self.rotary = Rotary::default();
        }
        self.rotary_was_on = rotary_enabled;
        if rotary_enabled {
            self.rotary.prepare(&rotary);
        }

        let cc_enabled = s.classcomp.enabled;
        let cc = ClassCompParams::new(&s.classcomp);

        let lim_enabled = s.limiter.enabled;
        // switched off by a cable: the lookahead delay stays, without the gain
        let lim_path = paths.limiter;
        let lim_true_peak = s.limiter.true_peak;
        let lim_boost_t = 10.0f64.powf(s.limiter.boost_db as f64 / 20.0);
        let lim_ceiling = 10.0f64.powf(s.limiter.ceiling_db as f64 / 20.0);
        let lim_rel = (-1.0 / ((s.limiter.release_ms as f64).max(5.0) * 0.001 * SAMPLE_RATE)).exp();
        let lim_clip = s
            .limiter
            .soft_clip
            .then_some(s.limiter.soft_clip_amount as f64);

        if !self.primed {
            self.sm_trim.cur = trim_t;
            self.sm_width.cur = width_t;
            self.sm_sat_mix.cur = sat_mix_t;
            self.sm_comp_makeup.cur = comp_makeup_t;
            self.sm_comp_mix.cur = comp_mix_t;
            self.sm_boost.cur = lim_boost_t;
            self.sm_eq_out.cur = eq_out_t;
            self.sm_crush_mix.cur = crush_mix_t;
            self.sm_crush_level.cur = crush_level_t;
            self.sm_cc_in.cur = cc.input_target();
            self.sm_cc_out.cur = cc.output_target();
            self.primed = true;
        }
        if !sat_enabled {
            self.sat_l.primed = false;
            self.sat_r.primed = false;
        }

        let Acc {
            mut in_pk_l,
            mut in_pk_r,
            mut out_pk_l,
            mut out_pk_r,
            mut max_comp_gr,
            mut max_lim_gr,
            mut crush_pk,
            mut max_cc_gr,
            mut sum_ll,
            mut sum_rr,
            mut sum_lr,
        } = *acc;

        for (i, (l_sample, r_sample)) in left.iter_mut().zip(right.iter_mut()).enumerate() {
            // the sidechain key: in, and out delayed
            let kin = key.map_or([0.0; 2], |[a, b]| {
                [
                    a.get(i).copied().unwrap_or(0.0) as f64,
                    b.get(i).copied().unwrap_or(0.0) as f64,
                ]
            });
            self.key_line[self.key_pos] = kin;
            let kout = self.key_line[(self.key_pos + KEY_LINE - key_delay) % KEY_LINE];
            self.key_pos = (self.key_pos + 1) % KEY_LINE;
            let ext_key = key_ch.map(|c| kout[c]);

            let trim = self.sm_trim.step(trim_t, smooth_k);
            let width = self.sm_width.step(width_t, smooth_k);
            let sat_mix = self.sm_sat_mix.step(sat_mix_t, smooth_k);
            let comp_makeup = self.sm_comp_makeup.step(comp_makeup_t, smooth_k);
            let comp_mix = self.sm_comp_mix.step(comp_mix_t, smooth_k);
            let lim_boost = self.sm_boost.step(lim_boost_t, smooth_k);
            let eq_out = self.sm_eq_out.step(eq_out_t, smooth_k);
            let crush_mix = self.sm_crush_mix.step(crush_mix_t, smooth_k);
            let crush_level = self.sm_crush_level.step(crush_level_t, smooth_k);
            let cc_in = self.sm_cc_in.step(cc.input_target(), smooth_k);
            let cc_out = self.sm_cc_out.step(cc.output_target(), smooth_k);

            let mut l = *l_sample as f64 * trim;
            let mut r = *r_sample as f64 * trim;

            in_pk_l = in_pk_l.max(l.abs() as f32);
            in_pk_r = in_pk_r.max(r.abs() as f32);

            // 1. Sub-Clean (24 dB/oct)
            if sc_enabled {
                l = cascade(&mut self.sub_clean_l, l);
                r = cascade(&mut self.sub_clean_r, r);
            }

            // 2. Parametric mastering EQ: cuts, stereo bands, then mid/side bands, output gain
            if eq_enabled {
                if eq_low_cut {
                    l = cascade(&mut self.eq_low_cut[0], l);
                    r = cascade(&mut self.eq_low_cut[1], r);
                }
                if eq_high_cut {
                    l = cascade(&mut self.eq_high_cut[0], l);
                    r = cascade(&mut self.eq_high_cut[1], r);
                }
                for (pair, target) in self.eq_bands.iter_mut().zip(&eq_target) {
                    if *target == Some(EqTarget::Stereo) {
                        l = pair[0].process(l);
                        r = pair[1].process(r);
                    }
                }
                if eq_ms {
                    let mut mid = 0.5 * (l + r);
                    let mut side = 0.5 * (l - r);
                    for (pair, target) in self.eq_bands.iter_mut().zip(&eq_target) {
                        match target {
                            Some(EqTarget::Mid) => mid = pair[0].process(mid),
                            Some(EqTarget::Side) => side = pair[1].process(side),
                            _ => {}
                        }
                    }
                    l = mid + side;
                    r = mid - side;
                }
                l *= eq_out;
                r *= eq_out;
            }

            // 3. Stereo Management & Bass Mono
            //
            // Bass mono high-passes the side signal (24 dB/oct), so what is below the
            // crossover is mono and a mono input passes untouched. (Subtracting a low-passed
            // copy instead cannot cancel: the low-pass lags in phase, and at 40 Hz with a 100 Hz
            // crossover it removes almost nothing.)
            if stereo_enabled {
                if bass_mono {
                    let mid = 0.5 * (l + r);
                    let side = cascade(&mut self.side_hp, 0.5 * (l - r)) * width;
                    l = mid + side;
                    r = mid - side;
                } else if (width - 1.0).abs() > 0.001 {
                    let mid = 0.5 * (l + r);
                    let side = 0.5 * (l - r) * width;
                    l = mid + side;
                    r = mid - side;
                }
            }

            // 4. Vinyl simulator: wow and flutter, the record's noise, the cartridge
            if vinyl_enabled {
                (l, r) = self.vinyl.process(l, r, &vinyl, smooth_k, vinyl_gate_k);
            }

            // 5. F38-BCSH bitcrusher: sample and hold at the RATE, then the bit depth
            if crush_enabled {
                let dry = [l, r];
                // high crush crushes only what is above the crossover (a one-pole split, which
                // sums back to the input exactly)
                let mut src = dry;
                if crush_mode == CrushMode::HighCrush {
                    for ch in 0..2 {
                        self.crush_low[ch] += crush_lp_k * (dry[ch] - self.crush_low[ch]);
                        src[ch] = dry[ch] - self.crush_low[ch];
                    }
                }
                self.crush_phase += crush_step;
                if self.crush_phase >= 1.0 {
                    self.crush_phase -= self.crush_phase.floor();
                    let sine = crush_mode == CrushMode::SineCrush;
                    for (hold, x) in self.crush_hold.iter_mut().zip(src) {
                        *hold = crush_sample(x, crush_levels, sine);
                    }
                }
                let mut wet = self.crush_hold;
                if crush_mode == CrushMode::HighCrush {
                    for (w, low) in wet.iter_mut().zip(self.crush_low) {
                        *w += low;
                    }
                }
                crush_pk = crush_pk.max(wet[0].abs().max(wet[1].abs()) as f32);
                l = (dry[0] + crush_mix * (wet[0] - dry[0])) * crush_level;
                r = (dry[1] + crush_mix * (wet[1] - dry[1])) * crush_level;
            }

            // 5b. ORB-Rotary: the rotary speaker cabinet
            if rotary_enabled {
                (l, r) = self.rotary.process(l, r, &rotary, smooth_k);
            }

            // 6. Tape / Transformer Saturation (anti-aliased, level compensated)
            if sat_enabled {
                let wet_l = self.dc_l.process(self.sat_l.process(l, &shaper));
                let wet_r = self.dc_r.process(self.sat_r.process(r, &shaper));
                l = (1.0 - sat_mix) * l + sat_mix * wet_l;
                r = (1.0 - sat_mix) * r + sat_mix * wet_r;
            }

            // 7. Master Bus Compressor
            if comp_enabled {
                let (sc_l, sc_r) = if comp_sc_hpf {
                    (
                        self.comp_sidechain_l.process(l),
                        self.comp_sidechain_r.process(r),
                    )
                } else {
                    (l, r)
                };
                let det = sc_l.abs().max(sc_r.abs());
                let det_db = 20.0 * (det + EPSILON).log10();
                let gr_target = gain_reduction_db(det_db, comp_thresh, comp_ratio, comp_knee);

                if gr_target > self.comp_gr {
                    self.comp_gr = comp_att * self.comp_gr + (1.0 - comp_att) * gr_target;
                } else {
                    let rel = if comp_auto {
                        let t = (self.comp_slow / 8.0).clamp(0.0, 1.0);
                        comp_rel_fast + (comp_rel_slow - comp_rel_fast) * t
                    } else {
                        comp_rel_fixed
                    };
                    self.comp_gr = rel * self.comp_gr + (1.0 - rel) * gr_target;
                }
                self.comp_slow += (self.comp_gr - self.comp_slow) * comp_slow_k;
                max_comp_gr = max_comp_gr.max(self.comp_gr as f32);

                let gain = 10.0f64.powf(-self.comp_gr / 20.0) * comp_makeup;
                l = (1.0 - comp_mix) * l + comp_mix * (l * gain);
                r = (1.0 - comp_mix) * r + comp_mix * (r * gain);
            }

            // 7b. ORB-ClassComp
            if cc_enabled {
                let gr;
                (l, r, gr) = self.classcomp.process(l, r, ext_key, &cc, cc_in, cc_out);
                max_cc_gr = max_cc_gr.max(gr as f32);
            }

            // 8. Lookahead Brickwall Limiter
            //
            // The audio is delayed by LOOKAHEAD_SAMPLES. Each sample gets the gain it needs
            // (ceiling / peak); the gain is the minimum over the lookahead window, released
            // slowly, then averaged over the window, so it ramps down over the lookahead and
            // reaches its full reduction exactly when the peak is at the output.
            // The delay line is fed even while the limiter is off, so that switching it on
            // does not replay stale audio.
            {
                let boost = if lim_enabled { lim_boost } else { 1.0 };
                let mut boosted_l = l * boost;
                let mut boosted_r = r * boost;
                if lim_enabled && let Some(amount) = lim_clip {
                    boosted_l = soft_clip(boosted_l, lim_ceiling, amount);
                    boosted_r = soft_clip(boosted_r, lim_ceiling, amount);
                }

                let pa = self.limiter_audio_pos;
                self.limiter_audio_l[pa] = boosted_l;
                self.limiter_audio_r[pa] = boosted_r;
                let next = (pa + 1) % (LOOKAHEAD_SAMPLES + 1);
                self.limiter_audio_pos = next;
                // the oldest entry: the sample from LOOKAHEAD_SAMPLES steps ago
                let delayed_l = self.limiter_audio_l[next];
                let delayed_r = self.limiter_audio_r[next];

                if lim_enabled {
                    self.limiter_hist_l.rotate_left(1);
                    self.limiter_hist_r.rotate_left(1);
                    self.limiter_hist_l[ISP_TAPS - 1] = boosted_l;
                    self.limiter_hist_r[ISP_TAPS - 1] = boosted_r;
                    // The peak of the sample ISP_DELAY samples back (and of the stretch of
                    // signal up to it): rated late because the interpolator needs what follows.
                    let rated = ISP_TAPS - 1 - ISP_DELAY;
                    let peak = if lim_true_peak {
                        self.isp
                            .peak(&self.limiter_hist_l)
                            .max(self.isp.peak(&self.limiter_hist_r))
                    } else {
                        self.limiter_hist_l[rated]
                            .abs()
                            .max(self.limiter_hist_r[rated].abs())
                    };
                    let target = if peak > lim_ceiling {
                        lim_ceiling / (peak + EPSILON)
                    } else {
                        1.0
                    };

                    let pt = self.limiter_pos;
                    self.limiter_target[pt] = target;
                    let min = self
                        .limiter_target
                        .iter()
                        .fold(1.0f64, |m, &t| if t < m { t } else { m });
                    // instant attack, exponential release
                    if min < self.limiter_env {
                        self.limiter_env = min;
                    } else {
                        self.limiter_env = lim_rel * self.limiter_env + (1.0 - lim_rel) * min;
                    }
                    self.limiter_smooth[pt] = self.limiter_env;
                    self.limiter_pos = (pt + 1) % LIMITER_WINDOW;
                    let gain = self.limiter_smooth.iter().sum::<f64>() / LIMITER_WINDOW as f64;

                    let gr_db = -20.0 * (gain + EPSILON).log10();
                    max_lim_gr = max_lim_gr.max(gr_db as f32);

                    // Absolute safety ceiling clamp
                    l = (delayed_l * gain).clamp(-lim_ceiling, lim_ceiling);
                    r = (delayed_r * gain).clamp(-lim_ceiling, lim_ceiling);
                } else if lim_path {
                    // off by a cable: the same delay, so the timeline does not move
                    l = delayed_l;
                    r = delayed_r;
                }
            }

            out_pk_l = out_pk_l.max(l.abs() as f32);
            out_pk_r = out_pk_r.max(r.abs() as f32);

            // Loudness (K-weighted) and correlation of what leaves the rack
            let kl = self.k_high_l.process(self.k_shelf_l.process(l));
            let kr = self.k_high_r.process(self.k_shelf_r.process(r));
            self.lufs_part_sum += kl * kl + kr * kr;
            self.lufs_part_n += 1;
            if self.lufs_part_n >= LUFS_SUB_BLOCK {
                self.lufs_ring[self.lufs_head] = self.lufs_part_sum;
                self.lufs_head = (self.lufs_head + 1) % LUFS_RING;
                self.lufs_filled = (self.lufs_filled + 1).min(LUFS_RING);
                self.lufs_part_sum = 0.0;
                self.lufs_part_n = 0;
            }
            sum_ll += l * l;
            sum_rr += r * r;
            sum_lr += l * r;

            *l_sample = l as f32;
            *r_sample = r as f32;
        }

        *acc = Acc {
            in_pk_l,
            in_pk_r,
            out_pk_l,
            out_pk_r,
            max_comp_gr,
            max_lim_gr,
            crush_pk,
            max_cc_gr,
            sum_ll,
            sum_rr,
            sum_lr,
        };
    }

    /// The meters of a call of `n` frames, from its accumulators.
    fn finish_meters(&mut self, acc: &Acc, n: usize) {
        let Acc {
            in_pk_l,
            in_pk_r,
            out_pk_l,
            out_pk_r,
            max_comp_gr,
            max_lim_gr,
            crush_pk,
            max_cc_gr,
            sum_ll,
            sum_rr,
            sum_lr,
        } = *acc;
        let denom = (sum_ll * sum_rr).sqrt();
        if denom > 1e-12 {
            self.correlation += 0.3 * (sum_lr / denom - self.correlation);
        } else {
            self.correlation *= 0.9;
        }

        self.meters.input_peak_l = in_pk_l;
        self.meters.input_peak_r = in_pk_r;
        self.meters.output_peak_l = out_pk_l;
        self.meters.output_peak_r = out_pk_r;
        let n = n.max(1) as f64;
        self.meters.output_rms_l = (sum_ll / n).sqrt() as f32;
        self.meters.output_rms_r = (sum_rr / n).sqrt() as f32;
        self.meters.compressor_gr_db = max_comp_gr;
        self.meters.limiter_gr_db = max_lim_gr;
        self.meters.lufs_momentary = self.loudness(4) as f32;
        self.meters.lufs_short = self.loudness(LUFS_RING) as f32;
        self.meters.correlation = self.correlation.clamp(-1.0, 1.0) as f32;
        self.meters.vinyl_turn = (self.vinyl.wow_phase / (2.0 * PI)) as f32;
        self.meters.crush_peak = crush_pk;
        self.meters.classcomp_gr_db = max_cc_gr;
        self.meters.rotary_horn = (self.rotary.horn_phase / (2.0 * PI)) as f32;
        self.meters.rotary_drum = (self.rotary.drum_phase / (2.0 * PI)) as f32;
        self.meters.rotary_fast = self.rotary.fast;
    }
}

/// Runs rendered audio through a rack, the way the audio callback would: `samples` is interleaved
/// 16-bit stereo (what `orb render` and the export produce) and the result has the same length.
///
/// With `settings.active` false the samples come back untouched. The limiter's delay is
/// compensated: the first [`LOOKAHEAD_SAMPLES`] output frames are dropped and the tail is
/// flushed with silence, so the audio stays in time with the original and nothing is cut.
pub fn process_interleaved_i16(settings: &MasterRackSettings, samples: &[i16]) -> Vec<i16> {
    process_interleaved_i16_keyed(settings, samples, &[], SongTransport::default())
}

/// [`process_interleaved_i16`] with the sidechain key: per frame, the TR-808's and the TR-909's
/// channel bus (`export_keyed`). A key shorter than the audio is silence past its end.
/// `transport` is the song's tempo and start position, for a synced LFO.
pub fn process_interleaved_i16_keyed(
    settings: &MasterRackSettings,
    samples: &[i16],
    keys: &[[f32; 2]],
    transport: SongTransport,
) -> Vec<i16> {
    if !settings.active {
        return samples.to_vec();
    }
    let mut out: Vec<i16> = process_interleaved_f32_keyed(settings, samples, keys, transport)
        .into_iter()
        .map(|v| (v * 32768.0).round().clamp(-32768.0, 32767.0) as i16)
        .collect();
    // an odd trailing sample (not a frame) is kept as it was
    out.extend_from_slice(&samples[samples.len() / 2 * 2..]);
    out
}

/// [`process_interleaved_i16`] without the rounding to 16 bits: the rack's output as interleaved
/// stereo floats (full scale 1.0) of the same number of frames, for a 24-bit export. An odd
/// trailing sample is dropped. With `settings.active` false the samples are only converted.
pub fn process_interleaved_f32(settings: &MasterRackSettings, samples: &[i16]) -> Vec<f32> {
    process_interleaved_f32_keyed(settings, samples, &[], SongTransport::default())
}

/// [`process_interleaved_f32`] with the sidechain key and the transport of
/// [`process_interleaved_i16_keyed`].
pub fn process_interleaved_f32_keyed(
    settings: &MasterRackSettings,
    samples: &[i16],
    keys: &[[f32; 2]],
    transport: SongTransport,
) -> Vec<f32> {
    let frames = samples.len() / 2;
    if !settings.active {
        return samples[..frames * 2]
            .iter()
            .map(|&v| v as f32 / 32768.0)
            .collect();
    }
    let mut rack = MasterRack::new();
    rack.settings = *settings;
    rack.recalculate_filters();
    let delay = rack.latency_samples();
    let mut left = Vec::with_capacity(frames + delay);
    let mut right = Vec::with_capacity(frames + delay);
    for [l, r] in samples.as_chunks::<2>().0 {
        left.push(*l as f32 / 32768.0);
        right.push(*r as f32 / 32768.0);
    }
    left.resize(frames + delay, 0.0);
    right.resize(frames + delay, 0.0);
    let mut k808: Vec<f32> = keys.iter().map(|k| k[0]).collect();
    let mut k909: Vec<f32> = keys.iter().map(|k| k[1]).collect();
    k808.resize(frames + delay, 0.0);
    k909.resize(frames + delay, 0.0);
    let chunks = left
        .chunks_mut(4096)
        .zip(right.chunks_mut(4096))
        .zip(k808.chunks(4096).zip(k909.chunks(4096)));
    // the song position of each chunk's first frame: the sequencer moves `tempo * TEMPO_STEP`
    // ticks per 64-frame block
    let per_frame = transport.tempo as f64 * crate::seq::TEMPO_STEP / 64.0;
    rack.song_tempo = transport.tempo;
    for (c, ((l, r), (a, b))) in chunks.enumerate() {
        rack.song_ticks = transport.start_ticks + (c * 4096) as f64 * per_frame;
        rack.process_stereo_keyed(l, r, Some([a, b]));
    }
    let mut out = Vec::with_capacity(frames * 2);
    for i in delay..frames + delay {
        out.push(left[i]);
        out.push(right[i]);
    }
    out
}
