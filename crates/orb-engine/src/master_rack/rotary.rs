//! ORB-Rotary: a rotary speaker cabinet. A tube preamp (DRIVE, CRUNCH or SMOOTH) feeds a
//! crossover (X-OVER FREQ, 24 dB/oct Linkwitz-Riley) that splits the sound between a spinning
//! horn (the highs) and a spinning drum (the lows). Each rotor speeds up and slows down with
//! its own inertia (the horn is light, the drum heavy; ACCELERATE TRIM scales both) between
//! SLOW and FAST, each speed trimmed (-90 % to +41 %); AUTO switches between them by itself
//! every 5 to 30 s, a random second early or late each time; STOP lets them coast to a halt.
//! Two virtual microphones
//! pick up the rotors: the Doppler shift of the moving source (DOPPLER), its loudness swing as
//! it faces each mic, and a stereo spread that narrows as the mics move away (MIC DISTANCE).
//! BLEND sets drum against horn, DRY / WET and VOLUME the output.
//!
//! The rotors' Doppler delay lines delay the wet signal by [`ROTARY_DELAY`] samples on
//! average; the dry signal is delayed as much, so DRY / WET never combs.

use std::f64::consts::PI;

use super::{
    DcBlock, Filter, Glide, OnFade, SAMPLE_RATE, SILENCE, SLICE, Shape, Smooth, StereoBuf, Tone,
    fade_to, glide_k, hermite,
};

/// The average delay of the unit, in samples (the middle of the rotors' Doppler swing).
pub const ROTARY_DELAY: usize = 40;
/// The length of the delay lines (a power of two above the deepest swing).
const BUF: usize = 128;
const MASK: usize = BUF - 1;
/// The deepest Doppler swing of the horn and of the drum, in samples each way (the horn's
/// mouth turns on a radius of about 15 cm: ±0.44 ms).
const HORN_SWING: f64 = 20.0;
const DRUM_SWING: f64 = 6.0;

/// The rotors' speeds in turns a second: horn slow, horn fast, drum slow, drum fast.
pub const HORN_SLOW_HZ: f64 = 0.8;
pub const HORN_FAST_HZ: f64 = 6.8;
pub const DRUM_SLOW_HZ: f64 = 0.7;
pub const DRUM_FAST_HZ: f64 = 5.9;
/// How long the horn and the drum take to change speed (time constants, seconds) with the
/// ACCELERATE TRIM in the middle.
const HORN_TAU: f64 = 0.7;
const DRUM_TAU: f64 = 3.5;

/// The rotors' speed switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RotorSpeed {
    /// The slow "chorale".
    #[default]
    Slow,
    /// The fast "tremolo".
    Fast,
}

/// Settings of ORB-Rotary.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RotarySettings {
    /// Off by default.
    pub enabled: bool,
    /// The preamp's drive, 0.0 (clean) to 1.0.
    pub drive: f32,
    /// The preamp's character: CRUNCH (asymmetric, more gain) or SMOOTH.
    pub crunch: bool,
    /// The crossover between drum and horn, in Hz (200.0 to 2000.0).
    pub xover_hz: f32,
    /// How quickly the rotors change speed, 0.0 (slow, heavy) to 1.0 (quick).
    pub accel: f32,
    /// The speed switch.
    pub speed: RotorSpeed,
    /// The rotors coast to a halt.
    pub stop: bool,
    /// The trims of the slow and the fast speed, -1.0 to 1.0: down to a tenth of the speed
    /// (-90 %), up half an octave (+41 %); see [`trim_factor`].
    pub slow_trim: f32,
    pub fast_trim: f32,
    /// The automatic SLOW / FAST switch: the rotors change speed by themselves every this
    /// many seconds ([`AUTO_MIN_S`] to [`AUTO_MAX_S`]), each time a random second earlier or
    /// later ([`AUTO_JITTER_S`]). 0.0 is off (the lever alone sets the speed).
    pub auto_s: f32,
    /// The Doppler depth, 0.0 to 1.0.
    pub doppler: f32,
    /// Drum (0.0) against horn (1.0); 0.5 is both at full level.
    pub blend: f32,
    /// The microphones' distance, 0.0 (close: deep swing, wide) to 1.0 (far: gentle, narrow).
    pub mic_distance: f32,
    /// Dry (0.0) to wet (1.0).
    pub mix: f32,
    /// Output level in dB (-24.0 to +12.0).
    pub volume_db: f32,
}

