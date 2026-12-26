//! ORB-LFO2000: the Master Rack's modulation unit (task-191). Two LFOs, each with ON, RATE
//! (0.01 to 30 Hz free, or a tempo division with SYNC), WAVEFORM, LEVEL, PHASE, SHUFFLE and
//! LAG, and one cross knob, LFO 2 to LFO 1 RATE. The unit makes no sound: its outputs are CV
//! only, four normal and four inverted jacks per LFO and one LFO 1+2 sum ([`CvOutput`]),
//! patched with cables into the controls of the parameter registry ([`super::params`]). The
//! rack's cables ([`RackCvCable`], [`RackCvPatch`]) go from an output of any instance
//! ([`CvSource`]) into a control of any instance; the panel's ([`CvCable`], [`CvPatch`], what
//! orb-ui edits and the `.rbr` version 2 stores) are those of instance #1.
//!
//! The LFOs run at control rate: one value per block of [`LFO_BLOCK`] samples, on a grid that
//! starts at the start of the render, so a render cut into other calls gives the same values.
//! A synced LFO's phase is the song position (ticks, [`TICKS_PER_BAR`] per bar) over the
//! division's length; a free one counts its own cycles from [`Lfo::reset`]. The random
//! waveforms draw from an xorshift64* generator per LFO with a fixed seed ([`LFO_SEED`]),
//! reset with the LFO: two renders of the same song are equal.

use super::params::{CV_STEP_HYSTERESIS, CvTarget, ParamId, ParamRef, instance_number};
use super::{MAX_COPIES, Rng, SAMPLE_RATE};

/// The samples of one control block: the LFOs and the modulated controls move once per block.
pub const LFO_BLOCK: usize = 32;
/// The song position's ticks per bar (`song::TICKS_PER_BAR`).
pub const TICKS_PER_BAR: f64 = crate::song::TICKS_PER_BAR as f64;
/// The free RATE knob's range, Hz (logarithmic).
pub const LFO_RATE_MIN_HZ: f32 = 0.01;
pub const LFO_RATE_MAX_HZ: f32 = 30.0;
/// The SHUFFLE knob's top: 75 %.
pub const LFO_SHUFFLE_MAX: f32 = 0.75;
/// The LAG knob at 100 % is a one-pole smoother of this time constant, in seconds; the knob
/// follows a square curve (fine at the low end).
pub const LFO_LAG_MAX_S: f64 = 1.0;
/// The seed of LFO 1's random generator; LFO 2's is this xor [`LFO2_SEED_XOR`].
pub const LFO_SEED: u64 = 0x0338_1F02_000D_5EED;
const LFO2_SEED_XOR: u64 = 0x9E37_79B9_7F4A_7C15;

/// An LFO's waveform. The phase runs from 0 to 1 over a cycle; every waveform is bipolar
/// (-1 to 1) and the sine, the triangle and the saws are 0 or rising at phase 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Waveform {
    #[default]
    Sine,
    Triangle,
    SawUp,
    SawDown,
    /// +1 for the first half of the cycle, -1 for the second.
    Square,
    /// A new random value at the start of each cycle, held.
    RandomStep,
    /// From the last random value to a new one over each cycle, on a cosine curve.
    RandomSmooth,
}

impl Waveform {
    /// Every waveform, in the order of the selector.
    pub const ALL: [Waveform; 7] = [
        Waveform::Sine,
        Waveform::Triangle,
        Waveform::SawUp,
        Waveform::SawDown,
        Waveform::Square,
        Waveform::RandomStep,
        Waveform::RandomSmooth,
    ];
}

/// A tempo division of a synced LFO: its label and its length in bars.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SyncDivision {
    pub label: &'static str,
    pub bars: f64,
}

const fn div(label: &'static str, bars: f64) -> SyncDivision {
    SyncDivision { label, bars }
}

