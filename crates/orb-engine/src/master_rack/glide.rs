//! What moves a control without a click (task-270): the glide of a value ([`Glide`]), a filter
//! whose frequency, gain and Q glide ([`Filter`]), and a filter that comes and goes
//! ([`Section`]). At rest each gives, bit for bit, what the plain value or [`Biquad`] gives.

use super::modules::SLICE;
use super::{Biquad, OnFade, SAMPLE_RATE, fade_to};

/// The time constant of each of a glide's two one-poles.
const GLIDE_SECONDS: f64 = 0.005;

/// The samples of a filter's step while it glides: its coefficients are computed once per step
/// and move in a straight line within it.
const GLIDE_BLOCK: usize = 32;

/// The constant of a one-pole of `seconds` for a step every `samples`.
fn one_pole(seconds: f64, samples: f64) -> f64 {
    1.0 - (-samples / (seconds * SAMPLE_RATE)).exp()
}

/// [`Glide::step`]'s constant for [`GLIDE_SECONDS`].
pub(super) fn glide_k() -> f64 {
    one_pole(GLIDE_SECONDS, 1.0)
}

/// [`Glide::step`]'s constant for a slower glide, of `seconds` per one-pole.
pub(super) fn slow_glide_k(seconds: f64) -> f64 {
    one_pole(seconds, 1.0)
}

/// A value that follows its control through two one-poles in a row. One alone starts to move at
/// full speed, a corner that a jump of the control makes audible; the second rounds it off.
/// When it is there, the value is the control's exactly.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Glide {
    lead: f64,
    cur: f64,
}

impl Glide {
    pub(super) fn at(value: f64) -> Self {
        Self {
            lead: value,
            cur: value,
        }
    }

    #[inline]
    pub(super) fn step(&mut self, target: f64, k: f64) -> f64 {
        if self.cur != target || self.lead != target {
            self.lead += (target - self.lead) * k;
            self.cur += (self.lead - self.cur) * k;
            let near = 1e-9 * (1.0 + target.abs());
            if (target - self.lead).abs() < near && (target - self.cur).abs() < near {
                *self = Self::at(target);
            }
        }
        self.cur
    }
}

/// What a [`Filter`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Shape {
    #[default]
    HighPass,
    LowPass,
    Bell,
    LowShelf,
    HighShelf,
}

/// Where a [`Filter`]'s knobs are.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Tone {
    pub(super) hz: f64,
    pub(super) db: f64,
    pub(super) q: f64,
}

impl Tone {
    /// A high-pass's or a low-pass's, which have only a frequency.
    pub(super) fn cut(hz: f64) -> Self {
        Self {
            hz,
            db: 0.0,
            q: 1.0,
        }
    }

    /// The scale a glide moves on: octaves and decibels.
    fn log(self) -> [f64; 3] {
        [self.hz.ln(), self.db, self.q.ln()]
    }

    fn from_log([hz, db, q]: [f64; 3]) -> Self {
        Self {
            hz: hz.exp(),
            db,
            q: q.exp(),
        }
    }
}

/// `b0, b1, b2, a1, a2`.
type Coefs = [f64; 5];

impl Shape {
    fn coefs(self, t: Tone) -> Coefs {
        let mut f = Biquad::default();
        match self {
            Shape::HighPass => f.set_highpass(t.hz),
            Shape::LowPass => f.set_lowpass(t.hz),
            Shape::Bell => f.set_peaking(t.hz, t.db, t.q),
            Shape::LowShelf => f.set_low_shelf(t.hz, t.db, t.q),
            Shape::HighShelf => f.set_high_shelf(t.hz, t.db, t.q),
        }
        [f.b0, f.b1, f.b2, f.a1, f.a2]
    }
}

