//! Third-party modules in the rack (task-250, docs/third_party_modules.md section 2): what a
//! module that the engine does not know at compile time looks like to it ([`ExtModule`]), the
//! slot that runs one ([`ExtSlot`]), its faults and the overload guard. Nothing here knows
//! WebAssembly: a host (`orb-modules`) implements the trait.
//!
//! **Off the audio thread** the host prepares an instance and its [`ExtSlot`], which owns every
//! buffer the audio thread will need, and sends it with the patch in a
//! [`RackUpdate`](super::RackUpdate). **On the audio thread** the rack swaps the boxes, runs
//! them, and hands back those that left ([`MasterRack::take_spent`](super::MasterRack)): it
//! never allocates, frees or locks.
//!
//! A slot is in one of these states:
//! - without an instance (a module that is missing, or not compiled yet): the main input goes to
//!   the main output, with no latency;
//! - out of the path (its ON switch is off): the instance is not called and adds no latency, and
//!   the main input, aligned with the others if there are several, goes to the main output;
//! - running;
//! - dry: in the path but not called, because a CV cable switched it off or because it stopped. The
//!   aligned main input goes to the main output at the module's own delay, so the rack's timeline
//!   does not move.

use super::modules::{Path, SILENCE, SliceCtx, StereoBuf};
use super::params::{ControlSpec, CvHold, ExtControl, ExtParam};
use super::patch::{MAX_INPUTS, MAX_MODULES, RunPlan};
use super::{COMP_LINE, RackCvPatch, SAMPLE_RATE, SWAP_FADE, duck_gain, fade_to};

/// The slots for third-party modules: one per movable place of the rack.
pub const EXT_SLOTS: usize = MAX_MODULES;
/// The most audio outputs of a third-party module (its inputs: [`MAX_INPUTS`]).
pub const MAX_EXT_OUTPUTS: usize = 2;
/// The most controls of a third-party module, its ON switch not counted.
pub const MAX_EXT_CONTROLS: usize = 64;
/// The most meters of a third-party module.
pub const MAX_EXT_METERS: usize = 8;
/// The most samples a third-party module may delay the audio.
pub const MAX_EXT_LATENCY: usize = 4096;

/// Which third-party module a slot holds: an index into the list of modules the application
/// loaded. The engine only compares it (the copies of one module have the same).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ExtId(pub u32);

/// What the patch needs to know of a third-party module: its audio ports and its latency,
/// always within the limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExtShape {
    module: ExtId,
    latency: u16,
    inputs: u8,
    outputs: u8,
}

impl ExtShape {
    /// `None` past a limit: 0 to [`MAX_INPUTS`] inputs, 1 to [`MAX_EXT_OUTPUTS`] outputs, 0 to
    /// [`MAX_EXT_LATENCY`] samples.
    pub fn new(module: ExtId, inputs: usize, outputs: usize, latency: usize) -> Option<Self> {
        let good = inputs <= MAX_INPUTS
            && (1..=MAX_EXT_OUTPUTS).contains(&outputs)
            && latency <= MAX_EXT_LATENCY;
        good.then_some(Self {
            module,
            latency: latency as u16,
            inputs: inputs as u8,
            outputs: outputs as u8,
        })
    }

    pub fn module(&self) -> ExtId {
        self.module
    }

    /// Its audio inputs; the first is the main one.
    pub fn inputs(&self) -> usize {
        self.inputs as usize
    }

    /// Its audio outputs; the first is the main one.
    pub fn outputs(&self) -> usize {
        self.outputs as usize
    }

    /// How late its output is, in samples.
    pub fn latency(&self) -> usize {
        self.latency as usize
    }
}

/// How a meter goes into [`ExtMeter::values`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtHold {
    /// The largest value of the rack's call.
    Max,
    /// The newest value.
    Last,
}

/// The description of a third-party module, from its manifest.
#[derive(Debug, Clone, PartialEq)]
pub struct ExtInfo {
    pub shape: ExtShape,
    /// Its controls, in the order of [`ExtSettings::controls`]; at most [`MAX_EXT_CONTROLS`].
    pub controls: Vec<ControlSpec>,
    /// Its meters, in the order of [`ExtIo::meters`]; at most [`MAX_EXT_METERS`].
    pub meters: Vec<ExtHold>,
}

