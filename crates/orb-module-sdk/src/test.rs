//! Runs a module in a plain `cargo test`, without WebAssembly and without the app.

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;

use crate::abi::{ControlInfo, Runner};
use crate::{Error, Module, Transport};

/// A module as orb would call it: 44100 Hz, blocks of 32 frames, and the controls at the defaults
/// of `module.toml`.
///
/// It is the same Rust code compiled for this computer, so `sin` or `exp` can differ from the
/// module's in the last bit, and there is no limit of time or memory here.
///
/// ```no_run
/// # use orb_module_sdk::prelude::*;
/// # pub struct Gain;
/// # impl Module for Gain {
/// #     fn new(_: &Init) -> Result<Self, Error> { Ok(Gain) }
/// #     fn reset(&mut self) {}
/// #     fn process(&mut self, _: &mut Io) -> Result<(), Error> { Ok(()) }
/// # }
/// # orb_module!(Gain, "tests/gain.toml");
/// # fn main() -> Result<(), Error> {
/// use orb_module_sdk::test::Host;
///
/// let mut host = Host::<Gain>::new()?;
/// host.set("gain", -20.0);
/// let output = host.run(&[[1.0, -1.0]; 100])?;
/// assert!((output[99][0] - 0.1).abs() < 1e-9);
/// # Ok(())
/// # }
/// ```
pub struct Host<M: Module> {
    runner: Runner<M>,
    values: Vec<f64>,
    changed: u64,
    sample_rate: f64,
    /// Stopped, at 125 beats per minute, until the test says otherwise. While it plays, its
    /// position moves with the audio.
    pub transport: Transport,
}

/// The number of the control `key`.
#[track_caller]
fn find(controls: &[ControlInfo], key: &str) -> usize {
    match controls.iter().position(|c| c.key == key) {
        Some(k) => k,
        None => panic!("module.toml has no control {key:?}"),
    }
}

impl<M: Module> Host<M> {
    pub fn new() -> Result<Self, Error> {
        Self::with(44_100.0, 32)
    }

    pub fn with(sample_rate: f64, max_block: usize) -> Result<Self, Error> {
        let mut host = Self {
            runner: Runner::new(sample_rate, max_block)?,
            values: M::CONTROLS.iter().map(|c| c.default).collect(),
            changed: 0,
            sample_rate,
            transport: Transport {
                playing: false,
                tempo: 125.0,
                ticks: 0.0,
            },
        };
        host.reset();
        Ok(host)
    }

    /// The module starts again; its controls stay as they are.
    pub fn reset(&mut self) {
        self.runner.reset();
        self.changed = u64::MAX;
    }

    /// Sets a control by its key, in its own unit: 0 or 1 for a switch, the number of the step
    /// for a stepped one. Panics if there is no such control or the value is out of its range.
    #[track_caller]
    pub fn set(&mut self, key: &str, value: f64) {
        let k = find(M::CONTROLS, key);
        let c = &M::CONTROLS[k];
        assert!(
            (c.min..=c.max).contains(&value) && !(c.whole && value.fract() != 0.0),
            "{key}: {value} is not a value of {} to {}",
            c.min,
            c.max
        );
        self.values[k] = value;
        self.changed |= 1 << k;
    }

    /// The value of a meter, by its key.
    #[track_caller]
    pub fn meter(&self, key: &str) -> f64 {
        use crate::abi::MeterSet;
        let Some(k) = M::METERS.iter().position(|m| *m == key) else {
            panic!("module.toml has no meter {key:?}");
        };
        let mut value = 0.0;
        self.runner.meters.write(|i, x| {
            if i == k {
                value = x;
            }
        });
        value
    }

    /// Plays `input`, `[left, right]` for each frame, through the main input, and gives the main
    /// output. The next call goes on where this one ended.
    pub fn run(&mut self, input: &[[f64; 2]]) -> Result<Vec<[f64; 2]>, Error> {
        let block = self.runner.max_block;
        self.run_blocks(input, &[block])
    }