/// A second-order filter of one or two channels whose knobs may move.
///
/// At rest it is [`Biquad::process`], sample for sample. That form's state is made of products
/// with the coefficients, so new coefficients read a wrong state and step. While a knob moves
/// the filter runs in direct form 1 instead, whose state is the last two inputs and outputs and
/// is right for any coefficients: the knobs glide on [`Tone::log`] (two one-poles of
/// [`GLIDE_SECONDS`]), a step per [`GLIDE_BLOCK`] samples of the filter's own grid, and the
/// coefficients go from step to step in a straight line.
#[derive(Debug, Clone, Copy)]
pub(super) struct Filter {
    shape: Shape,
    /// The knobs `c` belongs to or, during a step, those of its end.
    at: Tone,
    c: Coefs,
    /// The state at rest.
    z: [[f64; 2]; 2],
    /// The last two inputs and the last two outputs, kept up to date per run.
    hist: [[f64; 4]; 2],
    /// Whether it glides, with the two one-poles' values, the coefficients at the step's end,
    /// their move per sample, and the samples left of the step.
    moving: bool,
    lead: [f64; 3],
    cur: [f64; 3],
    next: Coefs,
    slope: Coefs,
    left: usize,
}

impl Filter {
    pub(super) fn new(shape: Shape) -> Self {
        let at = Tone::cut(1_000.0);
        Self {
            shape,
            at,
            c: [1.0, 0.0, 0.0, 0.0, 0.0],
            z: [[0.0; 2]; 2],
            hist: [[0.0; 4]; 2],
            moving: false,
            lead: [0.0; 3],
            cur: [0.0; 3],
            next: [0.0; 5],
            slope: [0.0; 5],
            left: 0,
        }
    }

    /// Starts on `t` without a glide: from silence, or in the middle of a signal that is at
    /// `now`, as if it had been there before (a low shelf, whose gain at rest is not 1, still
    /// moves a little under the fade of its switch).
    pub(super) fn start(&mut self, t: Tone, now: Option<[f64; 2]>) {
        *self = Self {
            at: t,
            c: self.shape.coefs(t),
            ..Self::new(self.shape)
        };
        if let Some(now) = now {
            for (h, x) in self.hist.iter_mut().zip(now) {
                // a high-pass holds back what stands still, the others let it through
                let y = if self.shape == Shape::HighPass {
                    0.0
                } else {
                    x
                };
                *h = [x, x, y, y];
            }
            self.rest();
        }
    }

    /// The state at rest that goes on from the history.
    fn rest(&mut self) {
        let [_, b1, b2, a1, a2] = self.c;
        for (z, [x1, x2, y1, y2]) in self.z.iter_mut().zip(self.hist) {
            *z = [b1 * x1 - a1 * y1 + b2 * x2 - a2 * y2, b2 * x1 - a2 * y1];
        }
        self.moving = false;
    }

    /// The next step of the glide to `t`.
    fn glide(&mut self, t: Tone) {
        if !self.moving {
            self.moving = true;
            self.cur = self.at.log();
            self.lead = self.cur;
        }
        let k = one_pole(GLIDE_SECONDS, GLIDE_BLOCK as f64);
        let mut there = true;
        for ((lead, cur), to) in self.lead.iter_mut().zip(&mut self.cur).zip(t.log()) {
            *lead += (to - *lead) * k;
            *cur += (*lead - *cur) * k;
            there &= (to - *lead).abs() < 1e-4 && (to - *cur).abs() < 1e-4;
        }
        self.at = if there { t } else { Tone::from_log(self.cur) };
        self.next = self.shape.coefs(self.at);
        for ((s, n), c) in self.slope.iter_mut().zip(self.next).zip(self.c) {
            *s = (n - c) / GLIDE_BLOCK as f64;
        }
        self.left = GLIDE_BLOCK;
    }

    /// Filters the channels `x` (one or two of the same length) in place, the knobs at `t`.
    #[inline]
    pub(super) fn run<const N: usize>(&mut self, t: Tone, mut x: [&mut [f64]; N]) {
        let n = x[0].len();
        let mut o = 0;
        while o < n {
            if self.left == 0 {
                if self.at == t {
                    if self.moving {
                        self.rest();
                    }
                    self.run_still(x, o, n);
                    return;
                }
                self.glide(t);
            }
            let m = self.left.min(n - o);
            self.run_moving(&mut x, o, o + m);
            self.left -= m;
            if self.left == 0 {
                self.c = self.next;
            }
            o += m;
        }
    }

