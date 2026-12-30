//! ABI 1.0 (`docs/third_party_modules.md`, section 3) over a [`Module`]. [`orb_module!`] writes
//! what uses this; a module does not.
//!
//! [`orb_module!`]: crate::orb_module

use std::cell::{Cell, RefCell};
use std::fmt::Write;
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering::Relaxed};

use crate::module::Port;
use crate::{Error, Init, Io, Module, Transport};

/// What `orb_abi` returns: 1.0.
pub const ABI: i32 = 0x0001_0000;
/// The results of `orb_init` and `orb_process` (3.5).
pub const OK: i32 = 0;
pub const E_SAMPLE_RATE: i32 = -1;
pub const E_BLOCK: i32 = -2;
pub const E_MEMORY: i32 = -3;
pub const E_INTERNAL: i32 = -4;
/// The bytes of the text for errors, its zero included.
pub const MESSAGE_BYTES: usize = 256;
/// The largest `max_block` orb may ask for.
pub const MAX_BLOCK: usize = 4096;

/// What [`orb_module!`](crate::orb_module) says of a module.
#[diagnostic::on_unimplemented(
    message = "`{Self}` has no manifest",
    note = "add `orb_module!({Self}, \"module.toml\");` to the file; if it is there, first mend \
            what another error says of module.toml"
)]
pub trait Interface: Sized + 'static {
    type Controls: ControlSet;
    type Changed: From<u64>;
    type Meters: MeterSet;
    const INPUTS: usize;
    const OUTPUTS: usize;
    const CONTROLS: &'static [ControlInfo];
    const METERS: &'static [&'static str];
}

/// The generated `Controls`.
pub trait ControlSet: Copy + Default {
    /// Each field from the value of the control with that number.
    fn read(value: impl Fn(usize) -> f64) -> Self;
}

/// The generated `Meters`.
pub trait MeterSet: Copy + Default {
    fn write(&self, put: impl FnMut(usize, f64));
}

/// A control as [`test::Host`](crate::test::Host) needs it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ControlInfo {
    pub key: &'static str,
    pub default: f64,
    pub min: f64,
    pub max: f64,
    /// A switch or a stepped control.
    pub whole: bool,
}

/// The structure `orb_layout` points to (3.3). Every pointer is an offset into the memory.
#[repr(C)]
#[derive(Debug)]
pub struct Layout {
    pub size: AtomicU32,
    pub audio_in: AtomicU32,
    pub audio_out: AtomicU32,
    pub controls: AtomicU32,
    pub meters: AtomicU32,
    pub transport: AtomicU32,
    pub message: AtomicU32,
    pub reserved: [AtomicU32; 5],
}

/// The transport as orb writes it (3.3).
#[repr(C)]
#[derive(Debug, Default)]
pub struct TransportCells {
    /// Bit 0: the song plays.
    pub flags: Cell<u32>,
    pub reserved0: Cell<u32>,
    pub tempo: Cell<f64>,
    pub ticks: Cell<f64>,
    pub reserved1: Cell<f64>,
}

// Both are atomics so that they can be shared without unsafe code: the panic hook writes the text
// while the module is in use. In WebAssembly without threads they cost nothing.
static LAYOUT: Layout = Layout {
    size: AtomicU32::new(size_of::<Layout>() as u32),
    audio_in: AtomicU32::new(0),
    audio_out: AtomicU32::new(0),
    controls: AtomicU32::new(0),
    meters: AtomicU32::new(0),
    transport: AtomicU32::new(0),
    message: AtomicU32::new(0),
    reserved: [const { AtomicU32::new(0) }; 5],
};
static MESSAGE: [AtomicU8; MESSAGE_BYTES] = [const { AtomicU8::new(0) }; MESSAGE_BYTES];

/// The address of what orb reads and writes. In WebAssembly it is the offset into the memory.
fn address<T: ?Sized>(shared: *const T) -> u32 {
    shared.cast::<()>().expose_provenance() as u32
}

/// `orb_layout`.
pub fn layout() -> i32 {
    // Here and not in `init`, so that the text can be read whatever `init` did.
    LAYOUT.message.store(address(&MESSAGE), Relaxed);
    address(&LAYOUT) as i32
}

/// Writes the text for orb: what fits, in whole characters, with a zero after it.
struct Message(usize);

