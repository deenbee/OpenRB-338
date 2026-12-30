//! What most modules need. Everything here starts again with `reset`, allocates only in `new`, and
//! keeps denormals (numbers so small that the processor gets slow) out of its memory.

use std::f64::consts::TAU;

use crate::Error;

/// `x`, or 0 when it is too small to matter (-600 dB). For the state of a filter of your own: a
/// tail that fades into denormals costs several times the usual time.
pub fn flush(x: f64) -> f64 {
    if x.abs() < 1e-30 { 0.0 } else { x }
}

/// Decibels to a factor: 0 dB is 1, -6 dB about a half.
pub fn db_to_gain(db: f64) -> f64 {
    10f64.powf(db / 20.0)
}

/// A value that goes to its target little by little, so that a knob makes no click: each step takes
/// away the same part of the distance.
#[derive(Clone, Copy, Debug)]
pub struct Smooth {
    rate: f64,
    value: f64,
    target: f64,
    /// The next target is taken at once.
    fresh: bool,
}

impl Smooth {
    /// Covers 63 % of the distance in `seconds`, 95 % in three times that. 0.005 to 0.02 is usual
    /// for a gain.
    pub fn new(seconds: f64, sample_rate: f64) -> Self {
        let frames = seconds * sample_rate;
        Self::with_rate(if frames > 0.0 {
            1.0 - (-1.0 / frames).exp()
        } else {
            1.0
        })
    }

    /// Covers this part of the distance at each step, 0 to 1.
    pub fn with_rate(rate: f64) -> Self {
        Self {
            rate,
            value: 0.0,
            target: 0.0,
            fresh: true,
        }
    }

    /// Where to go. The first target after `new` or [`reset`](Self::reset) is taken at once.
    pub fn set(&mut self, target: f64) {
        self.target = target;
        if self.fresh {
            self.fresh = false;
            self.value = target;
        }
    }

    /// One step; call it once for each frame.
    pub fn step(&mut self) -> f64 {
        self.value = flush(self.value + (self.target - self.value) * self.rate);
        self.value
    }

    pub fn reset(&mut self) {
        self.fresh = true;
    }
}

/// The gentlest low-pass filter, 6 dB for each octave. What it takes away is the matching
/// high-pass: `x - filter.process(x)`.
#[derive(Clone, Copy, Debug)]
pub struct OnePole {
    k: f64,
    state: f64,
}

impl Default for OnePole {
    fn default() -> Self {
        Self::new()
    }
}

impl OnePole {
    /// Lets everything through until [`set_low_pass`](Self::set_low_pass).
    pub fn new() -> Self {
        Self { k: 1.0, state: 0.0 }
    }

    pub fn set_low_pass(&mut self, hz: f64, sample_rate: f64) {
        self.k = 1.0 - (-TAU * hz / sample_rate).exp();
    }

    pub fn process(&mut self, x: f64) -> f64 {
        self.state = flush(self.state + self.k * (x - self.state));
        self.state
    }

    pub fn reset(&mut self) {
        self.state = 0.0;
    }
}

/// What a [`Biquad`] does: the formulas of Robert Bristow-Johnson's Audio EQ Cookbook. A frequency
/// is kept from 1 Hz to 49 % of the sample rate, a `q` from 0.01 up, so a filter is always stable.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coefficients {
    pub b: [f64; 3],
    /// The second and the third; the first one is 1.
    pub a: [f64; 2],
}

impl Coefficients {
    /// Lets everything through.
    pub const THROUGH: Self = Self {
        b: [1.0, 0.0, 0.0],
        a: [0.0, 0.0],
    };

    fn from([b0, b1, b2, a0, a1, a2]: [f64; 6]) -> Self {
        Self {
            b: [b0 / a0, b1 / a0, b2 / a0],
            a: [a1 / a0, a2 / a0],
        }
    }

    /// 12 dB for each octave above `hz`; a `q` of 0.707 has no bump.
    pub fn low_pass(hz: f64, q: f64, sample_rate: f64) -> Self {
        let (cos, alpha) = angle(hz, q, sample_rate);
        let b = 1.0 - cos;
        Self::from([b / 2.0, b, b / 2.0, 1.0 + alpha, -2.0 * cos, 1.0 - alpha])
    }