/// The SYNC divisions (task-191): 4 bars, 2 bars, 1 bar, 1/2, 1/4, 1/8, 1/16 and 1/32, each
/// also dotted (x 1.5, `.`) and triplet (x 2/3, `T`), from the longest to the shortest, the
/// order of the RATE knob with SYNC on.
pub const SYNC_DIVISIONS: [SyncDivision; 24] = [
    div("4 BARS.", 6.0),
    div("4 BARS", 4.0),
    div("2 BARS.", 3.0),
    div("4 BARS T", 8.0 / 3.0),
    div("2 BARS", 2.0),
    div("1 BAR.", 1.5),
    div("2 BARS T", 4.0 / 3.0),
    div("1 BAR", 1.0),
    div("1/2.", 0.75),
    div("1 BAR T", 2.0 / 3.0),
    div("1/2", 0.5),
    div("1/4.", 0.375),
    div("1/2 T", 1.0 / 3.0),
    div("1/4", 0.25),
    div("1/8.", 0.1875),
    div("1/4 T", 1.0 / 6.0),
    div("1/8", 0.125),
    div("1/16.", 0.093_75),
    div("1/8 T", 1.0 / 12.0),
    div("1/16", 0.0625),
    div("1/32.", 0.046_875),
    div("1/16 T", 1.0 / 24.0),
    div("1/32", 0.031_25),
    div("1/32 T", 1.0 / 48.0),
];

/// The index of 1/4 in [`SYNC_DIVISIONS`] (the default).
pub const SYNC_QUARTER: u8 = 13;

/// One LFO's controls.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LfoSettings {
    /// ON/OFF: an LFO that is off outputs 0.
    pub on: bool,
    /// The free rate, Hz ([`LFO_RATE_MIN_HZ`] to [`LFO_RATE_MAX_HZ`]).
    pub rate_hz: f32,
    /// SYNC: the rate is the tempo division `division` instead of `rate_hz`.
    pub sync: bool,
    /// The index of the division in [`SYNC_DIVISIONS`].
    pub division: u8,
    pub waveform: Waveform,
    /// The output level (0.0 to 1.0).
    pub level: f32,
    /// The phase offset, degrees (0.0 to 360.0).
    pub phase_deg: f32,
    /// The swing of each pair of cycles (0.0 to [`LFO_SHUFFLE_MAX`]): the first lasts
    /// `1 + shuffle` cycles, the second `1 - shuffle`.
    pub shuffle: f32,
    /// The output's smoothing (0.0 to 1.0, up to [`LFO_LAG_MAX_S`]).
    pub lag: f32,
}

impl Default for LfoSettings {
    fn default() -> Self {
        Self {
            on: true,
            rate_hz: 1.0,
            sync: false,
            division: SYNC_QUARTER,
            waveform: Waveform::Sine,
            level: 1.0,
            phase_deg: 0.0,
            shuffle: 0.0,
            lag: 0.0,
        }
    }
}

/// ORB-LFO2000's controls: the two LFOs and the cross knob.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LfoUnitSettings {
    pub lfo: [LfoSettings; 2],
    /// LFO 2 to LFO 1 RATE (-1.0 to 1.0: -100 % to +100 %): an inner cable from LFO 2 into
    /// LFO 1's RATE (the free rate, or the division with SYNC) with this trim, by the CV rule.
    pub cross: f32,
}

/// A CV output jack of ORB-LFO2000: 0 to 3 are LFO 1's normal jacks, 4 to 7 its inverted
/// ones, 8 to 15 the same for LFO 2, and 16 the LFO 1+2 sum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CvOutput(u8);

/// The stable keys of the output jacks (what files store), by [`CvOutput::index`].
const CV_OUTPUT_KEYS: [&str; CvOutput::COUNT] = [
    "lfo1.out1",
    "lfo1.out2",
    "lfo1.out3",
    "lfo1.out4",
    "lfo1.inv1",
    "lfo1.inv2",
    "lfo1.inv3",
    "lfo1.inv4",
    "lfo2.out1",
    "lfo2.out2",
    "lfo2.out3",
    "lfo2.out4",
    "lfo2.inv1",
    "lfo2.inv2",
    "lfo2.inv3",
    "lfo2.inv4",
    "sum",
];

