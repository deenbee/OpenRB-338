//! The Master Rack DSP processor for OpenRB-F38.
//!
//! Provides optional post-master processing, in this signal order:
//! - Input trim
//! - Sub-clean infrasonic high-pass filter (24 dB/oct, 20-40 Hz)
//! - 6-band parametric mastering EQ (low shelf, four bells with Q, high shelf; each band works on
//!   the stereo signal, the mid or the side), low and high cut filters (12/24 dB/oct), output gain
//! - Stereo management (bass mono maker with a 24 dB/oct crossover + stereo width 0..200%)
//! - Tape / transformer saturation (first-order antiderivative anti-aliased, level compensated)
//! - Master bus compressor (VCA style: log-domain detector, soft knee, program-dependent auto
//!   release, adjustable sidechain high-pass, parallel mix)
//! - Lookahead brickwall limiter and maximizer (smoothed gain, true-peak estimate)
//! - Metering: peak, gain reduction, momentary and short-term loudness (LUFS), phase correlation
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
//! With the limiter enabled the output is delayed by [`LOOKAHEAD_SAMPLES`] samples (see
//! [`MasterRack::latency_samples`]); every other stage is zero-latency.

use std::f64::consts::{LN_2, PI};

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
}

impl Default for LimiterSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            boost_db: 0.0,
            ceiling_db: -0.1,
            release_ms: 50.0,
            true_peak: true,
        }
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
    pub saturation: SaturationSettings,
    pub compressor: BusCompressorSettings,
    pub limiter: LimiterSettings,
}