/// The panel of one third-party module: what its slot's instance runs with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExtSettings {
    /// Its ON switch, which the module itself never sees.
    pub active: bool,
    /// Its controls in their own units, in the order of [`ExtInfo::controls`]; the rest is not
    /// read. The rack brings each value into its control's range ([`ControlSpec::snap`]).
    pub controls: [f64; MAX_EXT_CONTROLS],
}

impl ExtSettings {
    /// `values` for the first controls, 0 for the others (past [`MAX_EXT_CONTROLS`], ignored).
    pub fn new(active: bool, values: &[f64]) -> Self {
        let mut controls = [0.0; MAX_EXT_CONTROLS];
        for (to, &from) in controls.iter_mut().zip(values) {
            *to = from;
        }
        Self { active, controls }
    }
}

/// Where the song is at the first frame of a call.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExtTransport {
    pub playing: bool,
    /// Beats per minute.
    pub tempo: f64,
    /// The position in ticks: 192 per beat, 768 per bar.
    pub ticks: f64,
}

/// The audio of one [`ExtModule::process`].
pub struct ExtIo<'a> {
    /// The frames of the call, 1 to [`SLICE`](super::SLICE): only the first `frames` samples
    /// of each buffer count.
    pub frames: usize,
    /// One stereo buffer per input, in time with each other; silence without a cable.
    pub inputs: &'a [&'a StereoBuf],
    /// One stereo buffer per output, silent before the call.
    pub outputs: &'a mut [StereoBuf],
    /// One value per meter, as the last call left it.
    pub meters: &'a mut [f64],
    pub transport: ExtTransport,
}

/// A prepared instance of a third-party module: its memory reserved, its set-up done.
///
/// The rack calls it on the audio thread, in this order: `reset`, `controls` with every
/// control marked, then any number of `process` and `controls`; and so on again after each
/// `reset`. No method may allocate, free, lock or panic (the one allowance: a host may allocate
/// a few times in the call that fails). After an error or a guard stop the instance is not
/// called again.
///
/// An error is a number ([`ExtFault`]), so that it fits in the meters: a host that has a text
/// for it passes that to its user on its own way.
pub trait ExtModule: Send {
    /// Back to the start: no tails, phases at 0.
    fn reset(&mut self) -> Result<(), ExtFault>;
    /// New control values: `values` has one per control, in its unit and range, with the CV
    /// cables in it; bit `k` of `changed` is control `k`. At most once per [`ExtModule::process`].
    fn controls(&mut self, values: &[f64], changed: u64) -> Result<(), ExtFault>;
    fn process(&mut self, io: &mut ExtIo) -> Result<(), ExtFault>;
}

/// What a module did wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtFault {
    /// It broke off: a bad memory access, a division by zero, a full stack.
    Trap,
    /// Its budget of instructions for the call ran out.
    OutOfFuel,
    /// It returned this error.
    Returned(i32),
    /// It put out a sample that is not a finite 32-bit float: not a number, infinite, or beyond
    /// 3.4e38, which would overflow in a module after it. The rack finds this itself.
    NotFinite,
}

/// The largest sample a module may put out: MASTER OUT stores 32-bit floats.
const LOUDEST: f64 = f32::MAX as f64;

/// Why a module stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtReason {
    /// Its own fault: the same audio would stop it again.
    Fault(ExtFault),
    /// The overload guard took it out: the modules together needed more time than there was, and
    /// this one had used the most. It did nothing wrong, and an export plays it.
    Guard,
}

/// A stop: the reason, and where the song was, in ticks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExtStop {
    pub reason: ExtReason,
    pub ticks: f64,
}

/// What a slot does.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum ExtStatus {
    /// It has no instance: no module is in it, or the one that is passes the audio.
    #[default]
    Absent,
    /// Its instance runs, or would if it were on.
    Ready,
    /// Its instance stopped and passes the audio, until another one comes in for it.
    Stopped(ExtStop),
}