impl Default for RotarySettings {
    fn default() -> Self {
        Self {
            enabled: false,
            drive: 0.2,
            crunch: false,
            xover_hz: 800.0,
            accel: 0.5,
            speed: RotorSpeed::Slow,
            stop: false,
            slow_trim: 0.0,
            fast_trim: 0.0,
            auto_s: 0.0,
            doppler: 0.5,
            blend: 0.5,
            mic_distance: 0.4,
            mix: 1.0,
            volume_db: 0.0,
        }
    }
}

/// The shortest and the longest time of the automatic switch, in seconds.
pub const AUTO_MIN_S: f32 = 5.0;
pub const AUTO_MAX_S: f32 = 30.0;
/// How much earlier or later than its time the automatic switch moves, at most (seconds): a
/// different random amount each time, so it does not tick like a clock.
pub const AUTO_JITTER_S: f64 = 1.0;

/// What a speed trim (-1.0 to 1.0) multiplies the speed by: 0.1 (-90 %) to 1.0 in decades
/// below the middle (the knob's fine end is at the slow end), 1.0 to √2 (+41 %) above it.
pub fn trim_factor(trim: f32) -> f64 {
    let t = (trim as f64).clamp(-1.0, 1.0);
    if t < 0.0 {
        10.0f64.powf(t)
    } else {
        2.0f64.powf(t * 0.5)
    }
}

impl RotarySettings {
    /// The speeds the horn and the drum head for at `speed`, in turns a second.
    pub fn target_hz_at(&self, speed: RotorSpeed) -> (f64, f64) {
        if self.stop {
            return (0.0, 0.0);
        }
        match speed {
            RotorSpeed::Slow => {
                let k = trim_factor(self.slow_trim);
                (HORN_SLOW_HZ * k, DRUM_SLOW_HZ * k)
            }
            RotorSpeed::Fast => {
                let k = trim_factor(self.fast_trim);
                (HORN_FAST_HZ * k, DRUM_FAST_HZ * k)
            }
        }
    }

    /// The speeds the horn and the drum head for at the lever's speed, in turns a second.
    pub fn target_hz(&self) -> (f64, f64) {
        self.target_hz_at(self.speed)
    }

    /// The automatic switch's time in seconds, `None` when it is off.
    pub fn auto_time(&self) -> Option<f64> {
        (self.auto_s > 0.0).then(|| self.auto_s.clamp(AUTO_MIN_S, AUTO_MAX_S) as f64)
    }
}

/// The preamp's transfer curve: a tanh, biased for CRUNCH, scaled so that a quiet signal keeps
/// about its level.
#[inline]
fn preamp(x: f64, g: f64, crunch: bool, norm: f64) -> f64 {
    if crunch {
        ((g * x + 0.25).tanh() - 0.25f64.tanh()) * norm
    } else {
        (g * x).tanh() * norm
    }
}

/// The preamp's gain and normalization for a DRIVE.
fn preamp_gain(drive: f64, crunch: bool) -> (f64, f64) {
    let range = if crunch { 40.0 } else { 30.0 };
    let g = 10.0f64.powf(drive * range / 20.0);
    let norm = if crunch {
        0.3 / ((g * 0.3 + 0.25).tanh() - 0.25f64.tanh())
    } else {
        0.3 / (g * 0.3).tanh()
    };
    (g, norm)
}

/// A fractional read `d` samples behind `pos` (4-point Hermite).
#[inline]
fn read(buf: &[f64; BUF], pos: usize, d: f64) -> f64 {
    let p = pos as f64 - d;
    let i = p.floor();
    let t = p - i;
    let i = i as i64;
    let at = |k: i64| buf[(i + k).rem_euclid(BUF as i64) as usize & MASK];
    hermite(at(-1), at(0), at(1), at(2), t)
}