    /// 12 dB for each octave below `hz`.
    pub fn high_pass(hz: f64, q: f64, sample_rate: f64) -> Self {
        let (cos, alpha) = angle(hz, q, sample_rate);
        let b = 1.0 + cos;
        Self::from([b / 2.0, -b, b / 2.0, 1.0 + alpha, -2.0 * cos, 1.0 - alpha])
    }

    /// What is around `hz`, at its own level there.
    pub fn band_pass(hz: f64, q: f64, sample_rate: f64) -> Self {
        let (cos, alpha) = angle(hz, q, sample_rate);
        Self::from([alpha, 0.0, -alpha, 1.0 + alpha, -2.0 * cos, 1.0 - alpha])
    }

    /// Raises or lowers what is around `hz`.
    pub fn peak(hz: f64, q: f64, db: f64, sample_rate: f64) -> Self {
        let (cos, alpha) = angle(hz, q, sample_rate);
        let a = db_to_gain(db / 2.0);
        let (up, down) = (alpha * a, alpha / a);
        Self::from([
            1.0 + up,
            -2.0 * cos,
            1.0 - up,
            1.0 + down,
            -2.0 * cos,
            1.0 - down,
        ])
    }

    /// Raises or lowers what is below `hz`.
    pub fn low_shelf(hz: f64, q: f64, db: f64, sample_rate: f64) -> Self {
        Self::shelf(hz, q, db, sample_rate, -1.0)
    }

    /// Raises or lowers what is above `hz`.
    pub fn high_shelf(hz: f64, q: f64, db: f64, sample_rate: f64) -> Self {
        Self::shelf(hz, q, db, sample_rate, 1.0)
    }

    /// `side` is -1 for the low one; the two differ in the sign of the cosine and of the odd terms.
    fn shelf(hz: f64, q: f64, db: f64, sample_rate: f64, side: f64) -> Self {
        let (cos, alpha) = angle(hz, q, sample_rate);
        let a = db_to_gain(db / 2.0);
        let (cos, root) = (side * cos, 2.0 * a.sqrt() * alpha);
        let (sum, difference) = (a + 1.0, a - 1.0);
        Self::from([
            a * (sum + difference * cos + root),
            side * -2.0 * a * (difference + sum * cos),
            a * (sum + difference * cos - root),
            sum - difference * cos + root,
            side * 2.0 * (difference - sum * cos),
            sum - difference * cos - root,
        ])
    }
}

fn angle(hz: f64, q: f64, sample_rate: f64) -> (f64, f64) {
    let w = TAU * hz.min(0.49 * sample_rate).max(1.0) / sample_rate;
    (w.cos(), w.sin() / (2.0 * q.max(0.01)))
}

/// A filter of the second order, for one channel.
#[derive(Clone, Copy, Debug)]
pub struct Biquad {
    c: Coefficients,
    z: [f64; 2],
}

impl Default for Biquad {
    fn default() -> Self {
        Self::new()
    }
}

impl Biquad {
    /// Lets everything through until [`set`](Self::set).
    pub fn new() -> Self {
        Self {
            c: Coefficients::THROUGH,
            z: [0.0; 2],
        }
    }

    /// Another filter; the sound goes on.
    pub fn set(&mut self, c: Coefficients) {
        self.c = c;
    }

    pub fn process(&mut self, x: f64) -> f64 {
        let Coefficients { b, a } = &self.c;
        let y = b[0] * x + self.z[0];
        self.z = [
            flush(b[1] * x - a[0] * y + self.z[1]),
            flush(b[2] * x - a[1] * y),
        ];
        y
    }

    pub fn reset(&mut self) {
        self.z = [0.0; 2];
    }
}

/// A delay for one channel. It keeps 32-bit floats, so a second at 44100 Hz takes at least 172 KB
/// (the length is rounded up to a power of two).
#[derive(Clone, Debug)]
pub struct DelayLine {
    line: Vec<f32>,
    /// Where the next sample goes.
    at: usize,
    /// How many samples were written since the start: what is older is not this run's.
    filled: usize,
}

