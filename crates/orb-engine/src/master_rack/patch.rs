//! The patch of the modular Master Rack (task-204, docs/modular_rack.md sections 3, 4 and 6.2):
//! which modules are in the rack and in which order ([`RackPatch`]), the audio cables between
//! their ports, the auto-route rules of insert, move and remove, and the run plan compiled from
//! a patch off the audio thread ([`RunPlan`]).
//!
//! A patch, a plan and the settings ([`RackSettings`]) are fixed arrays and `Copy`. They travel
//! to the audio thread in a box ([`RackUpdate`]), with the instances of the third-party modules
//! that come in; the box comes back with those that left.

use super::MasterRackSettings;
use super::ext::{
    EXT_SLOTS, ExtId, ExtSettings, ExtShape, ExtSlots, MAX_EXT_LATENCY, MAX_EXT_OUTPUTS,
};
use super::lfo::{CvPatch, PatchError, RackCvPatch};
use super::params::{CvTarget, Unit};

/// Copies of one movable kind (task-201).
pub const MAX_COPIES: usize = 4;
/// Movable modules in the rack, in total (task-201). The fixed ones do not count.
pub const MAX_MODULES: usize = 24;
/// Audio inputs of one module: the mixer's four.
pub const MAX_INPUTS: usize = 4;
/// Audio outputs of one module: MASTER IN's `mix`, `key808` and `key909`.
pub const MAX_OUTPUTS: usize = 3;
/// The nodes of the built-in kinds: one per kind and instance (a fixed kind uses instance 0
/// only).
const BUILT_IN_NODES: usize = ModuleKind::COUNT * MAX_COPIES;
/// The graph's nodes: the built-in kinds', then the third-party slots.
pub const NODES: usize = BUILT_IN_NODES + EXT_SLOTS;
/// The steps of a plan: the movables with audio, MASTER IN and MASTER OUT (METERS reads MASTER
/// OUT's input).
pub const MAX_STEPS: usize = MAX_MODULES + 2;
/// The buffers of a plan: one per output of each step: MASTER IN's three and at most two per
/// movable module (a splitter, a third-party module).
pub const MAX_BUFS: usize = MAX_OUTPUTS + MAX_MODULES * MAX_EXT_OUTPUTS;
/// The most samples a path may delay the audio with every module of it on: a compensation line
/// holds that and a slice.
pub const MAX_PATH_LATENCY: usize = 8000;

const _: () = assert!(NODES <= 128, "RunPlan::occupied is a u128");
const _: () = assert!(MAX_BUFS <= 256 && MAX_EXT_LATENCY <= MAX_PATH_LATENCY);

/// The kinds of module (docs/modular_rack.md 1.1): the fixed MASTER IN, MASTER OUT and the four
/// machines, which are always in the rack, and the movable kinds, the splitter and the mixer among
/// them (task-213). The header and METERS have no audio ports and are not nodes of the graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ModuleKind {
    /// The ReBirth mix through the input trim (`mix`) and the TR-808's and TR-909's buses
    /// (`key808`, `key909`): three outputs, no input.
    MasterIn,
    /// ORB-LFO2000: CV outputs only, no audio.
    Lfo,
    /// ORB-EQ1, with SUB CLEAN at its input (task-235: no SUB CLEAN module of its own).
    Eq,
    Stereo,
    Vinyl,
    Bitcrush,
    Rotary,
    Saturation,
    Compressor,
    ClassComp,
    Limiter,
    /// One input, two outputs (`out_a`, `out_b`) that are exact copies of it: the one way to
    /// send a signal to two places (docs/modular_rack.md 1.5, 3.3). No controls, no latency.
    Splitter,
    /// The 4-channel mixer: inputs `in1` to `in4`, one output; LEVEL and PAN per channel.
    Mixer,
    /// What is heard and exported: one input, no output.
    MasterOut,
    /// A machine of ReBirth, clean (docs/modular_rack.md 13): one output, no input. Its four
    /// instances are the TB-303 #1 and #2, the TR-808 and the TR-909, all fixed. While a cable
    /// leaves its output the machine is out of MASTER IN's `mix`.
    Machine,
    /// A third-party module (docs/third_party_modules.md 2.1): its instance is its slot, 0 to
    /// [`EXT_SLOTS`] - 1. Which module it is, its copy number and its ports are the patch's
    /// ([`RackPatch::ext`]); the methods here do not know them and say it has no ports.
    Ext,
}