impl Default for MasterRackSettings {
    fn default() -> Self {
        Self {
            active: false, // MUST BE FALSE BY DEFAULT FOR ALL RBS FILES
            input_trim_db: 0.0,
            sub_clean: SubCleanSettings::default(),
            eq: MasterEqSettings::default(),
            stereo: StereoSettings::default(),
            saturation: SaturationSettings::default(),
            compressor: BusCompressorSettings::default(),
            limiter: LimiterSettings::default(),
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
}

impl Default for MasterRackMeters {
    fn default() -> Self {
        Self {
            input_peak_l: 0.0,
            input_peak_r: 0.0,
            output_peak_l: 0.0,
            output_peak_r: 0.0,
            compressor_gr_db: 0.0,
            limiter_gr_db: 0.0,
            lufs_momentary: LUFS_FLOOR as f32,
            lufs_short: LUFS_FLOOR as f32,
            correlation: 0.0,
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

/// The stateful Master Rack processor.
#[derive(Debug, Clone)]
pub struct MasterRack {
    pub settings: MasterRackSettings,
    pub meters: MasterRackMeters,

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

    /// The delay the rack adds to the audio, in samples: the limiter's lookahead while the rack
    /// is active and the limiter is on, otherwise zero.
    pub fn latency_samples(&self) -> usize {
        if self.settings.active && self.settings.limiter.enabled {
            LOOKAHEAD_SAMPLES
        } else {
            0
        }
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
        self.sat_l = Adaa::default();
        self.sat_r = Adaa::default();
        self.dc_l = DcBlock::default();
        self.dc_r = DcBlock::default();
        self.comp_gr = 0.0;
        self.comp_slow = 0.0;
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
    }

    /// Recompute all filter coefficients from current settings.
    pub fn recalculate_filters(&mut self) {
        let sub_fc = self.settings.sub_clean.cutoff_hz as f64;
        for b in self
            .sub_clean_l
            .iter_mut()
            .chain(self.sub_clean_r.iter_mut())
        {
            b.set_highpass(sub_fc);
        }

        let eq = self.settings.eq;
        for ch in 0..2 {
            set_cut(&mut self.eq_low_cut[ch], &eq.low_cut, true);
            set_cut(&mut self.eq_high_cut[ch], &eq.high_cut, false);
        }
        for (i, (pair, band)) in self.eq_bands.iter_mut().zip(&eq.bands).enumerate() {
            let f = band_filter(i, band);
            for b in pair {
                // keep the state, take the new coefficients
                (b.b0, b.b1, b.b2, b.a1, b.a2) = (f.b0, f.b1, f.b2, f.a1, f.a2);
            }
        }

        let cross_fc = self.settings.stereo.bass_mono_freq as f64;
        for b in &mut self.side_hp {
            b.set_highpass(cross_fc);
        }

        let sc_fc = (self.settings.compressor.sidechain_hz as f64).clamp(20.0, 300.0);
        self.comp_sidechain_l.set_highpass(sc_fc);
        self.comp_sidechain_r.set_highpass(sc_fc);

        self.k_shelf_l.set_k_shelf();
        self.k_shelf_r.set_k_shelf();
        self.k_high_l.set_k_highpass();
        self.k_high_r.set_k_highpass();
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
        assert_eq!(left.len(), right.len());
        if !self.settings.active {
            return;
        }
        let s = self.settings;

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

        let lim_enabled = s.limiter.enabled;
        let lim_true_peak = s.limiter.true_peak;
        let lim_boost_t = 10.0f64.powf(s.limiter.boost_db as f64 / 20.0);
        let lim_ceiling = 10.0f64.powf(s.limiter.ceiling_db as f64 / 20.0);
        let lim_rel = (-1.0 / ((s.limiter.release_ms as f64).max(5.0) * 0.001 * SAMPLE_RATE)).exp();

        if !self.primed {
            self.sm_trim.cur = trim_t;
            self.sm_width.cur = width_t;
            self.sm_sat_mix.cur = sat_mix_t;
            self.sm_comp_makeup.cur = comp_makeup_t;
            self.sm_comp_mix.cur = comp_mix_t;
            self.sm_boost.cur = lim_boost_t;
            self.sm_eq_out.cur = eq_out_t;
            self.primed = true;
        }
        if !sat_enabled {
            self.sat_l.primed = false;
            self.sat_r.primed = false;
        }

        let mut in_pk_l = 0.0f32;
        let mut in_pk_r = 0.0f32;
        let mut out_pk_l = 0.0f32;
        let mut out_pk_r = 0.0f32;
        let mut max_comp_gr = 0.0f32;
        let mut max_lim_gr = 0.0f32;
        let (mut sum_ll, mut sum_rr, mut sum_lr) = (0.0f64, 0.0f64, 0.0f64);

        for (l_sample, r_sample) in left.iter_mut().zip(right.iter_mut()) {
            let trim = self.sm_trim.step(trim_t, smooth_k);
            let width = self.sm_width.step(width_t, smooth_k);
            let sat_mix = self.sm_sat_mix.step(sat_mix_t, smooth_k);
            let comp_makeup = self.sm_comp_makeup.step(comp_makeup_t, smooth_k);
            let comp_mix = self.sm_comp_mix.step(comp_mix_t, smooth_k);
            let lim_boost = self.sm_boost.step(lim_boost_t, smooth_k);
            let eq_out = self.sm_eq_out.step(eq_out_t, smooth_k);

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

            // 4. Tape / Transformer Saturation (anti-aliased, level compensated)
            if sat_enabled {
                let wet_l = self.dc_l.process(self.sat_l.process(l, &shaper));
                let wet_r = self.dc_r.process(self.sat_r.process(r, &shaper));
                l = (1.0 - sat_mix) * l + sat_mix * wet_l;
                r = (1.0 - sat_mix) * r + sat_mix * wet_r;
            }

            // 5. Master Bus Compressor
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

            // 6. Lookahead Brickwall Limiter
            //
            // The audio is delayed by LOOKAHEAD_SAMPLES. Each sample gets the gain it needs
            // (ceiling / peak); the gain is the minimum over the lookahead window, released
            // slowly, then averaged over the window, so it ramps down over the lookahead and
            // reaches its full reduction exactly when the peak is at the output.
            // The delay line is fed even while the limiter is off, so that switching it on
            // does not replay stale audio.
            {
                let boost = if lim_enabled { lim_boost } else { 1.0 };
                let boosted_l = l * boost;
                let boosted_r = r * boost;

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
        self.meters.compressor_gr_db = max_comp_gr;
        self.meters.limiter_gr_db = max_lim_gr;
        self.meters.lufs_momentary = self.loudness(4) as f32;
        self.meters.lufs_short = self.loudness(LUFS_RING) as f32;
        self.meters.correlation = self.correlation.clamp(-1.0, 1.0) as f32;
    }
}

/// Runs rendered audio through a rack, the way the audio callback would: `samples` is interleaved
/// 16-bit stereo (what `orb render` and the export produce) and the result has the same length.
///
/// With `settings.active` false the samples come back untouched. The limiter's delay is
/// compensated: the first [`LOOKAHEAD_SAMPLES`] output frames are dropped and the tail is
/// flushed with silence, so the audio stays in time with the original and nothing is cut.
pub fn process_interleaved_i16(settings: &MasterRackSettings, samples: &[i16]) -> Vec<i16> {
    if !settings.active {
        return samples.to_vec();
    }
    let mut rack = MasterRack::new();
    rack.settings = *settings;
    rack.recalculate_filters();
    let delay = rack.latency_samples();
    let frames = samples.len() / 2;
    let mut left = Vec::with_capacity(frames + delay);
    let mut right = Vec::with_capacity(frames + delay);
    for [l, r] in samples.as_chunks::<2>().0 {
        left.push(*l as f32 / 32768.0);
        right.push(*r as f32 / 32768.0);
    }
    left.resize(frames + delay, 0.0);
    right.resize(frames + delay, 0.0);
    for (l, r) in left.chunks_mut(4096).zip(right.chunks_mut(4096)) {
        rack.process_stereo(l, r);
    }
    let mut out = Vec::with_capacity(samples.len());
    for i in delay..frames + delay {
        for v in [left[i], right[i]] {
            out.push((v * 32768.0).round().clamp(-32768.0, 32767.0) as i16);
        }
    }
    // an odd trailing sample (not a frame) is kept as it was
    out.extend_from_slice(&samples[frames * 2..]);
    out
}

#[cfg(test)]
mod tests;