/// The state of ORB-Rotary.
#[derive(Debug, Clone, Copy)]
pub(super) struct Rotary {
    // the crossover's two sections each, which glide with X-OVER FREQ
    lp: [Filter; 2],
    hp: [Filter; 2],
    /// The preamp: its DRIVE, its share (it is out at DRIVE 0) and CRUNCH's share in it.
    drive: Glide,
    preamp: OnFade,
    crunch: OnFade,
    dc: DcBlock,
    horn_buf: [f64; BUF],
    drum_buf: [f64; BUF],
    dry_buf: [[f64; BUF]; 2],
    pos: usize,
    /// The rotors' angles (radians) and speeds (turns a second).
    pub(super) horn_phase: f64,
    pub(super) drum_phase: f64,
    horn_hz: f64,
    drum_hz: f64,
    sm_mix: Smooth,
    sm_vol: Smooth,
    sm_doppler: Smooth,
    /// The microphones and the balance ([`RotaryParams::mics`]).
    sm_mics: [Smooth; 6],
    primed: bool,
    /// The automatic switch: whether it runs, the speed it has picked, the samples left to
    /// its next move, the lever's position it last saw (moving the lever restarts it from
    /// there), and its random generator (a fixed seed: a render is the same every time).
    auto_on: bool,
    auto_fast: bool,
    auto_left: f64,
    auto_seen: RotorSpeed,
    rng: u64,
    /// Whether the rotors are heading for the fast speed (the lever or the automatic switch).
    pub(super) fast: bool,
}

impl Default for Rotary {
    fn default() -> Self {
        Self {
            lp: [Filter::new(Shape::LowPass); 2],
            hp: [Filter::new(Shape::HighPass); 2],
            drive: Glide::default(),
            preamp: OnFade::default(),
            crunch: OnFade::default(),
            dc: DcBlock::default(),
            horn_buf: [0.0; BUF],
            drum_buf: [0.0; BUF],
            dry_buf: [[0.0; BUF]; 2],
            pos: 0,
            // the horn starts facing the left mic, the drum a quarter turn on
            horn_phase: 0.0,
            drum_phase: PI / 2.0,
            horn_hz: HORN_SLOW_HZ,
            drum_hz: DRUM_SLOW_HZ,
            sm_mix: Smooth::default(),
            sm_vol: Smooth::default(),
            sm_doppler: Smooth::default(),
            sm_mics: [Smooth::default(); 6],
            primed: false,
            auto_on: false,
            auto_fast: false,
            auto_left: 0.0,
            auto_seen: RotorSpeed::Slow,
            rng: 0x9e37_79b9_7f4a_7c15,
            fast: false,
        }
    }
}

/// What ORB-Rotary does in one block, from its settings.
#[derive(Debug, Clone, Copy)]
pub(super) struct RotaryParams {
    xover: Tone,
    crunch: bool,
    use_preamp: bool,
    drive: f64,
    /// [`preamp_gain`] at `drive`, of SMOOTH and of CRUNCH.
    gains: [(f64, f64); 2],
    /// The speeds the rotors head for, slow and fast (both 0 with STOP).
    slow_target: (f64, f64),
    fast_target: (f64, f64),
    speed: RotorSpeed,
    /// The automatic switch's time in samples, 0 when it is off.
    auto_period: f64,
    horn_k: f64,
    drum_k: f64,
    /// What MIC DISTANCE and BLEND set, smoothed per sample: the left and the right mic's
    /// angle, the swing of the horn's and of the drum's level, the horn's and the drum's gain.
    mics: [f64; 6],
    mix_t: f64,
    vol_t: f64,
    doppler_t: f64,
}

impl RotaryParams {
    pub(super) fn new(s: &RotarySettings) -> Self {
        let drive = (s.drive as f64).clamp(0.0, 1.0);
        let accel = 2.0f64.powf((0.5 - (s.accel as f64).clamp(0.0, 1.0)) * 2.0);
        let dist = (s.mic_distance as f64).clamp(0.0, 1.0);
        // the mics' angles from the cabinet's front: wide when close, narrower when far
        let spread = PI * (1.0 - 0.5 * dist);
        let blend = (s.blend as f64).clamp(0.0, 1.0);
        Self {
            xover: Tone::cut((s.xover_hz as f64).clamp(200.0, 2_000.0)),
            crunch: s.crunch,
            use_preamp: drive > 0.001,
            drive,
            gains: [false, true].map(|crunch| preamp_gain(drive, crunch)),
            slow_target: s.target_hz_at(RotorSpeed::Slow),
            fast_target: s.target_hz_at(RotorSpeed::Fast),
            speed: s.speed,
            auto_period: s.auto_time().map_or(0.0, |t| t * SAMPLE_RATE),
            horn_k: 1.0 - (-1.0 / (HORN_TAU * accel * SAMPLE_RATE)).exp(),
            drum_k: 1.0 - (-1.0 / (DRUM_TAU * accel * SAMPLE_RATE)).exp(),
            mics: [
                -spread / 2.0,
                spread / 2.0,
                0.75 - 0.45 * dist,
                0.35 - 0.2 * dist,
                (2.0 * blend).min(1.0),
                (2.0 * (1.0 - blend)).min(1.0),
            ],
            mix_t: (s.mix as f64).clamp(0.0, 1.0),
            vol_t: 10.0f64.powf((s.volume_db as f64).clamp(-24.0, 12.0) / 20.0),
            doppler_t: (s.doppler as f64).clamp(0.0, 1.0),
        }
    }
}