impl ModuleKind {
    /// The built-in kinds.
    pub const COUNT: usize = 15;
    /// Every built-in kind, in [`ModuleKind::index`] order.
    pub const ALL: [ModuleKind; ModuleKind::COUNT] = [
        ModuleKind::MasterIn,
        ModuleKind::Lfo,
        ModuleKind::Eq,
        ModuleKind::Stereo,
        ModuleKind::Vinyl,
        ModuleKind::Bitcrush,
        ModuleKind::Rotary,
        ModuleKind::Saturation,
        ModuleKind::Compressor,
        ModuleKind::ClassComp,
        ModuleKind::Limiter,
        ModuleKind::Splitter,
        ModuleKind::Mixer,
        ModuleKind::MasterOut,
        ModuleKind::Machine,
    ];
    /// The built-in kinds a patch may hold copies of.
    pub const MOVABLE: [ModuleKind; 12] = [
        ModuleKind::Lfo,
        ModuleKind::Eq,
        ModuleKind::Stereo,
        ModuleKind::Vinyl,
        ModuleKind::Bitcrush,
        ModuleKind::Rotary,
        ModuleKind::Saturation,
        ModuleKind::Compressor,
        ModuleKind::ClassComp,
        ModuleKind::Limiter,
        ModuleKind::Splitter,
        ModuleKind::Mixer,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    /// MASTER IN, MASTER OUT and the machines: never moved, copied or removed.
    pub fn is_fixed(self) -> bool {
        self.fixed_count() > 0
    }

    /// The instances of a fixed kind, always in the rack; 0 for a movable kind.
    pub fn fixed_count(self) -> usize {
        match self {
            ModuleKind::MasterIn | ModuleKind::MasterOut => 1,
            ModuleKind::Machine => MACHINES,
            _ => 0,
        }
    }

    /// Its audio inputs (input 0 is the main one: `in`, the mixer's `in1`). 0 for
    /// [`ModuleKind::Ext`]: ask [`RackPatch::inputs`].
    pub fn inputs(self) -> usize {
        match self {
            ModuleKind::MasterIn | ModuleKind::Lfo | ModuleKind::Machine | ModuleKind::Ext => 0,
            ModuleKind::Mixer => 4,
            _ => 1,
        }
    }

    /// Its audio outputs (output 0 is the main one: `out`, the splitter's `out_a`, MASTER IN's
    /// `mix`). 0 for [`ModuleKind::Ext`]: ask [`RackPatch::outputs`].
    pub fn outputs(self) -> usize {
        match self {
            ModuleKind::MasterIn => 3,
            ModuleKind::Splitter => 2,
            ModuleKind::Lfo | ModuleKind::MasterOut | ModuleKind::Ext => 0,
            _ => 1,
        }
    }

    /// Whether it has audio ports (ORB-LFO2000 has CV outputs only; not for
    /// [`ModuleKind::Ext`]).
    pub fn has_audio(self) -> bool {
        self.inputs() + self.outputs() > 0
    }

    /// The registry unit of its controls (MASTER IN's trim is `Unit::Input`; the splitter and
    /// MASTER OUT have none; a machine's level and pan are ReBirth's, not the rack's; a
    /// third-party module's are not in the registry).
    pub fn unit(self) -> Option<Unit> {
        Some(match self {
            ModuleKind::MasterIn => Unit::Input,
            ModuleKind::Lfo => Unit::Lfo,
            ModuleKind::Eq => Unit::Eq,
            ModuleKind::Stereo => Unit::Stereo,
            ModuleKind::Vinyl => Unit::Vinyl,
            ModuleKind::Bitcrush => Unit::Bitcrush,
            ModuleKind::Rotary => Unit::Rotary,
            ModuleKind::Saturation => Unit::Saturation,
            ModuleKind::Compressor => Unit::Compressor,
            ModuleKind::ClassComp => Unit::ClassComp,
            ModuleKind::Limiter => Unit::Limiter,
            ModuleKind::Mixer => Unit::Mixer,
            ModuleKind::Splitter
            | ModuleKind::MasterOut
            | ModuleKind::Machine
            | ModuleKind::Ext => return None,
        })
    }
}

/// The default patch: today's fixed chain, top to bottom, between MASTER IN and MASTER OUT
/// (docs/modular_rack.md 2.1). SUB CLEAN is ORB-EQ1's input stage (task-235), where the
/// module of its own was, right before the EQ.
pub const DEFAULT_PATCH: [ModuleKind; 10] = [
    ModuleKind::Lfo,
    ModuleKind::Eq,
    ModuleKind::Stereo,
    ModuleKind::Vinyl,
    ModuleKind::Bitcrush,
    ModuleKind::Rotary,
    ModuleKind::Saturation,
    ModuleKind::Compressor,
    ModuleKind::ClassComp,
    ModuleKind::Limiter,
];

/// The machines, in ReBirth's order: TB-303 #1, TB-303 #2, TR-808, TR-909.
pub const MACHINES: usize = 4;
const _: () = assert!(MACHINES == crate::frame::CHANNELS && MACHINES <= MAX_COPIES);

/// A module of the rack: its kind and its instance (0..=3 is #1..#4; MASTER IN and MASTER OUT
/// are 0). The instance is the lowest free number when the module is inserted and stays for its
/// life. A third-party module's instance is its slot, 0..=23; its #1 to #4 are
/// [`ExtPlace::copy`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ModuleRef {
    pub kind: ModuleKind,
    pub inst: u8,
}

impl ModuleRef {
    pub const MASTER_IN: ModuleRef = ModuleRef::new(ModuleKind::MasterIn, 0);
    pub const MASTER_OUT: ModuleRef = ModuleRef::new(ModuleKind::MasterOut, 0);

    pub const fn new(kind: ModuleKind, inst: u8) -> Self {
        Self { kind, inst }
    }

    /// The module of machine `k` (0 to 3, ReBirth's order).
    pub const fn machine(k: usize) -> Self {
        Self::new(ModuleKind::Machine, k as u8)
    }

    /// The third-party module in `slot`.
    pub const fn ext(slot: u8) -> Self {
        Self::new(ModuleKind::Ext, slot)
    }

    /// Its node in the graph's fixed arrays.
    pub fn node(self) -> usize {
        self.kind.index() * MAX_COPIES + self.inst as usize
    }

    fn from_node(node: usize) -> Self {
        if node >= BUILT_IN_NODES {
            return Self::ext((node - BUILT_IN_NODES) as u8);
        }
        Self::new(
            ModuleKind::ALL[node / MAX_COPIES],
            (node % MAX_COPIES) as u8,
        )
    }

    /// Its input port `port`.
    pub fn input(self, port: u8) -> PortRef {
        PortRef { module: self, port }
    }

    /// Its output port `port`.
    pub fn output(self, port: u8) -> PortRef {
        PortRef { module: self, port }
    }
}

/// An audio port: an input or an output (the context says which) of a module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PortRef {
    pub module: ModuleRef,
    pub port: u8,
}

/// MASTER IN's outputs.
pub const MASTER_IN_MIX: u8 = 0;
pub const MASTER_IN_KEY808: u8 = 1;
pub const MASTER_IN_KEY909: u8 = 2;
/// The splitter's outputs.
pub const SPLITTER_OUT_A: u8 = 0;
pub const SPLITTER_OUT_B: u8 = 1;

/// What an auto-routed operation did: the module, the cable it went into, and the cables it
/// skipped because they would have closed a cycle (docs/modular_rack.md 4, rule 4): the input
/// cable (`A → M`) and the output cable (`M → B`). A skipped cable leaves that port free; the
/// operation succeeded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Routed {
    pub module: ModuleRef,
    pub skipped_in: bool,
    pub skipped_out: bool,
    /// The cable `(from, to)` opened to put the module in it (rules 1 to 3).
    pub opened: Option<(PortRef, PortRef)>,
}