impl DelayLine {
    /// Room for a delay of `max_frames`, or [`Error::MEMORY`].
    pub fn new(max_frames: usize) -> Result<Self, Error> {
        // one more for the interpolation, and one that is being written
        let len = max_frames.checked_add(2);
        let len = len.and_then(usize::checked_next_power_of_two);
        let len = len.ok_or(Error::MEMORY)?;
        let mut line = Vec::new();
        line.try_reserve_exact(len).map_err(|_| Error::MEMORY)?;
        line.extend((0..len).map(|_| 0f32));
        Ok(Self {
            line,
            at: 0,
            filled: 0,
        })
    }

    /// Writes the next sample. Read before you write: the last sample written is then 1 frame old.
    pub fn write(&mut self, x: f64) {
        if let Some(to) = self.line.get_mut(self.at) {
            *to = flush(x) as f32;
        }
        self.at = (self.at + 1) & (self.line.len() - 1);
        self.filled = (self.filled + 1).min(self.line.len() - 1);
    }

    /// The sample written `frames` ago, 1 for the last one; 0 if there is none.
    pub fn tap(&self, frames: usize) -> f64 {
        if frames == 0 || frames > self.filled {
            return 0.0;
        }
        let at = (self.at + self.line.len() - frames) & (self.line.len() - 1);
        self.line.get(at).map_or(0.0, |x| f64::from(*x))
    }

    /// The same between two samples, on a straight line. `frames` is kept from 1 to the room of
    /// the line, so a delay that moves needs no check.
    pub fn read(&self, frames: f64) -> f64 {
        let frames = frames.min((self.line.len() - 2) as f64).max(1.0);
        let (whole, t) = (frames as usize, frames.fract());
        self.tap(whole) * (1.0 - t) + self.tap(whole + 1) * t
    }