/// The meters of one slot ([`ModuleMeters::ext`](super::ModuleMeters::ext)).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ExtMeter {
    pub status: ExtStatus,
    /// The [`ExtSlot::number`] of the instance that all this is about; 0 without one.
    pub number: u32,
    /// The time its calls took, as a share of what the rack's last call lasts (1.0: all of it);
    /// `None` for a rack without a clock.
    pub load: Option<f32>,
    /// Its own meters over the last call, in the order of [`ExtInfo::meters`]; 0 while it does
    /// not run, and for a value that is not a number.
    pub values: [f32; MAX_EXT_METERS],
}

/// Nanoseconds from any fixed moment on: the clock of a rack that plays live
/// ([`MasterRack::set_clock`](super::MasterRack::set_clock)). It runs on the audio thread.
pub type RackClock = fn() -> u64;

/// The instances of the third-party slots, by slot: `ExtSlots::default()` has none.
pub type ExtSlots = [Option<Box<ExtSlot>>; EXT_SLOTS];

/// Why an [`ExtInfo`] cannot be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtInfoError {
    TooManyControls,
    TooManyMeters,
    /// This control's range is not valid ([`ControlSpec::is_valid`]).
    BadControl(usize),
}

impl std::fmt::Display for ExtInfoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ExtInfoError::TooManyControls => write!(f, "more than {MAX_EXT_CONTROLS} controls"),
            ExtInfoError::TooManyMeters => write!(f, "more than {MAX_EXT_METERS} meters"),
            ExtInfoError::BadControl(k) => write!(f, "control {k} has a range that is not valid"),
        }
    }
}

impl std::error::Error for ExtInfoError {}

/// Stereo samples kept on the heap to be read later. Reading before the first one gives
/// silence, so it starts over without being cleared.
struct Line {
    buf: Box<[[f64; 2]]>,
    pos: usize,
    filled: usize,
}

impl Line {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![[0.0; 2]; len].into_boxed_slice(),
            pos: 0,
            filled: 0,
        }
    }

    /// Forgets every sample.
    fn clear(&mut self) {
        self.filled = 0;
    }

    /// `x` as late as the line is long.
    fn delay(&mut self, x: [f64; 2]) -> [f64; 2] {
        let len = self.buf.len();
        let Some(at) = self.buf.get_mut(self.pos) else {
            return x; // a line of no length
        };
        let old = std::mem::replace(at, x);
        self.pos = (self.pos + 1) % len;
        if self.filled < len {
            self.filled += 1;
            return [0.0; 2];
        }
        old
    }

    fn push(&mut self, x: [f64; 2]) {
        self.pos = (self.pos + 1) % self.buf.len();
        self.buf[self.pos] = x;
        self.filled = (self.filled + 1).min(self.buf.len());
    }

    /// The sample `d` before the last one pushed.
    fn read(&self, d: usize) -> [f64; 2] {
        if d >= self.filled {
            return [0.0; 2];
        }
        self.buf[(self.pos + self.buf.len() - d) % self.buf.len()]
    }
}

/// One instance ready to run in a slot: the module, its compensation lines, its dry line and
/// its state. Made off the audio thread and handed over in a box.
pub struct ExtSlot {
    /// The application's own number for this instance, given back in [`ExtMeter::number`], so
    /// that it knows which of the instances it sent a meter is about. The engine does not read
    /// it. 0 until it is set.
    pub number: u32,
    module: Box<dyn ExtModule>,
    shape: ExtShape,
    specs: Box<[ControlSpec]>,
    holds: Box<[ExtHold]>,

    /// The panel's values, in range, and what the module runs with: the cables are in it.
    panel: ExtSettings,
    eff: ExtSettings,
    /// The controls and the ON switch that a cable drives, in this control block and, while its
    /// cables are being applied, in the next.
    cabled: Cabled,
    next: Cabled,
    /// The controls the module has not been told of.
    changed: u64,

    /// Whether the module runs: reset since it was last switched on, and in the path.
    running: bool,
    /// No sample went by since it came in or was reset with the rack.
    fresh: bool,
    /// While it comes back on: the samples it still needs to have its latency filled, and then
    /// how far the fade from the dry signal is ([`SWAP_FADE`]: all of it is the module).
    wait: usize,
    blend: usize,
    /// The samples left of the fade from `from`, where the outputs were when it stopped.
    step: usize,
    from: [[f64; 2]; MAX_EXT_OUTPUTS],
    last: [[f64; 2]; MAX_EXT_OUTPUTS],
    stop: Option<ExtStop>,