    #[inline]
    fn run_still<const N: usize>(&mut self, x: [&mut [f64]; N], from: usize, to: usize) {
        let [b0, b1, b2, a1, a2] = self.c;
        let last = |x: &[&mut [f64]; N], ch: usize, old: f64| {
            let before = if to - from > 1 { x[ch][to - 2] } else { old };
            [x[ch][to - 1], before]
        };
        for ch in 0..N {
            let [x1, x2] = last(&x, ch, self.hist[ch][0]);
            self.hist[ch][0] = x1;
            self.hist[ch][1] = x2;
        }
        let mut z = self.z;
        for i in from..to {
            for ch in 0..N {
                let x = &mut x[ch][i];
                let y = b0 * *x + z[ch][0];
                z[ch][0] = b1 * *x - a1 * y + z[ch][1];
                z[ch][1] = b2 * *x - a2 * y;
                *x = y;
            }
        }
        self.z = z;
        for ch in 0..N {
            let [y1, y2] = last(&x, ch, self.hist[ch][2]);
            self.hist[ch][2] = y1;
            self.hist[ch][3] = y2;
        }
    }

    #[inline]
    fn run_moving<const N: usize>(&mut self, x: &mut [&mut [f64]; N], from: usize, to: usize) {
        for i in from..to {
            for (c, s) in self.c.iter_mut().zip(self.slope) {
                *c += s;
            }
            let [b0, b1, b2, a1, a2] = self.c;
            for ch in 0..N {
                let [x1, x2, y1, y2] = self.hist[ch];
                let x = &mut x[ch][i];
                let y = b0 * *x + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2;
                self.hist[ch] = [*x, x1, y, y1];
                *x = y;
            }
        }
    }
}

/// A [`Filter`] with a switch: its share of the signal fades in and out ([`OnFade`]), it takes
/// no time while it is out, and it comes back from the signal as it is then.
#[derive(Debug, Clone, Copy)]
pub(super) struct Section {
    filter: Filter,
    on: OnFade,
    /// The knobs of the last run with the switch on, kept while the filter fades out.
    tone: Tone,
    /// Whether there was a signal before this run: the first samples of a render come after
    /// silence.
    warm: bool,
}

impl Section {
    pub(super) fn new(shape: Shape) -> Self {
        Self {
            filter: Filter::new(shape),
            on: OnFade::default(),
            tone: Tone::cut(1_000.0),
            warm: false,
        }
    }

    /// Back to a new section.
    pub(super) fn reset(&mut self) {
        *self = Self::new(self.filter.shape);
    }

    /// The unit comes back on, and fades itself: the next run has the switch where it is,
    /// without a fade, and starts from the signal as it is.
    pub(super) fn restart(&mut self) {
        self.reset();
        self.warm = true;
    }

    /// Whether it is out of the signal.
    pub(super) fn is_out(&self) -> bool {
        self.on.is_out()
    }

    /// Filters the channels `x` (at most [`SLICE`] samples) in place, the switch on with the
    /// knobs at `tone`, or off.
    #[inline]
    pub(super) fn run<const N: usize>(&mut self, tone: Option<Tone>, x: [&mut [f64]; N]) {
        let n = x[0].len();
        let on = tone.is_some();
        self.tone = tone.unwrap_or(self.tone);
        if self.on.begin(on) {
            let now = (self.warm && n > 0).then(|| [x[0][0], x[N - 1][0]]);
            self.filter.start(self.tone, now);
        }
        self.warm |= n > 0;
        if on && self.on.is_full() {
            self.filter.run(self.tone, x);
        } else if on || !self.on.is_out() {
            let mut dry = [[0.0; SLICE]; 2];
            for (d, x) in dry.iter_mut().zip(&x) {
                d[..n].copy_from_slice(x);
            }
            let mut x = x;
            self.filter.run(self.tone, x.each_mut().map(|x| &mut **x));
            for i in 0..n {
                let share = self.on.step(on);
                for (x, d) in x.iter_mut().zip(&dry) {
                    x[i] = fade_to(d[i], x[i], share);
                }
            }
        }
    }
}