impl Rotary {
    /// Takes the first `n` samples of `inp` into the dry line, while the unit is off
    /// ([`Rotary::start_warm`]).
    pub(super) fn feed(&mut self, inp: &StereoBuf, n: usize) {
        for (&l, &r) in inp[0][..n].iter().zip(&inp[1][..n]) {
            self.dry_buf[0][self.pos] = l;
            self.dry_buf[1][self.pos] = r;
            self.pos = (self.pos + 1) & MASK;
        }
    }

    /// A unit switched on in the middle of a signal: as new, then through what the dry line
    /// has of it, so that the rotors' lines and the crossover are full when it is first heard.
    pub(super) fn start_warm(&mut self, p: &RotaryParams, smooth_k: f64) {
        let Self { dry_buf, pos, .. } = *self;
        *self = Self::default();
        let mut inp = SILENCE;
        let mut out = SILENCE;
        for block in 0..BUF / SLICE {
            for (inp, line) in inp.iter_mut().zip(&dry_buf) {
                for (i, x) in inp.iter_mut().enumerate() {
                    *x = line[(pos + block * SLICE + i) & MASK];
                }
            }
            self.process(&inp, &mut out, SLICE, p, smooth_k);
        }
    }

    /// Takes a block's parameters: the smoothers' and the switches' start.
    fn prepare(&mut self, p: &RotaryParams) {
        if self.preamp.begin(p.use_preamp) {
            self.drive = Glide::at(p.drive);
        }
        if self.crunch.begin(p.crunch) {
            self.dc = DcBlock::default();
        }
        if !self.primed {
            for f in self.lp.iter_mut().chain(&mut self.hp) {
                f.start(p.xover, None);
            }
            self.sm_mix.cur = p.mix_t;
            self.sm_vol.cur = p.vol_t;
            self.sm_doppler.cur = p.doppler_t;
            self.sm_mics = p.mics.map(|cur| Smooth { cur });
            self.primed = true;
        }
    }