    /// A compensation line per input when there are several: they meet in time.
    lines: Vec<Line>,
    /// The aligned main input, as late as the module's output.
    dry_line: Line,
    /// The inputs of the slice out of their lines, and the dry signal.
    aligned: [StereoBuf; MAX_INPUTS],
    dry: StereoBuf,

    meters: [f64; MAX_EXT_METERS],
    /// The meters over the rack's call; whether the module ran in it, and for how long.
    held: [f64; MAX_EXT_METERS],
    called: bool,
    time_ns: u64,
}

#[derive(Debug, Clone, Copy, Default)]
struct Cabled {
    controls: u64,
    active: bool,
}

impl std::fmt::Debug for ExtSlot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExtSlot")
            .field("shape", &self.shape)
            .field("running", &self.running)
            .field("stop", &self.stop)
            .finish_non_exhaustive()
    }
}

impl ExtSlot {
    /// A slot for `module`, an instance of the module `info` describes. It allocates: never on
    /// the audio thread.
    pub fn new(info: &ExtInfo, module: Box<dyn ExtModule>) -> Result<Box<Self>, ExtInfoError> {
        if info.controls.len() > MAX_EXT_CONTROLS {
            return Err(ExtInfoError::TooManyControls);
        }
        if info.meters.len() > MAX_EXT_METERS {
            return Err(ExtInfoError::TooManyMeters);
        }
        if let Some(k) = info.controls.iter().position(|c| !c.is_valid()) {
            return Err(ExtInfoError::BadControl(k));
        }
        let shape = info.shape;
        let mut panel = ExtSettings::new(false, &[]);
        for (v, spec) in panel.controls.iter_mut().zip(&info.controls) {
            *v = spec.snap(0.0);
        }
        let lines = match shape.inputs() {
            0 | 1 => 0,
            n => n,
        };
        Ok(Box::new(Self {
            number: 0,
            module,
            shape,
            specs: info.controls.clone().into_boxed_slice(),
            holds: info.meters.clone().into_boxed_slice(),
            panel,
            eff: panel,
            cabled: Cabled::default(),
            next: Cabled::default(),
            changed: 0,
            running: false,
            fresh: true,
            wait: 0,
            blend: SWAP_FADE,
            step: 0,
            from: [[0.0; 2]; MAX_EXT_OUTPUTS],
            last: [[0.0; 2]; MAX_EXT_OUTPUTS],
            stop: None,
            lines: (0..lines).map(|_| Line::new(COMP_LINE)).collect(),
            dry_line: Line::new(shape.latency()),
            aligned: [SILENCE; MAX_INPUTS],
            dry: SILENCE,
            meters: [0.0; MAX_EXT_METERS],
            held: [0.0; MAX_EXT_METERS],
            called: false,
            time_ns: 0,
        }))
    }

    pub fn shape(&self) -> ExtShape {
        self.shape
    }

    /// As it came in: the next slice resets the module. One that stopped stays stopped.
    fn restart(&mut self) {
        self.running = false;
        self.fresh = true;
        self.step = 0;
        self.dry_line.clear();
        for line in &mut self.lines {
            line.clear();
        }
    }

    /// Takes the panel. What a cable drives keeps its value until the next control block.
    fn take_panel(&mut self, panel: &ExtSettings) {
        self.panel.active = panel.active;
        if !self.cabled.active {
            self.eff.active = panel.active;
        }
        for k in 0..self.specs.len() {
            let v = self.specs[k].snap(panel.controls[k]);
            self.panel.controls[k] = v;
            if self.cabled.controls & (1 << k) == 0 {
                self.set(k, v);
            }
        }
    }

    fn set(&mut self, k: usize, v: f64) {
        if self.eff.controls[k] != v {
            self.eff.controls[k] = v;
            self.changed |= 1 << k;
        }
    }

