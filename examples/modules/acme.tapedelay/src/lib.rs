//! Tape Delay: a stereo echo whose repeats get darker and softer, as a tape's do. TIME moves the
//! tape's speed, so the pitch bends while it changes; FREEZE keeps what is on the tape going
//! around and lets nothing new in.
//!
//! An example of a module with its own panel, one knob of its own and presets. It sounds as the
//! module without the SDK of docs/third_party_modules.md 3.6.

#![forbid(unsafe_code)]

use orb_module_sdk::prelude::*;

pub struct TapeDelay {
    sample_rate: f64,
    line: [DelayLine; 2],
    tone: [OnePole; 2],
    /// The delay in frames.
    time: Smooth,
}

/// The longest TIME of module.toml, in seconds.
const LONGEST: f64 = 2.0;

impl Module for TapeDelay {
    fn new(cx: &Init) -> Result<Self, Error> {
        // At 192 kHz the two lines take 4 MB of the 16 a module has.
        if !(8000.0..=192_000.0).contains(&cx.sample_rate) {
            return Err(Error::SAMPLE_RATE);
        }
        let frames = (LONGEST * cx.sample_rate).ceil() as usize;
        Ok(TapeDelay {
            sample_rate: cx.sample_rate,
            line: [DelayLine::new(frames)?, DelayLine::new(frames)?],
            tone: [OnePole::new(); 2],
            time: Smooth::with_rate(0.0005),
        })
    }

    fn reset(&mut self) {
        self.line.iter_mut().for_each(DelayLine::reset);
        self.tone.iter_mut().for_each(OnePole::reset);
        self.time.reset();
    }

    fn controls(&mut self, c: &Controls, changed: Changed) {
        if changed.time_ms() {
            self.time.set(c.time_ms * self.sample_rate / 1000.0);
        }
        if changed.tone_hz() {
            for tone in &mut self.tone {
                tone.set_low_pass(c.tone_hz, self.sample_rate);
            }
        }
    }

    fn process(&mut self, io: &mut Io) -> Result<(), Error> {
        let Controls {
            feedback,
            mix,
            freeze,
            ..
        } = io.controls;
        let input = io.input::<0>();
        let output = io.output::<0>();
        let mut peak = 0f64;
        for i in 0..input[0].len() {
            let time = self.time.step();
            for ch in 0..2 {
                let x = input[ch][i];
                let wet = self.line[ch].read(time);
                let echo = self.tone[ch].process(wet);
                let into = if freeze { echo } else { x + feedback * echo };
                // the tape saturates softly
                self.line[ch].write(into / (1.0 + 0.1 * into.abs()));
                output[ch][i] = x * (1.0 - mix) + wet * mix;
                peak = peak.max(wet.abs());
            }
        }
        io.meters.wet = peak;
        Ok(())
    }
}

orb_module!(TapeDelay, "module.toml");

#[cfg(test)]
mod tests {
    use super::*;
    use orb_module_sdk::test::Host;

    fn click() -> Vec<[f64; 2]> {
        let mut audio = vec![[0.0; 2]; 44_100];
        audio[0] = [1.0, -1.0];
        audio
    }

    /// The loudest of the frames `from..to`.
    fn loudest(audio: &[[f64; 2]], from: usize, to: usize) -> f64 {
        let samples = audio[from..to].iter().flatten();
        samples.fold(0.0, |most, x| x.abs().max(most))
    }

    #[test]
    fn the_echo_comes_after_its_time() {
        let mut host = Host::<TapeDelay>::new().unwrap();
        host.set("time_ms", 100.0);
        let out = host.run(&click()).unwrap();
        assert_eq!(out[0], [0.7, -0.7]);
        assert_eq!(loudest(&out, 1, 4400), 0.0);
        let echoes = [4410, 8820, 13_230].map(|at| loudest(&out, at - 10, at + 200));
        assert!((echoes[0] - 0.3 / 1.1).abs() < 1e-3, "{echoes:?}");
        assert!(echoes.is_sorted_by(|a, b| a > b) && echoes[2] > 1e-3);
    }

    #[test]
    fn any_block_size_sounds_the_same() {
        let mut host = Host::<TapeDelay>::new().unwrap();
        let whole = host.run(&click()).unwrap();
        host.reset();
        let cut = host.run_blocks(&click(), &[7, 1, 25, 32, 3]).unwrap();
        assert_eq!(whole, cut);
    }

    #[test]
    fn freeze_lets_nothing_in() {
        let mut host = Host::<TapeDelay>::new().unwrap();
        host.set("freeze", 1.0);
        host.set("mix", 1.0);
        assert_eq!(loudest(&host.run(&click()).unwrap(), 0, 44_100), 0.0);
        assert_eq!(host.meter("wet"), 0.0);
    }
}