/// A third-party module in its slot: what the engine knows of it, and which copy of that module
/// it is (0 is #1), the lowest free number when it came in, for its life.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExtPlace {
    pub shape: ExtShape,
    pub copy: u8,
}

/// The patch: the movable modules top to bottom and the audio cables. Fixed and `Copy`, with
/// private fields: every operation keeps it valid (each module at most once, every cable
/// between ports of modules in the rack, one cable per input and per output, no cycle, no path
/// over [`MAX_PATH_LATENCY`]). An operation that is refused changes nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RackPatch {
    order: [ModuleRef; MAX_MODULES],
    len: u8,
    /// Per node and input port, the output feeding it.
    inputs: [[Option<PortRef>; MAX_INPUTS]; NODES],
    /// The third-party modules, by slot.
    ext: [Option<ExtPlace>; EXT_SLOTS],
}

impl Default for RackPatch {
    /// The default patch ([`DEFAULT_PATCH`], cabled in series from MASTER IN to MASTER OUT).
    fn default() -> Self {
        let mut p = Self::empty();
        for kind in DEFAULT_PATCH {
            p.insert(kind, p.len())
                .expect("the default patch is within the limits");
        }
        p
    }
}

impl RackPatch {
    /// No module and no cable: MASTER OUT, without a cable, gives silence.
    pub fn empty() -> Self {
        Self {
            order: [ModuleRef::MASTER_IN; MAX_MODULES],
            len: 0,
            inputs: [[None; MAX_INPUTS]; NODES],
            ext: [None; EXT_SLOTS],
        }
    }

    /// The third-party module in `slot`.
    pub fn ext(&self, slot: u8) -> Option<ExtPlace> {
        self.ext.get(slot as usize).copied().flatten()
    }

    /// The shape of `m` if it is a third-party module of the rack.
    fn shape(&self, m: ModuleRef) -> Option<ExtShape> {
        (m.kind == ModuleKind::Ext)
            .then(|| self.ext(m.inst))
            .flatten()
            .map(|p| p.shape)
    }

    /// The audio inputs of `m`: its kind's, or its own if it is a third-party module of the
    /// rack.
    pub fn inputs(&self, m: ModuleRef) -> usize {
        self.shape(m)
            .map_or_else(|| m.kind.inputs(), |s| s.inputs())
    }

    /// The audio outputs of `m`, as [`RackPatch::inputs`].
    pub fn outputs(&self, m: ModuleRef) -> usize {
        self.shape(m)
            .map_or_else(|| m.kind.outputs(), |s| s.outputs())
    }

    fn has_audio(&self, m: ModuleRef) -> bool {
        self.inputs(m) + self.outputs(m) > 0
    }

    /// The movable modules, top to bottom.
    pub fn modules(&self) -> &[ModuleRef] {
        &self.order[..self.len as usize]
    }

    pub fn len(&self) -> usize {
        self.len as usize
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Whether `m` is in the rack (the fixed modules always are).
    pub fn contains(&self, m: ModuleRef) -> bool {
        if m.kind.is_fixed() {
            return (m.inst as usize) < m.kind.fixed_count();
        }
        self.position(m).is_some()
    }

    /// The machines a cable leaves: they are out of the mix while the rack is on.
    pub fn machines(&self) -> [bool; MACHINES] {
        let mut out = [false; MACHINES];
        for (from, _) in self.cables() {
            if from.module.kind == ModuleKind::Machine {
                out[from.module.inst as usize] = true;
            }
        }
        out
    }

    /// Whether what leaves `m` arrives at MASTER OUT.
    pub fn is_heard(&self, m: ModuleRef) -> bool {
        self.reaches(m, ModuleRef::MASTER_OUT)
    }

    /// Where `m` is in the rack, from the top (movable modules only).
    pub fn position(&self, m: ModuleRef) -> Option<usize> {
        self.modules().iter().position(|&x| x == m)
    }

    /// The copies of `kind` in the rack (all the third-party modules for [`ModuleKind::Ext`]).
    pub fn count(&self, kind: ModuleKind) -> usize {
        self.modules().iter().filter(|m| m.kind == kind).count()
    }

    /// The output that feeds input `to`, if a cable does.
    pub fn source(&self, to: PortRef) -> Option<PortRef> {
        self.inputs
            .get(to.module.node())?
            .get(to.port as usize)
            .copied()
            .flatten()
    }

    /// The input that output `from` feeds, if a cable leaves it.
    pub fn target(&self, from: PortRef) -> Option<PortRef> {
        self.cables().find(|&(f, _)| f == from).map(|(_, t)| t)
    }

    /// The audio cables, `(from, to)`, by input.
    pub fn cables(&self) -> impl Iterator<Item = (PortRef, PortRef)> + '_ {
        self.inputs.iter().enumerate().flat_map(|(node, ports)| {
            ports.iter().enumerate().filter_map(move |(port, from)| {
                from.map(|f| (f, ModuleRef::from_node(node).input(port as u8)))
            })
        })
    }

    /// Inserts a new copy of the built-in `kind` at position `pos` from the top (clamped to the
    /// end), with the lowest free instance number, cabled by the auto-route rules
    /// (docs/modular_rack.md 4). A third-party module goes in by [`RackPatch::insert_ext`].
    pub fn insert(&mut self, kind: ModuleKind, pos: usize) -> Result<Routed, PatchError> {
        if kind.is_fixed() {
            return Err(PatchError::Fixed);
        }
        if kind == ModuleKind::Ext {
            return Err(PatchError::NoSuchModule);
        }
        if self.count(kind) >= MAX_COPIES {
            return Err(PatchError::KindFull);
        }
        if self.len() >= MAX_MODULES {
            return Err(PatchError::RackFull);
        }
        let inst = (0..MAX_COPIES as u8)
            .find(|&i| !self.contains(ModuleRef::new(kind, i)))
            .expect("a free instance below the kind's limit");
        let m = ModuleRef::new(kind, inst);
        self.try_to(|p| {
            p.place(m, pos);
            Ok(p.auto_route(m))
        })
    }