    /// The control's value with a cable's signal, for this control block; its position on the
    /// control's curve, or `None` if the module has no such control.
    fn apply_cv(&mut self, c: ExtControl, cv: f64, trim: f64, hold: &mut CvHold) -> Option<f64> {
        match c {
            ExtControl::Active => {
                let knob = f64::from(u8::from(self.panel.active));
                let v = ControlSpec::SWITCH.apply_cv(knob, cv, trim, hold);
                self.eff.active = v >= 0.5;
                self.next.active = true;
                Some(v)
            }
            ExtControl::Nth(k) => {
                let k = k as usize;
                let spec = *self.specs.get(k)?;
                let v = spec.apply_cv(self.panel.controls[k], cv, trim, hold);
                self.set(k, v);
                self.next.controls |= 1 << k;
                Some(spec.to_norm(v))
            }
        }
    }

    /// The end of a control block's cables: a control that lost its cable is the panel's again.
    fn end_cables(&mut self) {
        let was = std::mem::replace(&mut self.cabled, self.next);
        self.next = Cabled::default();
        if was.active && !self.cabled.active {
            self.eff.active = self.panel.active;
        }
        let mut freed = was.controls & !self.cabled.controls;
        while freed != 0 {
            let k = freed.trailing_zeros() as usize;
            freed &= freed - 1;
            self.set(k, self.panel.controls[k]);
        }
    }

    /// The slice's inputs in time with each other, and the dry signal.
    fn take_inputs(&mut self, ctx: &SliceCtx, ins: &[&StereoBuf; MAX_INPUTS]) {
        let [old, new] = ctx.in_delay;
        for (c, line) in self.lines.iter_mut().enumerate() {
            let [l, r] = ins[c];
            for (i, (&l, &r)) in l.iter().zip(r).enumerate().take(ctx.n) {
                line.push([l, r]);
                let mut x = line.read(new[c]);
                if old[c] != new[c] {
                    let was = line.read(old[c]);
                    x = [0, 1].map(|side| fade_to(was[side], x[side], ctx.share[i]));
                }
                [self.aligned[c][0][i], self.aligned[c][1][i]] = x;
            }
        }
        for i in 0..ctx.n {
            let main = self.main(ins);
            let x = [main[0][i], main[1][i]];
            [self.dry[0][i], self.dry[1][i]] = self.dry_line.delay(x);
        }
    }