    /// The same in blocks of these sizes, in turn: a module must sound the same with any.
    pub fn run_blocks(
        &mut self,
        input: &[[f64; 2]],
        sizes: &[usize],
    ) -> Result<Vec<[f64; 2]>, Error> {
        let mut out = self.run_ports(&[input], input.len(), sizes)?;
        Ok(out.swap_remove(0))
    }

    /// `frames` frames of a module with any number of inputs and outputs. An input that is not
    /// given, or too short, is silent. The result has an entry for each output.
    pub fn run_ports(
        &mut self,
        inputs: &[&[[f64; 2]]],
        frames: usize,
        sizes: &[usize],
    ) -> Result<Vec<Vec<[f64; 2]>>, Error> {
        let max = self.runner.max_block;
        assert!(
            !sizes.is_empty() && sizes.iter().all(|n| (1..=max).contains(n)),
            "blocks are of 1 to {max} frames"
        );
        let mut out = vec![vec![[0.0; 2]; frames]; M::OUTPUTS];
        let (mut at, mut sizes) = (0, sizes.iter().cycle());
        while at < frames {
            let n = sizes.next().map_or(max, |n| *n).min(frames - at);
            self.block(inputs, at, n)?;
            for (port, out) in self.runner.outputs.iter().zip(&mut out) {
                for (i, y) in out[at..at + n].iter_mut().enumerate() {
                    *y = [port[0][i], port[1][i]];
                    // orb stops a module for this
                    if !y.iter().all(|y| y.abs() <= f64::from(f32::MAX)) {
                        let text = format!("the output of frame {} is {y:?}", at + i);
                        return Err(Error::new(text));
                    }
                }
            }
            at += n;
        }
        Ok(out)
    }

    fn block(&mut self, inputs: &[&[[f64; 2]]], at: usize, n: usize) -> Result<(), Error> {
        for (p, port) in self.runner.inputs.iter_mut().enumerate() {
            for (c, channel) in port.iter_mut().enumerate() {
                for (i, x) in channel.iter_mut().take(n).enumerate() {
                    let from = inputs.get(p).and_then(|input| input.get(at + i));
                    *x = from.map_or(0.0, |frame| frame[c]);
                }
            }
        }
        if self.changed != 0 {
            let values = &self.values;
            let value = |k: usize| values.get(k).copied().unwrap_or(0.0);
            self.runner.controls(value, self.changed);
            self.changed = 0;
        }
        self.runner.process(n, self.transport)?;
        if self.transport.playing {
            let step = self.transport.ticks_per_frame(self.sample_rate);
            self.transport.ticks += step * n as f64;
        }
        Ok(())
    }
}

/// Writes a 16-bit stereo WAV file at 44100 Hz, to listen to what [`Host::run`] gave.
pub fn write_wav(path: impl AsRef<Path>, audio: &[[f64; 2]]) -> io::Result<()> {
    let mut out = BufWriter::new(File::create(path)?);
    let bytes = u32::try_from(4 * audio.len())
        .ok()
        .filter(|n| *n <= u32::MAX - 36)
        .ok_or_else(|| io::Error::other("too long for a WAV file"))?;
    out.write_all(b"RIFF")?;
    out.write_all(&(36 + bytes).to_le_bytes())?;
    out.write_all(b"WAVEfmt ")?;
    out.write_all(&16u32.to_le_bytes())?;
    for half in [1u16, 2] {
        // PCM, two channels
        out.write_all(&half.to_le_bytes())?;
    }
    out.write_all(&44_100u32.to_le_bytes())?;
    out.write_all(&(4 * 44_100u32).to_le_bytes())?;
    for half in [4u16, 16] {
        // bytes of a frame, bits of a sample
        out.write_all(&half.to_le_bytes())?;
    }
    out.write_all(b"data")?;
    out.write_all(&bytes.to_le_bytes())?;
    for x in audio.iter().flatten() {
        let sample = (x * 32768.0).round().clamp(-32768.0, 32767.0) as i16;
        out.write_all(&sample.to_le_bytes())?;
    }
    out.flush()
}
