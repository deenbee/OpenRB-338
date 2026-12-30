//! ORB-ClassComp: a stereo mastering compressor after the classic rack compressors with a
//! sidechain: input gain, threshold with a soft knee switch, a ratio from 1:1 to ∞:1, attack,
//! release with an adaptive (program dependent) mode, a sidechain (the key: the mix, the
//! TR-808's or the TR-909's whole channel, or the cable in its KEY IN, with a key filter and
//! SOLO), and output gain.
//! Feed-forward, stereo linked, log-domain detector; zero latency.

use super::{
    Biquad, EPSILON, ON_FADE, OnFade, SAMPLE_RATE, fade_curve, fade_to, gain_reduction_db,
};

/// The ratio the RATIO knob reads as ∞:1 (a limiter): at or above it the slope is 1.
pub const CLASSCOMP_RATIO_INF: f32 = 100.0;
/// The width of the knee with SOFT KNEE on, in dB.
pub const CLASSCOMP_SOFT_KNEE_DB: f64 = 12.0;
/// The cutoff of the sidechain key filter (a 12 dB/oct high-pass), in Hz: with the sidechain
/// on, the bass does not drive the compressor.
pub const CLASSCOMP_KEY_HZ: f64 = 120.0;

/// What the compressor listens to (its sidechain key) without its KEY IN
/// ([`ClassCompSettings::key_in`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum KeySource {
    /// The signal it compresses (the rack's mix).
    #[default]
    Mix,
    /// The TR-808's channel (every instrument of it, after its inserts and before its fader).
    Tr808,
    /// The TR-909's channel, the same way.
    Tr909,
}

impl KeySource {
    pub const ALL: [KeySource; 3] = [Self::Mix, Self::Tr808, Self::Tr909];
}

/// Settings of ORB-ClassComp.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClassCompSettings {
    /// Off by default: the rack sounds as before the unit was added.
    pub enabled: bool,
    /// Input gain in dB (-12.0 to +12.0).
    pub input_db: f32,
    /// Threshold in dB (-36.0 to 0.0).
    pub threshold_db: f32,
    /// A 12 dB knee instead of a hard one.
    pub soft_knee: bool,
    /// Ratio, 1.0 to [`CLASSCOMP_RATIO_INF`] (∞:1).
    pub ratio: f32,
    /// Attack in ms (0.1 to 100.0).
    pub attack_ms: f32,
    /// Release in ms (10.0 to 1000.0).
    pub release_ms: f32,
    /// Adaptive release: shorter after a transient, longer under sustained compression.
    pub adapt_release: bool,
    /// What the detector listens to: the mix, or a drum machine's channel (the external
    /// sidechain).
    pub key: KeySource,
    /// The selector's fourth position, IN (task-283): the detector listens to the KEY IN jack
    /// instead of `key`, which keeps the position to go back to. Without a cable there it hears
    /// nothing, so it does not compress. Apart from `key`, whose three positions are the range
    /// of its CV input and what older files and apps know.
    pub key_in: bool,
    /// The key filter: the detector hears its key high-passed at [`CLASSCOMP_KEY_HZ`].
    pub sidechain: bool,
    /// The output is what the detector hears (the key), to listen to the sidechain.
    pub solo: bool,
    /// Output gain in dB (-12.0 to +24.0).
    pub output_db: f32,
}

impl Default for ClassCompSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            input_db: 0.0,
            threshold_db: -12.0,
            soft_knee: true,
            ratio: 4.0,
            attack_ms: 10.0,
            release_ms: 200.0,
            adapt_release: false,
            key: KeySource::Mix,
            key_in: false,
            sidechain: false,
            solo: false,
            output_db: 0.0,
        }
    }
}

impl ClassCompSettings {
    /// What the detector listens to: `None` is the KEY IN jack.
    fn source(&self) -> Option<KeySource> {
        (!self.key_in).then_some(self.key)
    }

    /// The ratio the static curve uses: infinite at the top of the knob.
    pub fn effective_ratio(&self) -> f64 {
        if self.ratio >= CLASSCOMP_RATIO_INF {
            f64::INFINITY
        } else {
            (self.ratio as f64).max(1.0)
        }
    }