    /// The main input, in time with the others.
    fn main<'a>(&'a self, ins: &[&'a StereoBuf; MAX_INPUTS]) -> &'a StereoBuf {
        if self.lines.is_empty() {
            ins[0]
        } else {
            &self.aligned[0]
        }
    }

    /// The module as new after its reset. One that comes back while the audio plays has its
    /// latency to fill first: until then the dry signal goes on.
    fn start(&mut self) {
        self.running = true;
        self.changed = u64::MAX;
        (self.wait, self.blend) = if self.fresh {
            (0, SWAP_FADE)
        } else {
            (self.shape.latency(), 0)
        };
        self.meters = [0.0; MAX_EXT_METERS];
    }

    /// The module stops running: the outputs go from where they are to the dry signal.
    fn leave(&mut self, path: Path) {
        self.running = false;
        if path != Path::Out && !self.fresh {
            self.step = SWAP_FADE;
            self.from = self.last;
        }
    }

    fn tell_controls(&mut self) -> Result<(), ExtFault> {
        let n = self.specs.len();
        let all = if n == 64 { u64::MAX } else { (1 << n) - 1 };
        let changed = std::mem::take(&mut self.changed) & all;
        self.module.controls(&self.eff.controls[..n], changed)
    }

    /// Runs the module over `n` frames. Its output is checked: a sample that is not finite is a
    /// fault, and a denormal is 0, so the filters after it do not get slow.
    fn process(
        &mut self,
        n: usize,
        ins: &[&StereoBuf; MAX_INPUTS],
        outs: &mut [StereoBuf],
        transport: ExtTransport,
    ) -> Result<(), ExtFault> {
        let mine = if self.lines.is_empty() {
            *ins
        } else {
            self.aligned.each_ref()
        };
        for ch in outs.iter_mut().flatten() {
            ch[..n].fill(0.0);
        }
        self.module.process(&mut ExtIo {
            frames: n,
            inputs: &mine[..self.shape.inputs()],
            outputs: outs,
            meters: &mut self.meters[..self.holds.len()],
            transport,
        })?;
        for x in outs.iter_mut().flatten().flat_map(|ch| &mut ch[..n]) {
            // (NaN is not within the range either)
            if !(-LOUDEST..=LOUDEST).contains(x) {
                return Err(ExtFault::NotFinite);
            }
            if x.is_subnormal() {
                *x = 0.0;
            }
        }
        for ((held, &v), hold) in self.held.iter_mut().zip(&self.meters).zip(&*self.holds) {
            let v = if v.is_nan() { 0.0 } else { v };
            let v = v.clamp(-LOUDEST, LOUDEST);
            *held = match hold {
                ExtHold::Max if self.called => held.max(v),
                _ => v,
            };
        }
        self.called = true;
        Ok(())
    }

    /// The outputs of the slice: `outs` holds the module's if it `ran`.
    fn finish(
        &mut self,
        ctx: &SliceCtx,
        ran: bool,
        ins: &[&StereoBuf; MAX_INPUTS],
        outs: &mut [StereoBuf],
    ) {
        let n = ctx.n;
        // the main output's dry signal is the aligned main input; the others' is silence
        if !ran {
            for (o, out) in outs.iter_mut().enumerate() {
                let dry = if o == 0 { &self.dry } else { &SILENCE };
                for (out, dry) in out.iter_mut().zip(dry) {
                    out[..n].copy_from_slice(&dry[..n]);
                }
            }
        } else if self.wait > 0 || self.blend < SWAP_FADE {
            for i in 0..n {
                let share = if self.wait > 0 {
                    self.wait -= 1;
                    0.0
                } else if self.blend < SWAP_FADE {
                    self.blend += 1;
                    1.0 - duck_gain(true, self.blend - 1)
                } else {
                    break;
                };
                for (o, out) in outs.iter_mut().enumerate() {
                    for (out, dry) in out.iter_mut().zip(&self.dry) {
                        let dry = if o == 0 { dry[i] } else { 0.0 };
                        out[i] = fade_to(dry, out[i], share);
                    }
                }
            }
        }
        for i in 0..n.min(self.step) {
            let g = duck_gain(true, SWAP_FADE - self.step + i);
            for (out, from) in outs.iter_mut().zip(self.from) {
                for (out, from) in out.iter_mut().zip(from) {
                    out[i] = from * g + out[i] * (1.0 - g);
                }
            }
        }
        self.step = self.step.saturating_sub(n);
        for (last, out) in self.last.iter_mut().zip(&*outs) {
            *last = [out[0][n - 1], out[1][n - 1]];
        }
        for (o, out) in outs.iter_mut().enumerate() {
            let through = if o == 0 { self.main(ins) } else { &SILENCE };
            ctx.cross_path(through, out);
        }
        self.fresh = false;
    }

    fn status(&self) -> ExtStatus {
        self.stop.map_or(ExtStatus::Ready, ExtStatus::Stopped)
    }
}

/// The most nanoseconds one call counts: a computer that slept is not a slow module.
const GUARD_CAP: u64 = 100_000_000;
/// The debt above which a module is stopped.
const GUARD_LIMIT: u64 = 200_000_000;

/// The overload guard (docs/third_party_modules.md 2.3): the time the third-party calls took and
/// the audio has not paid yet, in whole nanoseconds, for the rack and by slot.
#[derive(Debug, Clone, Default)]
struct Guard {
    debt: u64,
    used: [u64; EXT_SLOTS],
}

impl Guard {
    /// One call of slot `m` took `t`: over the limit, the slot to stop, and everything starts
    /// again at 0.
    fn add(&mut self, m: usize, t: u64) -> Option<usize> {
        let t = t.min(GUARD_CAP);
        self.debt += t;
        self.used[m] += t;
        if self.debt <= GUARD_LIMIT {
            return None;
        }
        let mut w = 0;
        for (i, &used) in self.used.iter().enumerate() {
            if used > self.used[w] {
                w = i;
            }
        }
        *self = Self::default();
        Some(w)
    }

    /// A slice of `n` samples pays its duration.
    fn end_of_slice(&mut self, n: usize) {
        self.pay(n as u64 * 1_000_000_000 / SAMPLE_RATE as u64);
    }

    /// Slot `m` stopped by itself or lost its module.
    fn forget(&mut self, m: usize) {
        let used = std::mem::take(&mut self.used[m]);
        self.pay(used);
    }