impl CvOutput {
    /// The number of output jacks.
    pub const COUNT: usize = 17;
    /// Normal and inverted jacks per LFO.
    pub const JACKS: usize = 4;
    /// The LFO 1+2 sum.
    pub const SUM: CvOutput = CvOutput(16);

    /// Normal jack `jack` (0 to 3) of LFO `lfo` (0 or 1).
    pub fn normal(lfo: usize, jack: usize) -> CvOutput {
        assert!(lfo < 2 && jack < Self::JACKS);
        CvOutput((8 * lfo + jack) as u8)
    }

    /// Inverted jack `jack` (0 to 3) of LFO `lfo` (0 or 1).
    pub fn inverted(lfo: usize, jack: usize) -> CvOutput {
        assert!(lfo < 2 && jack < Self::JACKS);
        CvOutput((8 * lfo + Self::JACKS + jack) as u8)
    }

    pub fn from_index(i: usize) -> Option<CvOutput> {
        (i < Self::COUNT).then_some(CvOutput(i as u8))
    }

    pub fn index(self) -> usize {
        self.0 as usize
    }

    /// Every output jack, in index order.
    pub fn all() -> impl Iterator<Item = CvOutput> {
        (0..Self::COUNT as u8).map(CvOutput)
    }

    /// The stable key (`lfo1.out1`, `lfo2.inv3`, `sum`).
    pub fn key(self) -> &'static str {
        CV_OUTPUT_KEYS[self.index()]
    }

    pub fn from_key(key: &str) -> Option<CvOutput> {
        CV_OUTPUT_KEYS
            .iter()
            .position(|k| *k == key)
            .map(|i| CvOutput(i as u8))
    }

    /// The jack's signal, from the two LFOs' outputs: the LFO's, its inverse, or the sum of
    /// both clamped to -1..1.
    pub fn value(self, out: [f64; 2]) -> f64 {
        match self.0 {
            16 => (out[0] + out[1]).clamp(-1.0, 1.0),
            i => {
                let v = out[(i / 8) as usize];
                if i % 8 < Self::JACKS as u8 { v } else { -v }
            }
        }
    }
}

/// A cable from an output jack into a control's CV input, whose trim knob is `trim` (-1.0 to
/// 1.0: -100 % to +100 %; task-191's default is 0.5).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CvCable {
    pub from: CvOutput,
    pub to: ParamId,
    pub trim: f32,
}

/// The trim of a new CV input (task-191): 50 %.
pub const CV_DEFAULT_TRIM: f32 = 0.5;

/// Why a cable cannot be plugged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatchError {
    /// The output jack already has a cable (one cable per jack).
    OutputTaken,
    /// The control's input already has a cable.
    InputTaken,
    /// The trim is not a number from -1 to 1.
    BadTrim,
    /// The rack already holds the most copies of that kind of module (4).
    KindFull,
    /// The rack already holds the most movable modules (24).
    RackFull,
    /// MASTER IN, the machines and MASTER OUT do not move and cannot be inserted or removed.
    Fixed,
    /// The module is not in the rack.
    NoSuchModule,
    /// The port does not exist, or its module is not in the rack.
    NoSuchPort,
    /// The audio cable would close a cycle.
    Cycle,
    /// With every module on, some path would delay the audio by more than
    /// [`MAX_PATH_LATENCY`](super::MAX_PATH_LATENCY) samples: the compensation lines are no
    /// longer.
    LatencyFull,
}

impl std::fmt::Display for PatchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            PatchError::OutputTaken => "the output jack already has a cable",
            PatchError::InputTaken => "the input jack already has a cable",
            PatchError::BadTrim => "the trim is not between -100 % and +100 %",
            PatchError::KindFull => "the rack already holds 4 of that module",
            PatchError::RackFull => "the rack already holds 24 modules",
            PatchError::Fixed => "MASTER IN, the machines and MASTER OUT do not move",
            PatchError::NoSuchModule => "the module is not in the rack",
            PatchError::NoSuchPort => "no such audio port",
            PatchError::Cycle => "the cable would close a loop",
            PatchError::LatencyFull => "the modules in a row would delay the audio too much",
        })
    }
}