    /// The gain reduction in dB (positive) of a steady level of `level_db` at the detector.
    pub fn static_gr_db(&self, level_db: f64) -> f64 {
        let knee = if self.soft_knee {
            CLASSCOMP_SOFT_KNEE_DB
        } else {
            0.0
        };
        gain_reduction_db(
            level_db,
            self.threshold_db as f64,
            self.effective_ratio(),
            knee,
        )
    }
}

/// What ORB-ClassComp does in one block, from its settings.
#[derive(Debug, Clone, Copy)]
pub(super) struct ClassCompParams {
    s: ClassCompSettings,
    input_t: f64,
    output_t: f64,
    att: f64,
    rel_fast: f64,
    rel_slow: f64,
    slow_k: f64,
}

impl ClassCompParams {
    pub(super) fn new(s: &ClassCompSettings) -> Self {
        let coef = |ms: f64| (-1.0 / (ms * 0.001 * SAMPLE_RATE)).exp();
        let release = (s.release_ms as f64).clamp(10.0, 1000.0);
        let (rel_fast, rel_slow) = if s.adapt_release {
            // half the release after a transient, three times it under sustained compression
            (coef(release * 0.5), coef(release * 3.0))
        } else {
            (coef(release), coef(release))
        };
        Self {
            s: *s,
            input_t: 10.0f64.powf((s.input_db as f64).clamp(-12.0, 12.0) / 20.0),
            output_t: 10.0f64.powf((s.output_db as f64).clamp(-12.0, 24.0) / 20.0),
            att: coef((s.attack_ms as f64).clamp(0.1, 100.0)),
            rel_fast,
            rel_slow,
            slow_k: 1.0 - (-1.0 / (1.5 * SAMPLE_RATE)).exp(),
        }
    }

    /// The input gain the smoother heads for.
    pub(super) fn input_target(&self) -> f64 {
        self.input_t
    }

    /// The output gain the smoother heads for.
    pub(super) fn output_target(&self) -> f64 {
        self.output_t
    }
}

/// The state of ORB-ClassComp.
#[derive(Debug, Clone, Copy)]
pub(super) struct ClassComp {
    key: [Biquad; 2],
    /// The key filter of an external (mono) key.
    key_ext: Biquad,
    /// The key filters of the KEY IN, which run all the time as the mix's do.
    key_in: [Biquad; 2],
    /// The smoothed gain reduction in dB (positive).
    gr: f64,
    /// A slow average of the gain reduction, for the adaptive release.
    slow: f64,
    /// The share of what SOLO lets hear.
    solo: OnFade,
    heard: Heard,
}

/// The keys that reach the unit from outside its audio, one sample of each, in time with it.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Keys {
    /// The TR-808's and the TR-909's channel.
    pub drums: [f64; 2],
    /// The KEY IN's left and right.
    pub cable: [f64; 2],
}

/// A key ([`ClassCompSettings::source`]) and whether it is filtered.
type Key = (Option<KeySource>, bool);

/// The key as SOLO lets it be heard. When KEY or the filter's switch changes, the detector
/// takes the new key at once and this crosses to it in [`ON_FADE`] samples (task-270); a change
/// during a crossing waits for its end.
#[derive(Debug, Clone, Copy, Default)]
struct Heard {
    /// The key and whether it is filtered, now (or where a crossing goes) and before it.
    now: Key,
    old: Key,
    /// The samples left of the crossing.
    left: usize,
    /// The filters of the TR-808's and the TR-909's key, which run while SOLO is heard.
    ext: [Biquad; 2],
}

impl Default for ClassComp {
    fn default() -> Self {
        let mut key = [Biquad::default(); 2];
        for b in &mut key {
            b.set_highpass(CLASSCOMP_KEY_HZ);
        }
        let mut key_ext = Biquad::default();
        key_ext.set_highpass(CLASSCOMP_KEY_HZ);
        Self {
            key,
            key_ext,
            key_in: [key_ext; 2],
            gr: 0.0,
            slow: 0.0,
            solo: OnFade::default(),
            heard: Heard::default(),
        }
    }
}