    /// [`RackPatch::insert`] of a third-party module, into the lowest free slot, with the lowest
    /// free copy number of that module. One without inputs is a source: it opens no cable, which
    /// would silence what came through it, and only goes into a free input below it.
    pub fn insert_ext(&mut self, shape: ExtShape, pos: usize) -> Result<Routed, PatchError> {
        let copy = (0..MAX_COPIES as u8)
            .find(|&c| self.ext_copy(shape.module(), c).is_none())
            .ok_or(PatchError::KindFull)?;
        let slot = self.free_slot()?;
        self.try_to(|p| {
            p.ext[slot as usize] = Some(ExtPlace { shape, copy });
            let m = ModuleRef::ext(slot);
            p.place(m, pos);
            Ok(p.auto_route(m))
        })
    }

    /// Puts copy `copy` (0 is #1) of a third-party module at the bottom of the rack with no audio
    /// cable, as [`RackPatch::place_unrouted`] does with a built-in one; returns its slot's
    /// module. If that copy is in the rack, it is left as it is and returned.
    pub fn place_ext(&mut self, shape: ExtShape, copy: u8) -> Result<ModuleRef, PatchError> {
        if copy as usize >= MAX_COPIES {
            return Err(PatchError::KindFull);
        }
        if let Some(m) = self.ext_copy(shape.module(), copy) {
            return Ok(m);
        }
        let slot = self.free_slot()?;
        self.ext[slot as usize] = Some(ExtPlace { shape, copy });
        let m = ModuleRef::ext(slot);
        self.place(m, self.len());
        Ok(m)
    }

    /// Copy `copy` (0 is #1) of the third-party module `module`, if it is in the rack.
    pub fn ext_copy(&self, module: ExtId, copy: u8) -> Option<ModuleRef> {
        let slot = self
            .ext
            .iter()
            .position(|p| p.is_some_and(|p| p.shape.module() == module && p.copy == copy))?;
        Some(ModuleRef::ext(slot as u8))
    }

    /// The lowest slot without a module. There is one while the rack is not full.
    fn free_slot(&self) -> Result<u8, PatchError> {
        if self.len() >= MAX_MODULES {
            return Err(PatchError::RackFull);
        }
        let slot = self.ext.iter().position(Option::is_none);
        slot.map(|s| s as u8).ok_or(PatchError::RackFull)
    }

    /// Runs `f` on a copy, and takes it only if it worked and no path delays too much.
    fn try_to<T>(
        &mut self,
        f: impl Fn(&mut Self) -> Result<T, PatchError>,
    ) -> Result<T, PatchError> {
        let mut p = *self;
        let done = f(&mut p)?;
        p.check_latency()?;
        *self = p;
        Ok(done)
    }

    /// Refuses a patch in which some path, with every module on, delays more than
    /// [`MAX_PATH_LATENCY`].
    fn check_latency(&self) -> Result<(), PatchError> {
        let of = |m: ModuleRef| {
            self.shape(m)
                .map_or_else(|| m.kind.latency(), |s| s.latency())
        };
        // all of them in one row: enough for any rack of built-in modules
        if self.modules().iter().map(|&m| of(m)).sum::<usize>() <= MAX_PATH_LATENCY {
            return Ok(());
        }
        // the latency at each module's output, until no cable raises one: a pass per module at
        // most, since there is no cycle
        let mut out = [0usize; NODES];
        for _ in 0..=self.len() {
            let mut same = true;
            for &m in self.modules() {
                let ports = &self.inputs[m.node()];
                let at = ports.iter().flatten().map(|p| out[p.module.node()]).max();
                let l = at.unwrap_or(0) + of(m);
                same &= out[m.node()] == l;
                out[m.node()] = l;
            }
            if same {
                break;
            }
        }
        if out.iter().any(|&l| l > MAX_PATH_LATENCY) {
            return Err(PatchError::LatencyFull);
        }
        Ok(())
    }

    /// Puts the movable built-in module `m` (the instance it has, not the lowest free one) at the
    /// bottom of the rack with no audio cable: how a file or the app settings rebuild a patch. A
    /// module already in the rack is left as it is (`Ok`). Refused for a fixed module, an
    /// instance past [`MAX_COPIES`], a full rack and a third-party module
    /// ([`RackPatch::place_ext`]).
    pub fn place_unrouted(&mut self, m: ModuleRef) -> Result<(), PatchError> {
        if m.kind.is_fixed() {
            return Err(PatchError::Fixed);
        }
        if m.kind == ModuleKind::Ext {
            return Err(PatchError::NoSuchModule);
        }
        if m.inst as usize >= MAX_COPIES {
            return Err(PatchError::KindFull);
        }
        if self.contains(m) {
            return Ok(());
        }
        if self.len() >= MAX_MODULES {
            return Err(PatchError::RackFull);
        }
        self.place(m, self.len());
        Ok(())
    }

    /// Moves `m` to position `pos` from the top (its index after the move, clamped): its audio
    /// cables come off with the gap healed, as on remove, and it is cabled at the new place by
    /// the insert rules. Its instance, settings, state and CV cables stay.
    pub fn move_to(&mut self, m: ModuleRef, pos: usize) -> Result<Routed, PatchError> {
        self.check_movable(m)?;
        self.try_to(|p| {
            p.unplug_healing(m);
            p.unplace(m);
            p.place(m, pos);
            Ok(p.auto_route(m))
        })
    }

    /// Puts `m` at position `pos` from the top (its index after the move, clamped) and touches
    /// no cable: only its place in the rack changes, so what is heard does not (task-258).
    pub fn reorder(&mut self, m: ModuleRef, pos: usize) -> Result<(), PatchError> {
        self.check_movable(m)?;
        self.unplace(m);
        self.place(m, pos);
        Ok(())
    }