impl Write for Message {
    fn write_str(&mut self, text: &str) -> std::fmt::Result {
        for c in text.chars() {
            if self.0 + c.len_utf8() >= MESSAGE_BYTES {
                return Err(std::fmt::Error);
            }
            for byte in c.encode_utf8(&mut [0; 4]).bytes() {
                if let Some(to) = MESSAGE.get(self.0) {
                    to.store(byte, Relaxed);
                }
                self.0 += 1;
            }
        }
        Ok(())
    }
}

impl Drop for Message {
    fn drop(&mut self) {
        if let Some(end) = MESSAGE.get(self.0) {
            end.store(0, Relaxed);
        }
    }
}

/// The number of an error for orb, with its text left in `message`.
fn failed(e: &Error) -> i32 {
    // An error here is a text that was cut.
    let _ = Message(0).write_str(e.message());
    e.code()
}

/// A panic stops the module with a trap, which has no text. This leaves the panic's where orb
/// looks for one.
#[cfg(target_family = "wasm")]
fn tell_panics() {
    std::panic::set_hook(Box::new(|info| {
        let mut message = Message(0);
        if let Some(at) = info.location() {
            let _ = write!(message, "{}:{}: ", at.file(), at.line());
        }
        let _ = message.write_str(info.payload_as_str().unwrap_or("a panic"));
    }));
}

/// Natively, in tests, a panic is the test's.
#[cfg(not(target_family = "wasm"))]
fn tell_panics() {}

/// `n` zeros, or the error orb knows.
fn zeros<T: Default>(n: usize) -> Result<Vec<T>, Error> {
    let mut v = Vec::new();
    v.try_reserve_exact(n).map_err(|_| Error::MEMORY)?;
    v.extend((0..n).map(|_| T::default()));
    Ok(v)
}

/// A module and what one block of it needs, without the ABI: orb's side and the tests' use it.
pub(crate) struct Runner<M: Module> {
    module: M,
    controls: M::Controls,
    pub(crate) meters: M::Meters,
    pub(crate) inputs: Vec<Port>,
    pub(crate) outputs: Vec<Port>,
    pub(crate) max_block: usize,
}

impl<M: Module> Runner<M> {
    pub(crate) fn new(sample_rate: f64, max_block: usize) -> Result<Self, Error> {
        if !(sample_rate.is_finite() && sample_rate > 0.0) {
            return Err(Error::SAMPLE_RATE);
        }
        if !(1..=MAX_BLOCK).contains(&max_block) {
            return Err(Error::BLOCK);
        }
        let ports = |n: usize| {
            let mut ports = Vec::new();
            for _ in 0..n {
                ports.push([zeros(max_block)?, zeros(max_block)?]);
            }
            Ok::<_, Error>(ports)
        };
        Ok(Self {
            inputs: ports(M::INPUTS)?,
            outputs: ports(M::OUTPUTS)?,
            module: M::new(&Init {
                sample_rate,
                max_block,
            })?,
            controls: M::Controls::default(),
            meters: M::Meters::default(),
            max_block,
        })
    }

    /// The meters stay as they are until the module sets them again.
    pub(crate) fn reset(&mut self) {
        self.module.reset();
    }

    pub(crate) fn controls(&mut self, value: impl Fn(usize) -> f64, changed: u64) {
        self.controls = M::Controls::read(value);
        self.module.controls(&self.controls, changed.into());
    }

    /// One block of the first `frames` frames of the buffers.
    pub(crate) fn process(&mut self, frames: usize, transport: Transport) -> Result<(), Error> {
        let frames = frames.min(self.max_block);
        for channel in self.outputs.iter_mut().flatten() {
            channel.iter_mut().take(frames).for_each(|y| *y = 0.0);
        }
        self.module.process(&mut Io {
            controls: self.controls,
            meters: &mut self.meters,
            transport,
            frames,
            inputs: &self.inputs,
            outputs: &mut self.outputs,
        })
    }
}

/// A module as orb calls it. One lives in a `thread_local!` of the module's crate.
pub struct Instance<M: Module>(RefCell<Option<Shared<M>>>);

/// The module with the buffers orb writes and reads between the calls. They are cells, whose
/// content may change while the module holds them.
struct Shared<M: Module> {
    runner: Runner<M>,
    audio_in: Vec<Cell<f64>>,
    audio_out: Vec<Cell<f64>>,
    controls: Vec<Cell<f64>>,
    meters: Vec<Cell<f64>>,
    transport: Box<TransportCells>,
}