impl Heard {
    /// The sample SOLO lets hear, of the mix `mix` or of the KEY IN `cable`, each plain and
    /// filtered, or of the drum machines' keys `ext`, with the settings `s`.
    #[inline]
    fn step(
        &mut self,
        s: &ClassCompSettings,
        mix: [[f64; 2]; 2],
        cable: [[f64; 2]; 2],
        ext: [f64; 2],
    ) -> [f64; 2] {
        let filtered = [self.ext[0].process(ext[0]), self.ext[1].process(ext[1])];
        let want = (s.source(), s.sidechain);
        if self.left == 0 && self.now != want {
            self.old = self.now;
            self.now = want;
            self.left = ON_FADE;
        }
        let key = |(key, filter): Key| {
            let of = |i: usize| [if filter { filtered[i] } else { ext[i] }; 2];
            match key {
                None => cable[usize::from(filter)],
                Some(KeySource::Mix) => mix[usize::from(filter)],
                Some(KeySource::Tr808) => of(0),
                Some(KeySource::Tr909) => of(1),
            }
        };
        let now = key(self.now);
        if self.left == 0 {
            return now;
        }
        self.left -= 1;
        let old = key(self.old);
        let share = fade_curve(ON_FADE - self.left);
        [
            fade_to(old[0], now[0], share),
            fade_to(old[1], now[1], share),
        ]
    }
}

impl ClassComp {
    /// Starts a slice.
    pub(super) fn begin(&mut self, p: &ClassCompParams) {
        if self.solo.begin(p.s.solo) {
            // SOLO fades in what the key is now, its filters from silence
            self.heard = Heard {
                now: (p.s.source(), p.s.sidechain),
                ext: [Self::default().key_ext; 2],
                ..Heard::default()
            };
        }
    }

    /// One stereo sample with the smoothed input and output gains: returns the output and the
    /// gain reduction in dB. `keys` has the samples of the external keys, of which
    /// [`ClassCompSettings::source`] picks one, or the mix.
    #[inline]
    pub(super) fn process(
        &mut self,
        l: f64,
        r: f64,
        keys: Keys,
        p: &ClassCompParams,
        input: f64,
        output: f64,
    ) -> (f64, f64, f64) {
        let l = l * input;
        let r = r * input;
        // the key filters run all the time, so switching the filter on does not click
        let kl = self.key[0].process(l);
        let kr = self.key[1].process(r);
        // the external keys, scaled by the input gain like the mix
        let ext = keys.drums.map(|k| k * input);
        let cable = keys.cable.map(|k| k * input);
        let cable_f = [
            self.key_in[0].process(cable[0]),
            self.key_in[1].process(cable[1]),
        ];
        let mut drum = |k: f64| {
            let kf = self.key_ext.process(k);
            let k = if p.s.sidechain { kf } else { k };
            (k, k)
        };
        let (sl, sr) = match p.s.source() {
            Some(KeySource::Tr808) => drum(ext[0]),
            Some(KeySource::Tr909) => drum(ext[1]),
            Some(KeySource::Mix) if p.s.sidechain => (kl, kr),
            Some(KeySource::Mix) => (l, r),
            None if p.s.sidechain => (cable_f[0], cable_f[1]),
            None => (cable[0], cable[1]),
        };
        let det_db = 20.0 * (sl.abs().max(sr.abs()) + EPSILON).log10();
        let target = p.s.static_gr_db(det_db);
        if target > self.gr {
            self.gr = p.att * self.gr + (1.0 - p.att) * target;
        } else {
            let t = (self.slow / 6.0).clamp(0.0, 1.0);
            let rel = p.rel_fast + (p.rel_slow - p.rel_fast) * t;
            self.gr = rel * self.gr + (1.0 - rel) * target;
        }
        self.slow += (self.gr - self.slow) * p.slow_k;
        let solo = self.solo.step(p.s.solo);
        let key = if solo > 0.0 {
            let (mix, cable) = ([[l, r], [kl, kr]], [cable, cable_f]);
            let k = self.heard.step(&p.s, mix, cable, ext);
            k.map(|k| k * output)
        } else {
            [0.0; 2]
        };
        if solo >= 1.0 {
            return (key[0], key[1], self.gr);
        }
        let gain = 10.0f64.powf(-self.gr / 20.0) * output;
        let (l, r) = (l * gain, r * gain);
        if solo > 0.0 {
            return (fade_to(l, key[0], solo), fade_to(r, key[1], solo), self.gr);
        }
        (l, r, self.gr)
    }
}