impl std::error::Error for PatchError {}

/// The cables of ORB-LFO2000: at most one per output jack (the slot of the jack) and one per
/// control. A fixed array, so the settings stay `Copy` and the audio thread never allocates.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CvPatch {
    cables: [Option<CvCable>; CvOutput::COUNT],
}

impl CvPatch {
    /// Plugs `cable` in, unless its output or its input already has one or its trim is out of
    /// range.
    pub fn plug(&mut self, cable: CvCable) -> Result<(), PatchError> {
        if !(-1.0..=1.0).contains(&cable.trim) {
            return Err(PatchError::BadTrim);
        }
        if self.cables[cable.from.index()].is_some() {
            return Err(PatchError::OutputTaken);
        }
        if self.cable_into(cable.to).is_some() {
            return Err(PatchError::InputTaken);
        }
        self.cables[cable.from.index()] = Some(cable);
        Ok(())
    }

    /// Pulls the cable out of output jack `from`.
    pub fn unplug_output(&mut self, from: CvOutput) -> Option<CvCable> {
        self.cables[from.index()].take()
    }

    /// Pulls the cable out of control `to`'s input.
    pub fn unplug_input(&mut self, to: ParamId) -> Option<CvCable> {
        let slot = self
            .cables
            .iter()
            .position(|c| c.is_some_and(|c| c.to == to))?;
        self.cables[slot].take()
    }

    /// Sets the trim of the cable into `to` (clamped to -1..1; NaN is refused). False when
    /// there is no such cable.
    pub fn set_trim(&mut self, to: ParamId, trim: f32) -> bool {
        if trim.is_nan() {
            return false;
        }
        match self.cables.iter_mut().flatten().find(|c| c.to == to) {
            Some(c) => {
                c.trim = trim.clamp(-1.0, 1.0);
                true
            }
            None => false,
        }
    }

    /// The cable out of `from`.
    pub fn cable_from(&self, from: CvOutput) -> Option<CvCable> {
        self.cables[from.index()]
    }

    /// The cable into `to`.
    pub fn cable_into(&self, to: ParamId) -> Option<CvCable> {
        self.cables.iter().flatten().find(|c| c.to == to).copied()
    }

    /// The cables, by output jack.
    pub fn slots(&self) -> &[Option<CvCable>; CvOutput::COUNT] {
        &self.cables
    }

    pub fn cables(&self) -> impl Iterator<Item = &CvCable> {
        self.cables.iter().flatten()
    }

    pub fn is_empty(&self) -> bool {
        self.cables.iter().all(Option::is_none)
    }
}

/// An output jack of one ORB-LFO2000 instance (docs/modular_rack.md 7.3): the instance (0 is
/// #1) and the jack. Keys: #1 keeps the jack's key (`lfo1.out1`, `sum`); #n is
/// `lfo#n.<jack>` (`lfo#2.lfo1.out1`, `lfo#2.sum`); `lfo#1.<jack>` reads as `<jack>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CvSource {
    inst: u8,
    out: CvOutput,
}

impl CvSource {
    /// Every output of every instance: [`MAX_COPIES`] × [`CvOutput::COUNT`] = 68.
    pub const COUNT: usize = MAX_COPIES * CvOutput::COUNT;

    /// Jack `out` of instance `inst`; `None` past [`MAX_COPIES`].
    pub fn new(inst: u8, out: CvOutput) -> Option<CvSource> {
        (usize::from(inst) < MAX_COPIES).then_some(CvSource { inst, out })
    }

    /// Jack `out` of ORB-LFO2000 #1.
    pub const fn first(out: CvOutput) -> CvSource {
        CvSource { inst: 0, out }
    }

    pub fn inst(self) -> u8 {
        self.inst
    }

    pub fn out(self) -> CvOutput {
        self.out
    }

    /// Its slot in a [`RackCvPatch`]: `inst * 17 + out`.
    pub fn index(self) -> usize {
        usize::from(self.inst) * CvOutput::COUNT + self.out.index()
    }