    fn pay(&mut self, t: u64) {
        self.debt = self.debt.saturating_sub(t);
        if self.debt == 0 {
            self.used = [0; EXT_SLOTS];
        }
    }
}

/// Of the slots, a bit each: those with an instance, and of them those in the signal path.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct ExtPaths {
    pub present: u32,
    pub in_path: u32,
}

/// The third-party part of a rack: the instances by slot, the guard and its clock.
#[derive(Debug, Default)]
pub(super) struct ExtRack {
    slots: ExtSlots,
    guard: Guard,
    clock: Option<RackClock>,
}

/// The tests clone a rack. An instance cannot be cloned, so the copy has none: its third-party
/// modules pass the audio, as missing ones do. A silent difference like that is not for the
/// public API, where [`MasterRack`](super::MasterRack) is not `Clone`.
#[cfg(test)]
impl Clone for ExtRack {
    fn clone(&self) -> Self {
        Self {
            slots: ExtSlots::default(),
            guard: Guard::default(),
            clock: self.clock,
        }
    }
}

impl ExtRack {
    pub fn set_clock(&mut self, clock: Option<RackClock>) {
        self.clock = clock;
        self.guard = Guard::default();
    }

    fn all(&mut self) -> impl Iterator<Item = &mut ExtSlot> {
        self.slots.iter_mut().flatten().map(|s| &mut **s)
    }

    /// The instances `bring` has come in, and those whose module `plan` no longer has go out,
    /// both by swapping the boxes. `bring` holds only instances of the plan's modules
    /// ([`RackUpdate`](super::RackUpdate) checks it).
    pub fn swap(&mut self, plan: &RunPlan, bring: &mut ExtSlots) {
        for (i, (here, bring)) in self.slots.iter_mut().zip(bring).enumerate() {
            let fits = |s: &Option<Box<ExtSlot>>| {
                s.as_ref()
                    .is_some_and(|s| plan.ext(i as u8) == Some(s.shape))
            };
            if fits(bring) || !fits(here) {
                std::mem::swap(here, bring);
                self.guard.forget(i);
                if let Some(s) = here {
                    s.restart();
                }
            }
        }
    }

    /// Every module starts over with its next slice; those that stopped stay so.
    pub fn restart(&mut self) {
        self.guard = Guard::default();
        for s in self.all() {
            s.restart();
        }
    }

    /// Takes the panels, by slot. A slot without one is off.
    pub fn take_panels(&mut self, panels: &[Option<ExtSettings>; EXT_SLOTS]) {
        for (s, panel) in self.slots.iter_mut().zip(panels) {
            if let Some(s) = s {
                let off = ExtSettings {
                    active: false,
                    ..s.panel
                };
                s.take_panel(panel.as_ref().unwrap_or(&off));
            }
        }
    }

    /// One cable of a control block ([`ExtSlot::apply_cv`]).
    pub fn apply_cv(&mut self, to: ExtParam, cv: f64, trim: f64, hold: &mut CvHold) -> Option<f64> {
        let s = self.slots.get_mut(to.slot as usize)?.as_mut()?;
        s.apply_cv(to.control, cv, trim, hold)
    }

    /// The end of a control block's cables, or no cable at all.
    pub fn end_cables(&mut self) {
        for s in self.all() {
            s.end_cables();
        }
    }

    /// Where the slots are with the panels and the cables `cv`: in the path while on, or while a
    /// cable drives the ON switch.
    pub fn paths(&self, panels: &[Option<ExtSettings>; EXT_SLOTS], cv: &RackCvPatch) -> ExtPaths {
        let mut p = ExtPaths::default();
        for (i, (s, panel)) in self.slots.iter().zip(panels).enumerate() {
            if s.is_some() {
                p.present |= 1 << i;
                p.in_path |= u32::from(panel.is_some_and(|p| p.active)) << i;
            }
        }
        if p.present != 0 {
            for to in cv.cables().filter_map(|c| c.to.ext()) {
                if to.control == ExtControl::Active {
                    p.in_path |= p.present & 1u32.checked_shl(to.slot.into()).unwrap_or(0);
                }
            }
        }
        p
    }