    /// Takes `m` out of the rack: its audio cables come off and the output that fed it is
    /// cabled to the input it fed (healing the gap). Its CV cables are the settings'
    /// ([`RackSettings::remove`]).
    pub fn remove(&mut self, m: ModuleRef) -> Result<(), PatchError> {
        self.check_movable(m)?;
        self.unplug_healing(m);
        self.unplace(m);
        if m.kind == ModuleKind::Ext {
            self.ext[m.inst as usize] = None;
        }
        Ok(())
    }

    /// Plugs a cable from output `from` into input `to`: refused when a port does not exist
    /// (or its module is not in the rack), when either port already has a cable, when the
    /// cable would close a cycle, or when a path would delay the audio by more than
    /// [`MAX_PATH_LATENCY`].
    pub fn connect(&mut self, from: PortRef, to: PortRef) -> Result<(), PatchError> {
        self.try_to(|p| p.plug(from, to))
    }

    /// [`RackPatch::connect`] without the latency's limit.
    fn plug(&mut self, from: PortRef, to: PortRef) -> Result<(), PatchError> {
        if !self.contains(from.module)
            || !self.contains(to.module)
            || from.port as usize >= self.outputs(from.module)
            || to.port as usize >= self.inputs(to.module)
        {
            return Err(PatchError::NoSuchPort);
        }
        if self.source(to).is_some() {
            return Err(PatchError::InputTaken);
        }
        if self.target(from).is_some() {
            return Err(PatchError::OutputTaken);
        }
        if from.module == to.module || self.reaches(to.module, from.module) {
            return Err(PatchError::Cycle);
        }
        self.inputs[to.module.node()][to.port as usize] = Some(from);
        Ok(())
    }

    /// Pulls the cable out of input `to`; returns the output it came from.
    pub fn disconnect(&mut self, to: PortRef) -> Option<PortRef> {
        self.inputs
            .get_mut(to.module.node())?
            .get_mut(to.port as usize)?
            .take()
    }

    /// Pulls the cable out of output `from`; returns the input it went to.
    pub fn disconnect_output(&mut self, from: PortRef) -> Option<PortRef> {
        let to = self.target(from)?;
        self.disconnect(to);
        Some(to)
    }

    fn check_movable(&self, m: ModuleRef) -> Result<(), PatchError> {
        if m.kind.is_fixed() {
            return Err(PatchError::Fixed);
        }
        if !self.contains(m) {
            return Err(PatchError::NoSuchModule);
        }
        Ok(())
    }

    fn place(&mut self, m: ModuleRef, pos: usize) {
        let len = self.len();
        let pos = pos.min(len);
        self.order.copy_within(pos..len, pos + 1);
        self.order[pos] = m;
        self.len += 1;
    }

    fn unplace(&mut self, m: ModuleRef) {
        if let Some(pos) = self.position(m) {
            let len = self.len();
            self.order.copy_within(pos + 1..len, pos);
            self.len -= 1;
        }
    }

    /// Whether a path of cables leads from `from`'s outputs to `to` (a DFS on fixed arrays).
    fn reaches(&self, from: ModuleRef, to: ModuleRef) -> bool {
        let mut stack = [0u8; NODES];
        let mut top = 0;
        let mut seen = 0u128;
        stack[top] = from.node() as u8;
        top += 1;
        seen |= 1 << from.node();
        while top > 0 {
            top -= 1;
            let u = stack[top] as usize;
            if u == to.node() {
                return true;
            }
            for (v, ports) in self.inputs.iter().enumerate() {
                if seen & (1 << v) == 0 && ports.iter().flatten().any(|p| p.module.node() == u) {
                    seen |= 1 << v;
                    stack[top] = v as u8;
                    top += 1;
                }
            }
        }
        false
    }

    /// The free output at the end of the mix's way down the main outputs, if it has one.
    fn mix_end(&self) -> Option<PortRef> {
        let mut at = ModuleRef::MASTER_IN;
        // no cycle, so at most one step per module
        for _ in 0..=MAX_MODULES {
            if self.outputs(at) == 0 {
                return None;
            }
            match self.target(at.output(0)) {
                Some(to) => at = to.module,
                None => return Some(at.output(0)),
            }
        }
        None
    }

    /// Takes every audio cable of `m` off; when an output fed its input and its output fed an
    /// input, cables those two (it cannot close a cycle: the path went through `m`).
    ///
    /// A module with several inputs, such as a mixer, fed by a machine at its first one is the
    /// one exception. The machines of its other inputs go back to the mix, so the mix takes the
    /// module's place if its end is free: cabling the first machine there would silence the
    /// others.
    fn unplug_healing(&mut self, m: ModuleRef) {
        let (inputs, outputs) = (self.inputs(m), self.outputs(m));
        let x = (inputs > 0).then(|| self.disconnect(m.input(0))).flatten();
        let y = (outputs > 0)
            .then(|| self.disconnect_output(m.output(0)))
            .flatten();
        for port in 0..inputs {
            self.disconnect(m.input(port as u8));
        }
        for port in 0..outputs {
            self.disconnect_output(m.output(port as u8));
        }
        if let (Some(x), Some(y)) = (x, y) {
            if inputs > 1
                && x.module.kind == ModuleKind::Machine
                && let Some(mix) = self.mix_end()
                && self.connect(mix, y).is_ok()
            {
                return;
            }
            self.inputs[y.module.node()][y.port as usize] = Some(x);
        }
    }

    /// The nearest module above position `pos` with an audio output (MASTER IN at the top),
    /// and the nearest below with an audio input (MASTER OUT at the bottom).
    fn neighbors(&self, pos: usize) -> (ModuleRef, ModuleRef) {
        let mods = self.modules();
        let a = mods[..pos]
            .iter()
            .rev()
            .find(|&&m| self.outputs(m) > 0)
            .copied()
            .unwrap_or(ModuleRef::MASTER_IN);
        let b = mods[pos + 1..]
            .iter()
            .find(|&&m| self.inputs(m) > 0)
            .copied()
            .unwrap_or(ModuleRef::MASTER_OUT);
        (a, b)
    }