    pub fn from_index(i: usize) -> Option<CvSource> {
        (i < Self::COUNT).then_some(CvSource {
            inst: (i / CvOutput::COUNT) as u8,
            out: CvOutput((i % CvOutput::COUNT) as u8),
        })
    }

    /// Every output, in index order.
    pub fn all() -> impl Iterator<Item = CvSource> {
        (0..Self::COUNT).filter_map(Self::from_index)
    }

    /// The stable key.
    pub fn key(self) -> String {
        self.to_string()
    }

    pub fn from_key(key: &str) -> Option<CvSource> {
        let Some(tail) = key.strip_prefix("lfo#") else {
            return CvOutput::from_key(key).map(CvSource::first);
        };
        let (n, rest) = tail.split_once('.')?;
        CvSource::new(instance_number(n)?, CvOutput::from_key(rest)?)
    }
}

impl From<CvOutput> for CvSource {
    /// ORB-LFO2000 #1's.
    fn from(out: CvOutput) -> Self {
        CvSource::first(out)
    }
}

impl std::fmt::Display for CvSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.inst == 0 {
            f.write_str(self.out.key())
        } else {
            write!(f, "lfo#{}.{}", self.inst + 1, self.out.key())
        }
    }
}

/// A cable of the modular rack (docs/modular_rack.md 7.3): from an output of any ORB-LFO2000
/// instance into a control of any instance, or of a third-party module, with its trim (-1.0 to
/// 1.0).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RackCvCable {
    pub from: CvSource,
    pub to: CvTarget,
    pub trim: f32,
}

impl From<CvCable> for RackCvCable {
    /// The panel's cable: from ORB-LFO2000 #1 into a control of instance #1.
    fn from(c: CvCable) -> Self {
        RackCvCable {
            from: CvSource::first(c.from),
            to: ParamRef::first(c.to).into(),
            trim: c.trim,
        }
    }
}

/// The CV cables of the modular rack (`RackSettings::cv`): one slot per output of each
/// ORB-LFO2000 instance ([`CvSource::index`], 68), at most one cable per output and one per
/// control input. Fixed and `Copy`, like [`CvPatch`], for the audio thread.
///
/// The panel's single-instance [`CvPatch`] (orb-ui, `.rbr` version 2) is its
/// instance #1 part ([`RackCvPatch::from_panel`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RackCvPatch {
    cables: [Option<RackCvCable>; CvSource::COUNT],
}

impl Default for RackCvPatch {
    fn default() -> Self {
        Self {
            cables: [None; CvSource::COUNT],
        }
    }
}

impl RackCvPatch {
    /// The panel's cables, all of instance #1.
    pub fn from_panel(panel: &CvPatch) -> Self {
        let mut patch = Self::default();
        for c in panel.cables() {
            let c = RackCvCable::from(*c);
            patch.cables[c.from.index()] = Some(c);
        }
        patch
    }

    /// Plugs `cable` in, unless its output or its input already has one or its trim is out of
    /// range.
    pub fn plug(&mut self, cable: impl Into<RackCvCable>) -> Result<(), PatchError> {
        let cable = cable.into();
        if !(-1.0..=1.0).contains(&cable.trim) {
            return Err(PatchError::BadTrim);
        }
        if self.cables[cable.from.index()].is_some() {
            return Err(PatchError::OutputTaken);
        }
        if self.cable_into(cable.to).is_some() {
            return Err(PatchError::InputTaken);
        }
        self.cables[cable.from.index()] = Some(cable);
        Ok(())
    }

    /// Pulls the cable out of output `from`.
    pub fn unplug_output(&mut self, from: CvSource) -> Option<RackCvCable> {
        self.cables[from.index()].take()
    }

    /// Pulls the cable out of control `to`'s input.
    pub fn unplug_input(&mut self, to: impl Into<CvTarget>) -> Option<RackCvCable> {
        let to = to.into();
        let slot = self
            .cables
            .iter()
            .position(|c| c.is_some_and(|c| c.to == to))?;
        self.cables[slot].take()
    }