    /// One call into the module of slot `i`, timed. False if it failed, and the module is
    /// stopped; the guard may stop it or another one after a call that did not.
    fn call(
        &mut self,
        i: usize,
        ticks: f64,
        mut f: impl FnMut(&mut ExtSlot) -> Result<(), ExtFault>,
    ) -> bool {
        let Some(s) = &mut self.slots[i] else {
            return false;
        };
        let begin = self.clock.map(|c| c());
        let result = f(s);
        let time = self.clock.zip(begin).map(|(c, t)| c().saturating_sub(t));
        s.time_ns = s.time_ns.saturating_add(time.unwrap_or(0));
        if let Err(fault) = result {
            let reason = ExtReason::Fault(fault);
            s.stop = Some(ExtStop { reason, ticks });
            self.guard.forget(i);
            return false;
        }
        if let Some(w) = time.and_then(|t| self.guard.add(i, t))
            && let Some(s) = &mut self.slots[w]
        {
            let reason = ExtReason::Guard;
            s.stop = Some(ExtStop { reason, ticks });
        }
        true
    }

    /// Whether the module of slot `i` can be called.
    fn is_live(&self, i: usize) -> bool {
        self.slots[i].as_ref().is_some_and(|s| s.stop.is_none())
    }

    /// One slice of slot `i` from its inputs `ins` (silence without a cable) into its outputs
    /// `outs`, one per port.
    pub fn run(
        &mut self,
        i: usize,
        ctx: &SliceCtx,
        ins: &[&StereoBuf; MAX_INPUTS],
        outs: &mut [StereoBuf],
        transport: ExtTransport,
    ) {
        let n = ctx.n;
        let ticks = transport.ticks;
        let Some(s) = &mut self.slots[i] else {
            for (o, out) in outs.iter_mut().enumerate() {
                let from = if o == 0 { ins[0] } else { &SILENCE };
                for (out, from) in out.iter_mut().zip(from) {
                    out[..n].copy_from_slice(&from[..n]);
                }
            }
            return;
        };
        if n == 0 {
            return;
        }
        s.take_inputs(ctx, ins);
        // switched off by hand it runs on while the rack crosses to the timeline without it
        let on = s.stop.is_none()
            && match ctx.path {
                Path::Out => false,
                Path::Leaving => s.eff.active || s.running,
                Path::In | Path::Entering => s.eff.active,
            };
        if s.running && !on {
            s.leave(ctx.path);
        }
        if on {
            if !s.running && self.call(i, ticks, |s| s.module.reset()) {
                self.slots[i].as_mut().into_iter().for_each(|s| s.start());
            }
            if self.is_live(i) && self.slots[i].as_ref().is_some_and(|s| s.changed != 0) {
                self.call(i, ticks, ExtSlot::tell_controls);
            }
        }
        let ran =
            on && self.is_live(i) && self.call(i, ticks, |s| s.process(n, ins, outs, transport));
        if let Some(s) = &mut self.slots[i] {
            if s.running && !ran {
                s.leave(ctx.path);
            }
            s.finish(ctx, ran, ins, outs);
        }
    }

    /// Called at the end of a slice of `n` samples, after its last module.
    pub fn end_of_slice(&mut self, n: usize) {
        if self.guard.debt > 0 {
            self.guard.end_of_slice(n);
        }
    }

    /// What each slot does now, without its meters.
    pub fn show_status(&self, to: &mut [ExtMeter; EXT_SLOTS]) {
        for (to, s) in to.iter_mut().zip(&self.slots) {
            match s {
                Some(s) => (to.status, to.number) = (s.status(), s.number),
                None if to.status != ExtStatus::Absent => *to = ExtMeter::default(),
                None => {}
            }
        }
    }

    /// The meters of a call of `n` samples.
    pub fn show_meters(&mut self, n: usize, to: &mut [ExtMeter; EXT_SLOTS]) {
        self.show_status(to);
        let clock = self.clock.is_some();
        for (to, s) in to.iter_mut().zip(&mut self.slots) {
            let Some(s) = s else { continue };
            let time = std::mem::take(&mut s.time_ns) as f64;
            let lasts = n.max(1) as f64 / SAMPLE_RATE * 1e9;
            to.load = clock.then_some((time / lasts) as f32);
            to.values = if std::mem::take(&mut s.called) {
                s.held.map(|v| v as f32)
            } else {
                [0.0; MAX_EXT_METERS]
            };
        }
    }
}

#[cfg(test)]
mod tests;