    /// Cables `m` (just placed, without audio cables) into the chain between its neighbors
    /// (docs/modular_rack.md 4): into the cable out of A (to B, rule 1, or elsewhere, rule 2),
    /// else into the cable into B (rule 3), else to the free ports, skipping a cable that
    /// would close a cycle (rule 4; input cable first, then output cable). Going into a cable
    /// cannot close a cycle and touches no other one.
    fn auto_route(&mut self, m: ModuleRef) -> Routed {
        let mut r = Routed {
            module: m,
            skipped_in: false,
            skipped_out: false,
            opened: None,
        };
        if !self.has_audio(m) {
            return r;
        }
        let pos = self.position(m).expect("a placed module");
        let (a, b) = self.neighbors(pos);
        let (a_out, b_in) = (a.output(0), b.input(0));
        if self.inputs(m) == 0 {
            // a source: into B if it is free
            r.skipped_out = self.plug(m.output(0), b_in) == Err(PatchError::Cycle);
            return r;
        }
        // one cable per output: A's cable is rule 1 (into B) or rule 2 (elsewhere)
        r.opened = self
            .target(a_out)
            .map(|to| (a_out, to))
            .or_else(|| self.source(b_in).map(|from| (from, b_in)));
        if let Some((from, to)) = r.opened {
            self.inputs[m.node()][0] = Some(from);
            self.inputs[to.module.node()][to.port as usize] = Some(m.output(0));
            return r;
        }
        // rule 4: A's output and B's input are both free
        r.skipped_in = self.plug(a_out, m.input(0)) == Err(PatchError::Cycle);
        r.skipped_out = self.plug(m.output(0), b_in) == Err(PatchError::Cycle);
        r
    }
}

/// The step number of an input that comes from a machine: its port is then the machine's. The
/// machines are no steps, since the rack has nothing to run for them: a plan without their
/// cables is the one it was before they existed, and a cable of theirs moves no other step.
pub const MACHINE_STEP: u8 = u8::MAX;

/// One step of a plan: a module, where each of its inputs comes from (the step and its
/// output port, or a machine ([`MACHINE_STEP`]), or nothing: silence), and its first output
/// buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    pub module: ModuleRef,
    pub inputs: [Option<(u8, u8)>; MAX_INPUTS],
    pub out_base: u8,
}

/// What a [`RackPatch`] compiles to: the audio modules in topological order, the LFOs and the
/// slots in use. Fixed and `Copy`; compiled off the audio thread (docs/modular_rack.md 6.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunPlan {
    steps: [Step; MAX_STEPS],
    len: u8,
    /// The instances of ORB-LFO2000 in the rack, lowest first.
    lfos: [u8; MAX_COPIES],
    lfo_len: u8,
    /// A bit per node ([`ModuleRef::node`]): the modules in the rack, MASTER IN and MASTER OUT
    /// included, the machines not.
    occupied: u128,
    /// The machines a cable leaves ([`RackPatch::machines`]).
    machines: [bool; MACHINES],
    /// The third-party modules, by slot.
    ext: [Option<ExtShape>; EXT_SLOTS],
}

impl Default for RunPlan {
    /// The plan of the default patch.
    fn default() -> Self {
        Self::compile(&RackPatch::default()).expect("the default patch compiles")
    }
}

impl RunPlan {
    /// Orders the patch's audio modules topologically (Kahn): of the modules ready, the one
    /// with the lowest [`ModuleRef::node`] first, MASTER IN before them all and MASTER OUT
    /// after, so a series chain runs from MASTER IN to MASTER OUT and the plan does not depend
    /// on where the modules are in the rack (task-258, docs/modular_rack.md 3.4). A module
    /// without cables runs too. Checks again what the patch's operations refuse: a cycle, a cable
    /// from a port that is not there, a path that delays too much.
    pub fn compile(patch: &RackPatch) -> Result<RunPlan, PatchError> {
        patch.check_latency()?;
        // the nodes with audio: MASTER IN, the movables by node, MASTER OUT
        let mut nodes = [ModuleRef::MASTER_IN; MAX_STEPS];
        let mut count = 1;
        for &m in patch.modules() {
            if patch.has_audio(m) {
                nodes[count] = m;
                count += 1;
            }
        }
        nodes[1..count].sort_unstable_by_key(|m| m.node());
        nodes[count] = ModuleRef::MASTER_OUT;
        count += 1;
        let mut occupied = 1u128 << ModuleRef::MASTER_IN.node() | 1 << ModuleRef::MASTER_OUT.node();
        let mut lfos = [0u8; MAX_COPIES];
        let mut lfo_len = 0;
        for &m in patch.modules() {
            occupied |= 1 << m.node();
        }
        for inst in 0..MAX_COPIES as u8 {
            if patch.contains(ModuleRef::new(ModuleKind::Lfo, inst)) {
                lfos[lfo_len] = inst;
                lfo_len += 1;
            }
        }
        // the cables, checked
        for (from, to) in patch.cables() {
            let machine = from.module.kind == ModuleKind::Machine;
            if (!machine && occupied & (1 << from.module.node()) == 0)
                || occupied & (1 << to.module.node()) == 0
                || from.port as usize >= patch.outputs(from.module)
                || to.port as usize >= patch.inputs(to.module)
            {
                return Err(PatchError::NoSuchPort);
            }
        }
        // Kahn: a node is ready when every node feeding it has run
        let mut step_of = [u8::MAX; NODES];
        let mut plan = RunPlan {
            steps: [Step {
                module: ModuleRef::MASTER_IN,
                inputs: [None; MAX_INPUTS],
                out_base: 0,
            }; MAX_STEPS],
            len: 0,
            lfos,
            lfo_len: lfo_len as u8,
            occupied,
            machines: patch.machines(),
            ext: patch.ext.map(|p| p.map(|p| p.shape)),
        };
        let mut out_base = 0;
        for _ in 0..count {
            let ready = nodes[..count].iter().find(|&&m| {
                step_of[m.node()] == u8::MAX
                    && (0..patch.inputs(m)).all(|i| {
                        patch.source(m.input(i as u8)).is_none_or(|f| {
                            f.module.kind == ModuleKind::Machine
                                || step_of[f.module.node()] != u8::MAX
                        })
                    })
            });
            let Some(&m) = ready else {
                return Err(PatchError::Cycle);
            };
            let s = plan.len as usize;
            let mut inputs = [None; MAX_INPUTS];
            for (i, input) in inputs.iter_mut().enumerate().take(patch.inputs(m)) {
                *input = patch.source(m.input(i as u8)).map(|f| match f.module.kind {
                    ModuleKind::Machine => (MACHINE_STEP, f.module.inst),
                    _ => (step_of[f.module.node()], f.port),
                });
            }
            plan.steps[s] = Step {
                module: m,
                inputs,
                out_base: out_base as u8,
            };
            out_base += patch.outputs(m);
            step_of[m.node()] = s as u8;
            plan.len += 1;
        }
        Ok(plan)
    }