    /// Sets the trim of the cable into `to` (clamped to -1..1; NaN is refused). False when
    /// there is no such cable.
    pub fn set_trim(&mut self, to: impl Into<CvTarget>, trim: f32) -> bool {
        if trim.is_nan() {
            return false;
        }
        let to = to.into();
        match self.cables.iter_mut().flatten().find(|c| c.to == to) {
            Some(c) => {
                c.trim = trim.clamp(-1.0, 1.0);
                true
            }
            None => false,
        }
    }

    /// The cable out of `from`.
    pub fn cable_from(&self, from: CvSource) -> Option<RackCvCable> {
        self.cables[from.index()]
    }

    /// The cable into `to`.
    pub fn cable_into(&self, to: impl Into<CvTarget>) -> Option<RackCvCable> {
        let to = to.into();
        self.cables.iter().flatten().find(|c| c.to == to).copied()
    }

    /// The cables, by output ([`CvSource::index`]).
    pub fn slots(&self) -> &[Option<RackCvCable>; CvSource::COUNT] {
        &self.cables
    }

    pub fn cables(&self) -> impl Iterator<Item = &RackCvCable> {
        self.cables.iter().flatten()
    }

    pub fn is_empty(&self) -> bool {
        self.cables.iter().all(Option::is_none)
    }

    /// Keeps only the cables for which `keep` is true.
    pub fn retain(&mut self, mut keep: impl FnMut(&RackCvCable) -> bool) {
        for slot in &mut self.cables {
            if slot.is_some_and(|c| !keep(&c)) {
                *slot = None;
            }
        }
    }
}

/// Where the song is at the start of a control block.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Clock {
    /// The song position, ticks.
    pub ticks: f64,
}

/// One LFO's running state.
#[derive(Debug, Clone, Copy)]
struct Osc {
    /// Free-running: the cycles counted since the reset, wrapped into a pair of cycles
    /// (0 to 2), and the pairs completed.
    free: f64,
    free_pairs: i64,
    /// The cycle the random values belong to.
    cycle: Option<i64>,
    /// The random values: the last cycle's and this one's.
    prev: f64,
    next: f64,
    rng: Rng,
    /// The output after LAG.
    out: f64,
    primed: bool,
    /// The division LFO 1 holds under the cross knob (the stepped CV rule).
    cross_step: Option<u8>,
}

impl Osc {
    fn new(seed: u64) -> Self {
        Self {
            free: 0.0,
            free_pairs: 0,
            cycle: None,
            prev: 0.0,
            next: 0.0,
            rng: Rng(seed),
            out: 0.0,
            primed: false,
            cross_step: None,
        }
    }