    /// The automatic switch's next wait, in samples: its time a random amount (up to
    /// [`AUTO_JITTER_S`]) earlier or later (an xorshift generator).
    fn auto_wait(&mut self, period: f64) -> f64 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        // -1.0 to 1.0
        let u = (x >> 11) as f64 / (1u64 << 52) as f64 - 1.0;
        period + u * AUTO_JITTER_S * SAMPLE_RATE
    }

    /// Whether the rotors head for the fast speed in this sample: the lever's position, or
    /// with the automatic switch on, the speed it picks (starting from the lever's position
    /// and from there again whenever the lever moves).
    #[inline]
    fn next_speed(&mut self, p: &RotaryParams) -> bool {
        if p.auto_period <= 0.0 {
            self.auto_on = false;
            return p.speed == RotorSpeed::Fast;
        }
        if !self.auto_on || p.speed != self.auto_seen {
            self.auto_on = true;
            self.auto_seen = p.speed;
            self.auto_fast = p.speed == RotorSpeed::Fast;
            self.auto_left = self.auto_wait(p.auto_period);
        }
        self.auto_left -= 1.0;
        if self.auto_left <= 0.0 {
            self.auto_fast = !self.auto_fast;
            self.auto_left += self.auto_wait(p.auto_period);
        }
        self.auto_fast
    }

    /// One sample through the preamp. While DRIVE glides its gains are computed per sample
    /// (`k` is [`glide_k`]); CRUNCH and SMOOTH cross, each at its own gain.
    #[inline]
    fn preamp(&mut self, x: f64, p: &RotaryParams, k: f64) -> f64 {
        let on = self.preamp.step(p.use_preamp);
        let crunch = self.crunch.step(p.crunch);
        let drive = self.drive.step(p.drive, k);
        if on <= 0.0 {
            return x;
        }
        let gain = |crunch: bool| {
            if drive == p.drive {
                p.gains[usize::from(crunch)]
            } else {
                preamp_gain(drive, crunch)
            }
        };
        let mut y = 0.0;
        if crunch < 1.0 {
            let (g, norm) = gain(false);
            y = preamp(x, g, false, norm);
        }
        if crunch > 0.0 {
            let (g, norm) = gain(true);
            y = fade_to(y, self.dc.process(preamp(x, g, true, norm)), crunch);
        }
        fade_to(x, y, on)
    }

    /// The first `n` samples of `inp` into `out`.
    pub(super) fn process(
        &mut self,
        inp: &StereoBuf,
        out: &mut StereoBuf,
        n: usize,
        p: &RotaryParams,
        smooth_k: f64,
    ) {
        self.prepare(p);
        // the cabinet has one input: the preamp gets the mono sum
        let k = glide_k();
        let mut low = [0.0; SLICE];
        for i in 0..n {
            low[i] = self.preamp(0.5 * (inp[0][i] + inp[1][i]), p, k);
        }
        let mut high = low;
        for (band, pair) in [(&mut low, &mut self.lp), (&mut high, &mut self.hp)] {
            for f in pair {
                f.run(p.xover, [&mut band[..n]]);
            }
        }
        for i in 0..n {
            let (l, r) = (inp[0][i], inp[1][i]);
            (out[0][i], out[1][i]) = self.cabinet(l, r, low[i], high[i], p, smooth_k);
        }
    }

    /// One stereo sample: the dry `l` and `r`, and the drum's and the horn's band.
    #[inline]
    fn cabinet(
        &mut self,
        l: f64,
        r: f64,
        low: f64,
        high: f64,
        p: &RotaryParams,
        smooth_k: f64,
    ) -> (f64, f64) {
        let mix = self.sm_mix.step(p.mix_t, smooth_k);
        let vol = self.sm_vol.step(p.vol_t, smooth_k);
        let doppler = self.sm_doppler.step(p.doppler_t, smooth_k);
        let pos = self.pos;
        self.horn_buf[pos] = high;
        self.drum_buf[pos] = low;
        self.dry_buf[0][pos] = l;
        self.dry_buf[1][pos] = r;

        self.fast = self.next_speed(p);
        let (horn_target, drum_target) = if self.fast {
            p.fast_target
        } else {
            p.slow_target
        };
        self.horn_hz += (horn_target - self.horn_hz) * p.horn_k;
        self.drum_hz += (drum_target - self.drum_hz) * p.drum_k;
        let step = 2.0 * PI / SAMPLE_RATE;
        self.horn_phase = (self.horn_phase + step * self.horn_hz).rem_euclid(2.0 * PI);
        // the drum turns the other way
        self.drum_phase = (self.drum_phase - step * self.drum_hz).rem_euclid(2.0 * PI);

        let base = ROTARY_DELAY as f64;
        let mut wet = [0.0; 2];
        let mut m = p.mics;
        for (sm, m) in self.sm_mics.iter_mut().zip(&mut m) {
            *m = sm.step(*m, smooth_k);
        }
        let [mic_l, mic_r, horn_am, drum_am, horn_g, drum_g] = m;
        for (w, mic) in wet.iter_mut().zip([mic_l, mic_r]) {
            // facing the mic (angle 0): nearest, loudest, the delay shortest
            let (hc, dc) = ((self.horn_phase - mic).cos(), (self.drum_phase - mic).cos());
            let hd = base - HORN_SWING * doppler * hc;
            let dd = base - DRUM_SWING * doppler * dc;
            let h = read(&self.horn_buf, pos, hd) * (1.0 - horn_am * 0.5 * (1.0 - hc));
            let d = read(&self.drum_buf, pos, dd) * (1.0 - drum_am * 0.5 * (1.0 - dc));
            *w = horn_g * h + drum_g * d;
        }
        let back = (pos + BUF - ROTARY_DELAY) & MASK;
        let dry = [self.dry_buf[0][back], self.dry_buf[1][back]];
        self.pos = (pos + 1) & MASK;
        (
            (dry[0] + mix * (wet[0] - dry[0])) * vol,
            (dry[1] + mix * (wet[1] - dry[1])) * vol,
        )
    }
}
