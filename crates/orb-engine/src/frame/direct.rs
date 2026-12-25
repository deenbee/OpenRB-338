//! Not in the original: the machines' clean outputs, for the Master Rack's four machine modules
//! (docs/modular_rack.md section 13). A channel whose output is cabled leaves the mix, with its
//! inserts and its delay send, and goes out alone: its bus before the inserts, through the
//! panel's level, pan and mute (the mixer's own gain ramps) and the master level.
//!
//! One fade per channel, here and nowhere else, moves it from the mix to its output and back:
//! what the output has of a sample, the mix has not. A channel at rest on the mix runs the
//! original's code. The inserts of a channel that is out go on running: the key buses and the
//! panel's meters are taken after them, and it comes back with their state of now. What the
//! delay already has of it rings out.

use super::{BLOCK, Block};

/// The mixer's channels: TB-303 #1, #2, TR-808, TR-909.
pub const CHANNELS: usize = 4;
/// The samples of a channel's fade between the mix and its output (10 ms, whole blocks).
pub const DIRECT_FADE: usize = 7 * BLOCK;

/// The channels' clean outputs over a render call: per channel, left and right.
pub type MachineOut<'a> = [[&'a mut [f32]; 2]; CHANNELS];

/// One channel's fade.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Fade {
    /// Where it is wanted: `true` on its own output.
    on: bool,
    /// Where the fade under way goes: one turned back halfway ends first, so it has no corner.
    up: bool,
    /// 0 on the mix, to [`DIRECT_FADE`] on its output.
    pos: usize,
}

impl Fade {
    /// Off the mix, all or in part.
    fn live(&self) -> bool {
        self.on || self.pos > 0
    }

    /// The output's share of the next sample.
    fn step(&mut self) -> f64 {
        if self.pos == 0 || self.pos == DIRECT_FADE {
            self.up = self.on;
        }
        self.pos = if self.up {
            (self.pos + 1).min(DIRECT_FADE)
        } else {
            self.pos.saturating_sub(1)
        };
        let t = self.pos as f64 / DIRECT_FADE as f64;
        t * t * (3.0 - 2.0 * t)
    }
}

/// The state of the four outputs.
#[derive(Debug, Clone)]
pub(super) struct Direct {
    fades: [Fade; CHANNELS],
    /// The channels whose `out` is not silence.
    pub(super) sounding: [bool; CHANNELS],
    /// The current block's outputs.
    pub(super) out: [[Block; 2]; CHANNELS],
    /// The leftover block's, as [`super::OutputState::leftover`], and its `sounding`.
    pub(super) leftover: [[Block; 2]; CHANNELS],
    pub(super) leftover_sounding: [bool; CHANNELS],
}

impl Default for Direct {
    fn default() -> Self {
        Self {
            fades: [Fade::default(); CHANNELS],
            sounding: [false; CHANNELS],
            out: [[[0.0; BLOCK]; 2]; CHANNELS],
            leftover: [[[0.0; BLOCK]; 2]; CHANNELS],
            leftover_sounding: [false; CHANNELS],
        }
    }
}

impl Direct {
    /// Where each channel is wanted: at once with `now`, else by its fade.
    pub(super) fn set(&mut self, want: [bool; CHANNELS], now: bool) {
        for (f, on) in self.fades.iter_mut().zip(want) {
            f.on = on;
            if now {
                f.pos = if on { DIRECT_FADE } else { 0 };
            }
        }
    }

    /// The channels off the mix, all or in part.
    pub(super) fn live(&self) -> [bool; CHANNELS] {
        self.fades.map(|f| f.live())
    }

    /// Starts channel `c`'s block with its clean `bus`: `None` at rest on the mix, else the
    /// output's share of each sample. The clean bus waits in `out[c][0]` for its gains.
    pub(super) fn begin(&mut self, c: usize, bus: &Block) -> Option<[f64; BLOCK]> {
        let f = &mut self.fades[c];
        if !f.live() {
            if self.sounding[c] {
                self.sounding[c] = false;
                self.out[c] = [[0.0; BLOCK]; 2];
            }
            return None;
        }
        self.sounding[c] = true;
        self.out[c][0] = *bus;
        Some(std::array::from_fn(|_| f.step()))
    }

    /// The master level `m` over the block's outputs.
    pub(super) fn master(&mut self, m: f64) {
        for (out, _) in self.out.iter_mut().zip(self.sounding).filter(|o| o.1) {
            for x in out.iter_mut().flatten() {
                *x = (*x as f64 * m) as f32;
            }
        }
    }

    /// Keeps the block as the leftover one.
    pub(super) fn keep_leftover(&mut self) {
        for c in 0..CHANNELS {
            if self.sounding[c] || self.leftover_sounding[c] {
                self.leftover[c] = self.out[c];
            }
        }
        self.leftover_sounding = self.sounding;
    }
}