    /// The output for this block, then the free phase moves on by one block.
    fn step(&mut self, s: &LfoSettings, rate_hz: f64, division: u8, clock: Clock) -> f64 {
        let offset = (s.phase_deg as f64).clamp(0.0, 360.0) / 360.0;
        // the position in cycles, as whole pairs and the place in the pair (0 to 2)
        let (pairs, place) = if s.sync {
            let bars = SYNC_DIVISIONS[(division as usize).min(SYNC_DIVISIONS.len() - 1)].bars;
            let c = clock.ticks / (bars * TICKS_PER_BAR) + offset;
            let pairs = (c / 2.0).floor();
            (pairs as i64, c - 2.0 * pairs)
        } else {
            let c = self.free + offset;
            let extra = (c / 2.0).floor();
            (self.free_pairs + extra as i64, c - 2.0 * extra)
        };
        let place = place.clamp(0.0, 2.0);
        // SHUFFLE: the first cycle of the pair is longer, the second shorter
        let sh = (s.shuffle as f64).clamp(0.0, LFO_SHUFFLE_MAX as f64);
        let (half, phase) = if place < 1.0 + sh {
            (0, place / (1.0 + sh))
        } else {
            (1, ((place - 1.0 - sh) / (1.0 - sh)).min(1.0))
        };
        let cycle = 2 * pairs + half;
        if self.cycle.is_none() {
            self.next = self.rng.bipolar();
        }
        if self.cycle != Some(cycle) {
            self.prev = self.next;
            self.next = self.rng.bipolar();
            self.cycle = Some(cycle);
        }
        let tau = 2.0 * std::f64::consts::PI;
        let w = match s.waveform {
            Waveform::Sine => (tau * phase).sin(),
            Waveform::Triangle => {
                if phase < 0.25 {
                    4.0 * phase
                } else if phase < 0.75 {
                    2.0 - 4.0 * phase
                } else {
                    4.0 * phase - 4.0
                }
            }
            Waveform::SawUp => 2.0 * phase - 1.0,
            Waveform::SawDown => 1.0 - 2.0 * phase,
            Waveform::Square => {
                if phase < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
            Waveform::RandomStep => self.next,
            Waveform::RandomSmooth => {
                let k = 0.5 - 0.5 * (std::f64::consts::PI * phase).cos();
                self.prev + (self.next - self.prev) * k
            }
        };
        let raw = if s.on {
            w * (s.level as f64).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let lag = (s.lag as f64).clamp(0.0, 1.0);
        if !self.primed || lag <= 0.0 {
            self.out = raw;
            self.primed = true;
        } else {
            let t = LFO_LAG_MAX_S * lag * lag * SAMPLE_RATE;
            let k = 1.0 - (-(LFO_BLOCK as f64) / t).exp();
            self.out += (raw - self.out) * k;
        }
        if !s.sync {
            let inc = rate_hz.clamp(LFO_RATE_MIN_HZ as f64, LFO_RATE_MAX_HZ as f64)
                * LFO_BLOCK as f64
                / SAMPLE_RATE;
            self.free += inc;
            if self.free >= 2.0 {
                let pairs = (self.free / 2.0).floor();
                self.free -= 2.0 * pairs;
                self.free_pairs += pairs as i64;
            }
        }
        self.out.clamp(-1.0, 1.0)
    }
}

/// The two LFOs of ORB-LFO2000.
#[derive(Debug, Clone)]
pub(super) struct Lfo {
    osc: [Osc; 2],
}

impl Default for Lfo {
    fn default() -> Self {
        Self {
            osc: [Osc::new(LFO_SEED), Osc::new(LFO_SEED ^ LFO2_SEED_XOR)],
        }
    }
}

impl Lfo {
    /// Back to the start: the free phases, the random generators, the lag.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// One control block: the two LFOs' outputs (-1.0 to 1.0). LFO 2 runs first, so LFO 1's
    /// rate follows it through the cross knob in the same block.
    pub fn step(&mut self, s: &LfoUnitSettings, clock: Clock) -> [f64; 2] {
        let [s1, s2] = &s.lfo;
        let out2 = self.osc[1].step(s2, s2.rate_hz as f64, s2.division, clock);
        let u = out2 * (s.cross as f64).clamp(-1.0, 1.0);
        let (mut rate1, mut div1) = (s1.rate_hz as f64, s1.division);
        if u != 0.0 {
            // the CV rule (params::apply_cv): the free rate moves by `u` of its log range...
            let (lo, hi) = (LFO_RATE_MIN_HZ as f64, LFO_RATE_MAX_HZ as f64);
            let t = ((rate1.clamp(lo, hi) / lo).ln() / (hi / lo).ln() + u).clamp(0.0, 1.0);
            rate1 = lo * (hi / lo).powf(t);
            // ...and the division by `u` of its steps, with the stepped hysteresis
            let n = (SYNC_DIVISIONS.len() - 1) as f64;
            let x = ((div1 as f64).min(n) / n + u).clamp(0.0, 1.0) * n;
            let step = match self.osc[0].cross_step {
                Some(h) if (x - h as f64).abs() <= 0.5 + CV_STEP_HYSTERESIS => h,
                _ => x.round() as u8,
            };
            self.osc[0].cross_step = Some(step);
            div1 = step;
        } else {
            self.osc[0].cross_step = None;
        }
        let out1 = self.osc[0].step(s1, rate1, div1, clock);
        [out1, out2]
    }
}

#[cfg(test)]
mod tests;