    /// The machines a cable leaves.
    pub fn machines(&self) -> [bool; MACHINES] {
        self.machines
    }

    /// Whether `other` differs in nothing but machines plugged into inputs that are free here,
    /// or pulled out of inputs that are free there.
    pub fn differs_in_machines_only(&self, other: &RunPlan) -> bool {
        let without = |p: &RunPlan| {
            let mut p = *p;
            for i in p.steps.iter_mut().flat_map(|s| &mut s.inputs) {
                *i = i.filter(|(step, _)| *step != MACHINE_STEP);
            }
            p.machines = [false; MACHINES];
            p
        };
        // an input that goes from one machine to another changes what it hears
        let kept = self
            .steps
            .iter()
            .zip(&other.steps)
            .flat_map(|(a, b)| a.inputs.iter().zip(&b.inputs))
            .all(|(a, b)| a.is_none() || b.is_none() || a == b);
        kept && without(self) == without(other)
    }

    /// The audio modules in the order they run.
    pub fn steps(&self) -> &[Step] {
        &self.steps[..self.len as usize]
    }

    /// The instances of ORB-LFO2000 in the rack, lowest first.
    pub fn lfos(&self) -> &[u8] {
        &self.lfos[..self.lfo_len as usize]
    }

    /// Whether `m` is in the rack.
    pub fn contains(&self, m: ModuleRef) -> bool {
        self.occupied & (1 << m.node()) != 0
    }

    /// The bits of [`ModuleRef::node`] of the modules in the rack.
    pub fn occupied(&self) -> u128 {
        self.occupied
    }

    /// The third-party module in `slot`.
    pub fn ext(&self, slot: u8) -> Option<ExtShape> {
        self.ext.get(slot as usize).copied().flatten()
    }

    /// Whether some third-party module is in the rack.
    pub(super) fn has_ext(&self) -> bool {
        self.occupied >> BUILT_IN_NODES != 0
    }

    /// The lowest-numbered instance of `kind` in the rack.
    pub fn lowest(&self, kind: ModuleKind) -> Option<usize> {
        (0..MAX_COPIES).find(|&i| self.contains(ModuleRef::new(kind, i as u8)))
    }

    /// The modules in the rack, by node.
    pub fn modules(&self) -> impl Iterator<Item = ModuleRef> + '_ {
        (0..NODES)
            .filter(|&n| self.occupied & (1 << n) != 0)
            .map(ModuleRef::from_node)
    }
}

/// Everything the panel and the files give the rack (docs/modular_rack.md 3.1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RackSettings {
    /// POWER: false is bypass (the ReBirth original bit for bit).
    pub active: bool,
    /// The settings of each instance: instance `n` of a kind uses `banks[n]` (7.1). The
    /// banks' own `active` and `cables` are not read (they are the single-bank panel's, see
    /// [`RackSettings::from_panel`]).
    pub banks: [MasterRackSettings; MAX_COPIES],
    pub patch: RackPatch,
    /// The CV cables, from the outputs of any ORB-LFO2000 instance into the controls of any
    /// instance (7.3). A cable runs while the instance it leaves is in the rack.
    pub cv: RackCvPatch,
    /// The panels of the third-party modules, by slot ([`RackSettings::insert_ext`] and
    /// [`RackSettings::remove`] keep them with the patch). A module without one is off.
    pub ext: [Option<ExtSettings>; EXT_SLOTS],
}

impl Default for RackSettings {
    /// Bypassed, the default settings in every bank, the default patch, no CV cable.
    fn default() -> Self {
        Self::from_panel(&MasterRackSettings::default())
    }
}

impl RackSettings {
    /// The settings of the single-bank panel (orb-ui, `.rbr` versions 1 and 2): the default
    /// patch, `panel` as bank 0 (instance #1 of every kind), its POWER and its CV cables.
    pub fn from_panel(panel: &MasterRackSettings) -> Self {
        let mut bank = *panel;
        bank.active = false;
        bank.cables = CvPatch::default();
        let mut banks = [MasterRackSettings::default(); MAX_COPIES];
        banks[0] = bank;
        Self {
            active: panel.active,
            banks,
            patch: RackPatch::default(),
            cv: RackCvPatch::from_panel(&panel.cables),
            ext: [None; EXT_SLOTS],
        }
    }

    /// The machines that are out of the mix, for an offline render (`export_song_routed`): those
    /// with a cable, none in bypass. A live rack crosses to it ([`super::MasterRack::direct`]).
    pub fn direct(&self) -> [bool; MACHINES] {
        self.patch.machines().map(|m| m && self.active)
    }

    /// The bank of `m`'s instance: only for a built-in module (a third-party one has its panel
    /// in [`RackSettings::ext`]).
    pub fn bank(&self, m: ModuleRef) -> &MasterRackSettings {
        &self.banks[m.inst as usize]
    }