impl<M: Module> Shared<M> {
    fn new(sample_rate: f64, max_block: usize) -> Result<Self, Error> {
        let runner = Runner::new(sample_rate, max_block)?;
        let shared = Self {
            runner,
            audio_in: zeros(2 * max_block * M::INPUTS)?,
            audio_out: zeros(2 * max_block * M::OUTPUTS)?,
            controls: zeros(M::CONTROLS.len())?,
            meters: zeros(M::METERS.len())?,
            transport: Box::default(),
        };
        // What the module does not have is at 0.
        let place = |cells: &[Cell<f64>]| if cells.is_empty() { 0 } else { address(cells) };
        LAYOUT.audio_in.store(place(&shared.audio_in), Relaxed);
        LAYOUT.audio_out.store(place(&shared.audio_out), Relaxed);
        LAYOUT.controls.store(place(&shared.controls), Relaxed);
        LAYOUT.meters.store(place(&shared.meters), Relaxed);
        let transport: *const TransportCells = &*shared.transport;
        LAYOUT.transport.store(address(transport), Relaxed);
        Ok(shared)
    }

    fn process(&mut self, frames: i32) -> Result<(), Error> {
        let max = self.runner.max_block;
        let frames = usize::try_from(frames).unwrap_or(0).min(max);
        // The channels are one after the other, `max` samples each.
        let inputs = self.runner.inputs.iter_mut().flatten();
        for (c, channel) in inputs.enumerate() {
            let from = self.audio_in.get(c * max..).unwrap_or_default();
            for (to, x) in channel.iter_mut().zip(from).take(frames) {
                *to = x.get();
            }
        }
        let t = &self.transport;
        let transport = Transport {
            playing: t.flags.get() & 1 != 0,
            tempo: t.tempo.get(),
            ticks: t.ticks.get(),
        };
        self.runner.process(frames, transport)?;
        for (c, channel) in self.runner.outputs.iter().flatten().enumerate() {
            let to = self.audio_out.get(c * max..).unwrap_or_default();
            for (to, x) in to.iter().zip(channel).take(frames) {
                to.set(*x);
            }
        }
        self.runner.meters.write(|k, value| {
            if let Some(to) = self.meters.get(k) {
                to.set(value);
            }
        });
        Ok(())
    }
}

impl<M: Module> Instance<M> {
    #[allow(clippy::new_without_default)] // for a `const` only
    pub const fn new() -> Self {
        Self(RefCell::new(None))
    }

    /// `orb_init`.
    pub fn init(&self, sample_rate: f64, max_block: i32) -> i32 {
        tell_panics();
        // Below 0 is no size at all, as 0 is.
        let made = Shared::new(sample_rate, usize::try_from(max_block).unwrap_or(0));
        let (shared, result) = match made {
            Ok(shared) => (Some(shared), OK),
            Err(e) => (None, failed(&e)),
        };
        if let Ok(mut place) = self.0.try_borrow_mut() {
            *place = shared;
        }
        result
    }

    /// `f` on the module. orb never calls before `orb_init`, nor two functions at once.
    fn with<R>(&self, f: impl FnOnce(&mut Shared<M>) -> R) -> Option<R> {
        self.0.try_borrow_mut().ok()?.as_mut().map(f)
    }

    /// `orb_reset`.
    pub fn reset(&self) {
        self.with(|s| s.runner.reset());
    }

    /// `orb_controls`.
    pub fn controls(&self, changed: i64) {
        self.with(|s| {
            let value = |k: usize| s.controls.get(k).map_or(0.0, Cell::get);
            s.runner.controls(value, changed as u64);
        });
    }

    /// `orb_process`.
    pub fn process(&self, frames: i32) -> i32 {
        match self.with(|s| s.process(frames)) {
            Some(Ok(())) => OK,
            Some(Err(e)) => failed(&e),
            None => E_INTERNAL,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text() -> String {
        let bytes = MESSAGE.iter().map(|b| b.load(Relaxed));
        String::from_utf8(bytes.take_while(|b| *b != 0).collect()).unwrap()
    }

    /// One test, because the text is one for the whole program.
    #[test]
    fn the_text_is_whole_characters_with_a_zero() {
        assert_eq!(failed(&Error::with_code(-100, "é".repeat(200))), -100);
        assert_eq!(text(), "é".repeat(127));
        assert_eq!(failed(&Error::new("x".repeat(300))), E_INTERNAL);
        assert_eq!(text(), "x".repeat(255));
        assert_eq!(failed(&Error::MEMORY), E_MEMORY);
        assert_eq!(text(), "");
    }
}
