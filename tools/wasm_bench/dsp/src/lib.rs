//! Two workloads, the same source natively and in wasm.
//! Eq: what ORB-EQ1 does with everything on: 12 biquads per channel in f64 (SUB CLEAN 2, low
//! cut 2, high cut 2, 6 bands) and a smoothed output gain. Delay: a 1 s stereo feedback delay
//! with a modulated Hermite read and a soft clip (loads and stores at computed addresses).
use std::f64::consts::PI;
pub const MAX: usize = 64;

#[derive(Clone, Copy, Default)]
struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
}
impl Biquad {
    #[inline]
    fn process(&mut self, x: f64) -> f64 {
        let out = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * out + self.z2;
        self.z2 = self.b2 * x - self.a2 * out;
        out
    }
    fn rbj(kind: u8, sr: f64, f: f64, q: f64, db: f64) -> Self {
        let w = 2.0 * PI * f / sr;
        let (s, c) = (w.sin(), w.cos());
        let al = s / (2.0 * q);
        let a = 10f64.powf(db / 40.0);
        let (b0, b1, b2, a0, a1, a2) = match kind {
            0 => (
                (1.0 + c) / 2.0,
                -(1.0 + c),
                (1.0 + c) / 2.0,
                1.0 + al,
                -2.0 * c,
                1.0 - al,
            ),
            1 => (
                (1.0 - c) / 2.0,
                1.0 - c,
                (1.0 - c) / 2.0,
                1.0 + al,
                -2.0 * c,
                1.0 - al,
            ),
            _ => (
                1.0 + al * a,
                -2.0 * c,
                1.0 - al * a,
                1.0 + al / a,
                -2.0 * c,
                1.0 - al / a,
            ),
        };
        Biquad {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
            z1: 0.0,
            z2: 0.0,
        }
    }
}

pub struct Eq {
    f: [[Biquad; 12]; 2],
    gain: f64,
    target: f64,
    k: f64,
}
impl Eq {
    pub fn new(sr: f64) -> Self {
        let b = |k, f, q, db| Biquad::rbj(k, sr, f, q, db);
        let chain = [
            b(0, 25.0, 0.54, 0.0),
            b(0, 25.0, 1.31, 0.0),
            b(0, 40.0, 0.54, 0.0),
            b(0, 40.0, 1.31, 0.0),
            b(1, 16000.0, 0.54, 0.0),
            b(1, 16000.0, 1.31, 0.0),
            b(2, 90.0, 0.7, 3.0),
            b(2, 250.0, 1.0, -2.0),
            b(2, 700.0, 1.4, 2.5),
            b(2, 2200.0, 1.0, -3.0),
            b(2, 5200.0, 0.9, 2.0),
            b(2, 11000.0, 0.7, 1.5),
        ];
        Eq {
            f: [chain; 2],
            gain: 1.0,
            target: 10f64.powf(-1.0 / 20.0),
            k: 1.0 - (-1.0 / (0.010 * sr)).exp(),
        }
    }
    pub fn process(&mut self, inp: &[[f64; MAX]; 2], out: &mut [[f64; MAX]; 2], n: usize) {
        let n = n.min(MAX);
        for i in 0..n {
            self.gain += self.k * (self.target - self.gain);
            for ch in 0..2 {
                let mut x = inp[ch][i];
                for b in &mut self.f[ch] {
                    x = b.process(x);
                }
                out[ch][i] = x * self.gain;
            }
        }
    }
}

const LINE: usize = 65536;
pub struct Delay {
    line: Vec<f64>,
    pos: usize,
    phase: f64,
    inc: f64,
}
impl Delay {
    pub fn new(sr: f64) -> Self {
        Delay {
            line: vec![0.0; 2 * LINE],
            pos: 0,
            phase: 0.0,
            inc: 0.7 / sr,
        }
    }
    pub fn process(&mut self, inp: &[[f64; MAX]; 2], out: &mut [[f64; MAX]; 2], n: usize) {
        let n = n.min(MAX);
        for i in 0..n {
            self.phase += self.inc;
            if self.phase >= 1.0 {
                self.phase -= 1.0;
            }
            let tri = 4.0 * (self.phase - 0.5).abs() - 1.0;
            for ch in 0..2 {
                let d = 16000.0 + 200.0 * tri + 900.0 * ch as f64;
                let di = d as usize;
                let t = d - di as f64;
                let at = |k: usize| {
                    self.line[(ch + 2 * ((self.pos + LINE - di - k) & (LINE - 1))) & (2 * LINE - 1)]
                };
                let (a, b, c, e) = (at(0), at(1), at(2), at(3));
                let c1 = 0.5 * (c - a);
                let c2 = a - 2.5 * b + 2.0 * c - 0.5 * e;
                let c3 = 0.5 * (e - a) + 1.5 * (b - c);
                let wet = ((c3 * t + c2) * t + c1) * t + b;
                let x = inp[ch][i];
                let y = x + 0.45 * wet;
                self.line[ch + 2 * self.pos] = y / (1.0 + y.abs());
                out[ch][i] = x * 0.7 + wet * 0.3;
            }
            self.pos = (self.pos + 1) & (LINE - 1);
        }
    }
}