    /// [`RackPatch::insert`].
    pub fn insert(&mut self, kind: ModuleKind, pos: usize) -> Result<Routed, PatchError> {
        self.patch.insert(kind, pos)
    }

    /// [`RackPatch::insert_ext`], with the module's panel.
    pub fn insert_ext(
        &mut self,
        shape: ExtShape,
        panel: ExtSettings,
        pos: usize,
    ) -> Result<Routed, PatchError> {
        let r = self.patch.insert_ext(shape, pos)?;
        self.ext[r.module.inst as usize] = Some(panel);
        Ok(r)
    }

    /// [`RackPatch::move_to`]: the CV cables stay.
    pub fn move_to(&mut self, m: ModuleRef, pos: usize) -> Result<Routed, PatchError> {
        self.patch.move_to(m, pos)
    }

    /// [`RackPatch::reorder`].
    pub fn reorder(&mut self, m: ModuleRef, pos: usize) -> Result<(), PatchError> {
        self.patch.reorder(m, pos)
    }

    /// [`RackPatch::remove`], and the CV cables of `m` come off: those into the controls of
    /// its instance and, for an ORB-LFO2000, those out of its outputs (docs/modular_rack.md
    /// 4, 7.3). The cables of the other instances of its kind stay. A third-party module's panel
    /// goes too.
    pub fn remove(&mut self, m: ModuleRef) -> Result<(), PatchError> {
        self.patch.remove(m)?;
        let unit = m.kind.unit();
        let lfo = m.kind == ModuleKind::Lfo;
        let ext = m.kind == ModuleKind::Ext;
        self.cv.retain(|c| {
            let from_it = lfo && c.from.inst() == m.inst;
            let into_it = match c.to {
                CvTarget::Param(to) => Some(to.param().unit) == unit && to.inst() == m.inst,
                CvTarget::Ext(to) => ext && to.slot == m.inst,
            };
            !(from_it || into_it)
        });
        if ext {
            self.ext[m.inst as usize] = None;
        }
        Ok(())
    }
}

/// What the UI hands the audio thread in one command: the settings and the plan compiled from
/// their patch, together (docs/modular_rack.md 6.2), and the third-party instances that come in.
///
/// It travels in its box, which the rack keeps until it has taken the plan, and which then comes
/// back ([`MasterRack::take_spent`](super::MasterRack::take_spent)) with the instances that the
/// rack let go of, to be freed off the audio thread.
#[derive(Debug)]
pub struct RackUpdate {
    pub(super) settings: RackSettings,
    pub(super) plan: RunPlan,
    /// Each one an instance of the module the plan has in that slot.
    pub(super) ext: ExtSlots,
    /// The next box of a [`Spent`] list.
    next_spent: Option<Box<RackUpdate>>,
}

/// The boxes of used updates: a list through the boxes themselves, so it takes any number of
/// them without allocating, and none is ever freed for lack of room.
#[derive(Debug, Default)]
pub(super) struct Spent(Option<Box<RackUpdate>>);

impl Spent {
    pub fn push(&mut self, mut u: Box<RackUpdate>) {
        u.next_spent = self.0.take();
        self.0 = Some(u);
    }

    pub fn pop(&mut self) -> Option<Box<RackUpdate>> {
        let mut u = self.0.take()?;
        self.0 = u.next_spent.take();
        Some(u)
    }
}

/// One by one: the list's own drop would nest a call per box.
impl Drop for Spent {
    fn drop(&mut self) {
        while self.pop().is_some() {}
    }
}

/// The copy of a rack starts with none.
#[cfg(test)]
impl Clone for Spent {
    fn clone(&self) -> Self {
        Self::default()
    }
}

/// The tests send one update to several racks: the copy brings no instance.
#[cfg(test)]
impl Clone for RackUpdate {
    fn clone(&self) -> Self {
        Self {
            settings: self.settings,
            plan: self.plan,
            ext: ExtSlots::default(),
            next_spent: None,
        }
    }
}

impl RackUpdate {
    /// Compiles the plan of `settings.patch` (off the audio thread). The third-party modules
    /// whose instances are in the rack go on with them; the others pass the audio.
    pub fn new(settings: RackSettings) -> Result<Box<Self>, PatchError> {
        Self::with_ext(settings, ExtSlots::default())
    }

    /// [`RackUpdate::new`] with instances, by slot, for modules that come in and for those that
    /// start again with a new one. An instance of another module than the patch has in that slot
    /// is refused ([`PatchError::NoSuchModule`]).
    pub fn with_ext(settings: RackSettings, ext: ExtSlots) -> Result<Box<Self>, PatchError> {
        let plan = RunPlan::compile(&settings.patch)?;
        for (slot, s) in ext.iter().enumerate() {
            if let Some(s) = s
                && plan.ext(slot as u8) != Some(s.shape())
            {
                return Err(PatchError::NoSuchModule);
            }
        }
        Ok(Box::new(Self {
            settings,
            plan,
            ext,
            next_spent: None,
        }))
    }

    pub fn settings(&self) -> &RackSettings {
        &self.settings
    }

    /// The plan compiled from the settings' patch.
    pub fn plan(&self) -> &RunPlan {
        &self.plan
    }

    /// The instances in it: of an update that came back, those that left the rack and those it
    /// brought in vain (a later update had undone it).
    pub fn into_ext(self: Box<Self>) -> ExtSlots {
        self.ext
    }

    /// Whether it brings an instance.
    pub(super) fn brings(&self) -> bool {
        self.ext.iter().any(Option::is_some)
    }

    /// Takes over the instances of `old`, which this update replaces before the rack took it:
    /// the application sent each only once. Those that have no place here stay in `old`.
    pub(super) fn inherit(&mut self, old: &mut Self) {
        for (slot, (to, from)) in self.ext.iter_mut().zip(&mut old.ext).enumerate() {
            let shape = from.as_ref().map(|s| s.shape());
            if to.is_none() && shape.is_some() && shape == self.plan.ext(slot as u8) {
                *to = from.take();
            }
        }
    }
}

#[cfg(test)]
mod routing_tests;
#[cfg(test)]
mod tests;
