use crate::Error;
use crate::abi::Interface;

/// What a module gets when it is made.
#[derive(Clone, Copy, Debug)]
pub struct Init {
    /// In Hz. orb's rack runs at 44100.
    pub sample_rate: f64,
    /// The most frames [`Module::process`] will ever get. orb gives 32 today.
    pub max_block: usize,
}

/// A module of the Master Rack. [`orb_module!`](crate::orb_module) makes the types `Controls`,
/// `Changed` and `Io` that its functions take.
///
/// orb calls `new`, `reset`, `controls` with every control marked, and then `process` for each
/// block, with `controls` before it when a value changed. After another `reset` comes `controls`
/// with all of them again.
pub trait Module: Interface {
    /// Makes the module. **Take all the memory here**: later it cannot grow, and an allocation
    /// that does not fit any more stops the module.
    fn new(cx: &Init) -> Result<Self, Error>;

    /// Back to the state right after `new`: no tails, and phases at their start. There is time to
    /// clear about 2 MB; a [`DelayLine`](crate::DelayLine) clears without touching its memory.
    fn reset(&mut self);

    /// Some controls changed: work out here what depends on them. While a CV cable moves a control
    /// this comes before every block. The values are in `io.controls` too, so a module that has
    /// nothing to work out leaves this function out.
    fn controls(&mut self, c: &Self::Controls, changed: Self::Changed) {
        let _ = (c, changed);
    }

    /// Makes one block of sound, from 1 to [`Init::max_block`] frames. The size changes from call
    /// to call, and must not change the sound. Do not allocate here.
    fn process(&mut self, io: &mut Io<'_, Self>) -> Result<(), Error>;
}

/// Where the song is, at the first frame of a block.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Transport {
    /// Whether the song plays. While it does not, the position stays and the audio still runs.
    pub playing: bool,
    /// Beats per minute.
    pub tempo: f64,
    /// The position in ticks: 192 for each beat, 768 for each bar.
    pub ticks: f64,
}

impl Transport {
    /// How many ticks one frame lasts.
    pub fn ticks_per_frame(&self, sample_rate: f64) -> f64 {
        self.tempo * 192.0 / (60.0 * sample_rate)
    }
}

/// One channel of a port, and a stereo port: left, right.
pub(crate) type Port = [Vec<f64>; 2];

/// The audio, the controls and the meters of one block.
pub struct Io<'a, M: Interface> {
    /// The controls' values, with the CV cables in them.
    pub controls: M::Controls,
    /// The meters, to be set: `io.meters.level = 0.5`. A value stays until it is set again, also
    /// over a reset.
    pub meters: &'a mut M::Meters,
    pub transport: Transport,
    pub(crate) frames: usize,
    pub(crate) inputs: &'a [Port],
    pub(crate) outputs: &'a mut [Port],
}

impl<'a, M: Interface> Io<'a, M> {
    /// The frames of this block: the length of every slice of audio.
    pub fn frames(&self) -> usize {
        self.frames
    }

    /// The left and the right channel of an input, by its place in `module.toml`, from 0. An input
    /// without a cable is silent. An input that the manifest does not have is a compile error.
    pub fn input<const PORT: usize>(&self) -> [&'a [f64]; 2] {
        const { assert!(PORT < M::INPUTS, "module.toml has no such input") };
        let frames = self.frames;
        match self.inputs.get(PORT) {
            Some(port) => port.each_ref().map(|c| c.get(..frames).unwrap_or_default()),
            None => Default::default(),
        }
    }

    /// The left and the right channel of an output, silent until they are written. An output that
    /// the manifest does not have is a compile error. Read what else you need of `io` before this:
    /// the compiler refuses `io.controls` while the output is in use.
    pub fn output<const PORT: usize>(&mut self) -> [&mut [f64]; 2] {
        const { assert!(PORT < M::OUTPUTS, "module.toml has no such output") };
        channels(self.outputs.get_mut(PORT), self.frames)
    }

    /// Both outputs of a module that has two, to write them at the same time.
    pub fn outputs(&mut self) -> [[&mut [f64]; 2]; 2] {
        const { assert!(M::OUTPUTS == 2, "module.toml has one output") };
        let mut ports = self.outputs.iter_mut();
        [(); 2].map(|()| channels(ports.next(), self.frames))
    }
}

fn channels(port: Option<&mut Port>, frames: usize) -> [&mut [f64]; 2] {
    match port {
        Some(port) => port
            .each_mut()
            .map(|c| c.get_mut(..frames).unwrap_or_default()),
        None => Default::default(),
    }
}