    /// Forgets everything at once, however long the line is.
    pub fn reset(&mut self) {
        self.at = 0;
        self.filled = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 44_100.0;

    /// How loud a sine of `hz` comes out, in dB.
    fn level(mut f: impl FnMut(f64) -> f64, hz: f64) -> f64 {
        let sine = |i: usize| (TAU * hz * i as f64 / RATE).sin();
        let peak = (0..44_100).map(|i| (i, f(sine(i))));
        let peak = peak.filter(|(i, _)| *i > 22_050).map(|(_, y)| y.abs());
        20.0 * peak.fold(0.0, f64::max).log10()
    }

    fn biquad(c: Coefficients) -> impl FnMut(f64) -> f64 {
        let mut f = Biquad::new();
        f.set(c);
        move |x| f.process(x)
    }

    #[track_caller]
    fn near(a: f64, b: f64, by: f64) {
        assert!((a - b).abs() <= by, "{a} is not {b}");
    }

    #[test]
    fn filters_do_what_they_say() {
        let q = std::f64::consts::FRAC_1_SQRT_2;
        let c = Coefficients::low_pass(1000.0, q, RATE);
        near(level(biquad(c), 50.0), 0.0, 0.01);
        near(level(biquad(c), 1000.0), -3.01, 0.01);
        near(level(biquad(c), 4000.0), -24.5, 0.7);
        let c = Coefficients::high_pass(1000.0, q, RATE);
        near(level(biquad(c), 10_000.0), 0.0, 0.01);
        near(level(biquad(c), 1000.0), -3.01, 0.01);
        near(level(biquad(c), 250.0), -24.1, 0.1);
        let c = Coefficients::band_pass(1000.0, 4.0, RATE);
        near(level(biquad(c), 1000.0), 0.0, 0.01);
        assert!(level(biquad(c), 100.0) < -30.0);
        for db in [-12.0, 6.0] {
            let c = Coefficients::peak(1000.0, 1.0, db, RATE);
            near(level(biquad(c), 1000.0), db, 0.01);
            near(level(biquad(c), 20.0), 0.0, 0.01);
            let c = Coefficients::low_shelf(500.0, q, db, RATE);
            near(level(biquad(c), 20.0), db, 0.01);
            near(level(biquad(c), 500.0), db / 2.0, 0.01);
            near(level(biquad(c), 10_000.0), 0.0, 0.01);
            let c = Coefficients::high_shelf(2000.0, q, db, RATE);
            near(level(biquad(c), 50.0), 0.0, 0.01);
            near(level(biquad(c), 2000.0), db / 2.0, 0.01);
            near(level(biquad(c), 20_000.0), db, 0.05);
        }
        near(level(|x| x, 1000.0), 0.0, 0.01);
        near(level(biquad(Coefficients::THROUGH), 1000.0), 0.0, 0.01);

        let mut f = OnePole::new();
        f.set_low_pass(1000.0, RATE);
        near(level(|x| f.process(x), 1000.0), -3.0, 0.2);
    }

    #[test]
    fn filters_are_stable_with_any_control() {
        for hz in [-5.0, 0.0, 1e9] {
            for q in [0.0, 1e6] {
                let mut f = biquad(Coefficients::low_pass(hz, q, RATE));
                let most = (0..100_000).map(|i| f(f64::from(i % 2)).abs());
                assert!(most.fold(0.0, f64::max) < 1e7, "{hz} Hz, {q}");
            }
        }
    }

    /// After an impulse every state gets to 0 and not to a denormal.
    #[test]
    fn tails_end() {
        let mut low = OnePole::new();
        low.set_low_pass(20.0, RATE);
        let mut two = Biquad::new();
        two.set(Coefficients::low_pass(20.0, 0.7, RATE));
        let mut smooth = Smooth::new(0.01, RATE);
        smooth.set(1.0);
        smooth.set(0.0);
        let mut last = [1.0; 3];
        for i in 0..60_000 {
            let x = if i == 0 { 1.0 } else { 0.0 };
            last = [low.process(x), two.process(x), smooth.step()];
            assert!(last.iter().all(|y| *y == 0.0 || y.is_normal()));
        }
        assert_eq!(last, [0.0; 3]);
        assert_eq!((flush(1e-310), flush(-1e-20)), (0.0, -1e-20));
        assert!(flush(f64::NAN).is_nan());
    }

    #[test]
    fn smooth_starts_at_its_target() {
        let mut s = Smooth::new(0.01, RATE);
        s.set(3.0);
        assert_eq!(s.step(), 3.0);
        s.set(4.0);
        let after: Vec<f64> = (0..441).map(|_| s.step()).collect();
        assert!(after[0] < 3.01 && after.is_sorted());
        near(after[440], 4.0 - (-1f64).exp(), 1e-9);
        s.reset();
        s.set(-1.0);
        assert_eq!(s.step(), -1.0);
        let mut at_once = Smooth::new(0.0, RATE);
        at_once.set(1.0);
        at_once.set(2.0);
        assert_eq!(at_once.step(), 2.0);
        near(db_to_gain(-20.0), 0.1, 1e-15);
    }

    #[test]
    fn a_delay_line_forgets_without_clearing() {
        let mut d = DelayLine::new(5).unwrap();
        assert_eq!(d.line.len(), 8);
        assert_eq!((d.tap(0), d.tap(1), d.read(2.0)), (0.0, 0.0, 0.0));
        for i in 1..=20 {
            d.write(f64::from(i));
        }
        assert_eq!((d.tap(1), d.tap(5), d.tap(7)), (20.0, 16.0, 14.0));
        assert_eq!((d.read(1.0), d.read(2.25)), (20.0, 18.75));
        // kept inside the line
        assert_eq!((d.read(-3.0), d.read(1e9)), (20.0, 15.0));
        d.reset();
        assert_eq!((d.tap(1), d.tap(7)), (0.0, 0.0));
        d.write(1.0);
        assert_eq!((d.tap(1), d.tap(2), d.read(1.5)), (1.0, 0.0, 0.5));
        assert_eq!(DelayLine::new(usize::MAX).unwrap_err(), Error::MEMORY);
        assert_eq!(DelayLine::new(usize::MAX / 4).unwrap_err(), Error::MEMORY);
    }
}
