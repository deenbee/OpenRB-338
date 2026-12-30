//! Tremolo: a sine moves the level in time with the song, or with PAN on the sound from side to
//! side. While the song is stopped it goes on at the song's tempo, so that a sound played live has
//! it too. An example of a small module that draws nothing: see module.toml.

#![forbid(unsafe_code)]

use std::f64::consts::TAU;

use orb_module_sdk::prelude::*;

/// How long each step of RATE lasts, in ticks: a beat has 192.
const PERIODS: [f64; 5] = [384.0, 192.0, 96.0, 64.0, 48.0];

pub struct Tremolo {
    sample_rate: f64,
    /// The song's position, which goes on here while the song is stopped.
    ticks: f64,
    gain: [Smooth; 2],
}

impl Module for Tremolo {
    fn new(cx: &Init) -> Result<Self, Error> {
        Ok(Tremolo {
            sample_rate: cx.sample_rate,
            ticks: 0.0,
            gain: [Smooth::new(0.002, cx.sample_rate); 2],
        })
    }

    fn reset(&mut self) {
        self.ticks = 0.0;
        self.gain.iter_mut().for_each(Smooth::reset);
    }

    fn process(&mut self, io: &mut Io) -> Result<(), Error> {
        let Controls { rate, depth, pan } = io.controls;
        let period = PERIODS[rate];
        let step = io.transport.ticks_per_frame(self.sample_rate);
        if io.transport.playing {
            self.ticks = io.transport.ticks;
        }
        let input = io.input::<0>();
        let output = io.output::<0>();
        for i in 0..input[0].len() {
            let wave = 0.5 - 0.5 * (TAU * self.ticks / period).cos();
            self.ticks += step;
            for ch in 0..2 {
                let down = if pan && ch == 1 { 1.0 - wave } else { wave };
                self.gain[ch].set(1.0 - depth * down);
                output[ch][i] = input[ch][i] * self.gain[ch].step();
            }
        }
        Ok(())
    }
}

orb_module!(Tremolo, "module.toml");

#[cfg(test)]
mod tests {
    use super::*;
    use orb_module_sdk::test::Host;

    /// A beat of 1.0 while the song plays from its start; at 125 beats per minute it is 21168
    /// frames.
    fn beat(set: &[(&str, f64)]) -> Vec<[f64; 2]> {
        let mut host = Host::<Tremolo>::new().unwrap();
        for (key, value) in set {
            host.set(key, *value);
        }
        host.transport.playing = true;
        host.run(&[[1.0; 2]; 21_168]).unwrap()
    }

    #[test]
    fn it_moves_in_time_with_the_song() {
        // an eighth is half of the beat, and its middle the softest place
        let out = beat(&[("depth", 1.0)]);
        for (at, level) in [(0, 1.0), (5292, 0.0), (10_584, 1.0), (15_876, 0.0)] {
            assert!((out[at][0] - level).abs() < 0.01, "{at}: {:?}", out[at]);
            assert_eq!(out[at][0], out[at][1]);
        }
        assert!(beat(&[("depth", 0.0)]).iter().flatten().all(|x| *x == 1.0));
    }

    #[test]
    fn pan_moves_the_sides_against_each_other() {
        let out = beat(&[("depth", 1.0), ("pan", 1.0), ("rate", 1.0)]);
        assert!(out[0][1] < 0.01 && out[10_584][0] < 0.01);
        // what one side loses the other one gets
        assert!(out.iter().all(|[l, r]| (l + r - 1.0).abs() < 1e-9));
    }
}
