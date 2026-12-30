//! The Master Rack's parameter registry: every knob and switch of every unit, each with a
//! stable string key (`eq.band3.freq`, `limiter.ceiling_db`, `rotary.fast`), the unit it
//! belongs to, the short label printed on its CV jack, its kind (continuous, switch, stepped),
//! its range and curve, and how to read and write it in [`MasterRackSettings`], in its own
//! units or through a normalized 0..1 position.
//!
//! The keys are what files and cables store (the `.rbr`'s CV cables): once a key is in the
//! table it never changes. The one exception is SUB CLEAN's two controls, `sub_clean.*` until
//! the module became ORB-EQ1's input stage and `eq.sub_clean.*` since (task-235); the `.rbr`
//! reader maps the old keys. A [`ParamId`] is only a runtime handle (an index into the table)
//! and is never stored.
//!
//! With several copies of a module (task-205, docs/modular_rack.md 7), a control of one copy
//! is a [`ParamRef`]: the row and the instance, whose bank (`RackSettings::banks[inst]`) it
//! reads and writes. Instance #1 keeps the table's key; instance `n` > 1 is
//! `<unit>#n.<control>` (`eq#2.band3.freq`).
//!
//! [`apply_cv`] is the CV input rule of task-191: a continuous control moves by
//! `cv * trim` of its whole range, in its own curve, clamped; a switch toggles while
//! `cv * trim` is above [`CV_SWITCH_ON`] and comes back below [`CV_SWITCH_OFF`]; a stepped
//! control steps through its positions, with [`CV_STEP_HYSTERESIS`]. The switches' and the
//! steps' state is a [`CvHold`] the caller keeps per cable.
//!
//! Adding a unit: add its [`Unit`] and one block of rows to the table (`PARAMS`), one row per
//! control, with the row macros (`knob!`, `switch!`, `stepped!`) or a custom row. The tests
//! fail on a settings field that no row reaches and that is not in [`NOT_CV_TARGETS`], and on
//! a key that changed or disappeared.

use super::lfo::{LFO_RATE_MAX_HZ, LFO_RATE_MIN_HZ, LFO_SHUFFLE_MAX, SYNC_DIVISIONS, Waveform};
use super::{
    AUTO_MAX_S, AUTO_MIN_S, CLASSCOMP_RATIO_INF, Cartridge, CrushMode, EqTarget, INPUT_TRIM_MAX_DB,
    INPUT_TRIM_MIN_DB, KeySource, MAX_COPIES, MIXER_MAX_DB, MIXER_OFF_DB, MasterRackSettings,
    RotorSpeed,
};

/// The Master Rack's units, top to bottom.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Unit {
    /// ORB-LFO2000, at the top under the meters: its own controls (task-194).
    Lfo,
    Input,
    /// ORB-EQ1, SUB CLEAN's two controls first (task-235: `eq.sub_clean.*`).
    Eq,
    Stereo,
    Vinyl,
    Bitcrush,
    Rotary,
    Saturation,
    Compressor,
    ClassComp,
    Limiter,
    /// The 4-channel mixer (task-213): its controls come last in the table.
    Mixer,
}

impl Unit {
    /// Every unit, in the order of the rack (the mixer, which has no place of its own, last).
    pub const ALL: [Unit; 12] = [
        Unit::Lfo,
        Unit::Input,
        Unit::Eq,
        Unit::Stereo,
        Unit::Vinyl,
        Unit::Bitcrush,
        Unit::Rotary,
        Unit::Saturation,
        Unit::Compressor,
        Unit::ClassComp,
        Unit::Limiter,
        Unit::Mixer,
    ];

    /// The first part of its controls' keys (`eq` in `eq.band3.freq`).
    pub fn key(self) -> &'static str {
        match self {
            Unit::Lfo => "lfo",
            Unit::Input => "input",
            Unit::Eq => "eq",
            Unit::Stereo => "stereo",
            Unit::Vinyl => "vinyl",
            Unit::Bitcrush => "bitcrush",
            Unit::Rotary => "rotary",
            Unit::Saturation => "saturation",
            Unit::Compressor => "compressor",
            Unit::ClassComp => "classcomp",
            Unit::Limiter => "limiter",
            Unit::Mixer => "mixer",
        }
    }

    /// The name on its plate.
    pub fn name(self) -> &'static str {
        match self {
            Unit::Lfo => "ORB-LFO2000",
            Unit::Input => "INPUT",
            Unit::Eq => "ORB-EQ1",
            Unit::Stereo => "STEREO",
            Unit::Vinyl => "ORB-Vinyl",
            Unit::Bitcrush => "F38-BCSH",
            Unit::Rotary => "ORB-Rotary",
            Unit::Saturation => "SATURATION",
            Unit::Compressor => "ORB-VCA200",
            Unit::ClassComp => "ORB-ClassComp",
            Unit::Limiter => "ORB-LIMAX",
            Unit::Mixer => "MIXER",
        }
    }

    /// How many instances its controls have (docs/modular_rack.md 7.2): one for INPUT, whose
    /// TRIM and PAD are MASTER IN's (task-212), [`MAX_COPIES`] for the units of the movable
    /// modules.
    pub fn copies(self) -> usize {
        match self {
            Unit::Input => 1,
            _ => MAX_COPIES,
        }
    }
}

/// What a control is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A knob or a fader: any value of its range.
    Continuous,
    /// An on/off switch: 0.0 off, 1.0 on.
    Switch,
    /// A selector of `steps` positions: 0.0 to `steps - 1`.
    Stepped { steps: u8 },
}

/// How a control's value maps onto its 0..1 position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Curve {
    /// Even steps from `min` to `max`.
    Linear,
    /// Even ratios from `min` to `max` (frequencies, times, Q, ratios); `min` is above 0.
    Log,
    /// ORB-ClassComp's RATIO knob: logarithmic between the printed marks
    /// ([`CLASSCOMP_RATIO_MARKS`]), ∞:1 ([`CLASSCOMP_RATIO_INF`]) from 0.999 up.
    ClassCompRatio,
}

/// What a control is, without where its value lives: its kind, its range in its own unit and
/// its curve. A built-in control ([`Param::spec`]) and a third-party one ([`ExtInfo`]) share
/// it, so a knob and a CV cable move both alike.
///
/// [`ExtInfo`]: super::ExtInfo
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ControlSpec {
    pub kind: Kind,
    pub min: f64,
    pub max: f64,
    pub curve: Curve,
}

impl ControlSpec {
    /// An on/off switch: 0.0 or 1.0.
    pub const SWITCH: ControlSpec = ControlSpec {
        kind: Kind::Switch,
        min: 0.0,
        max: 1.0,
        curve: Curve::Linear,
    };

    /// Whether the range can be used: finite (its size and, on a logarithmic curve, its ratio
    /// too), `min` below `max`, above 0 for a logarithmic curve; a switch from 0 to 1, a stepped
    /// control from 0 to its last step.
    pub fn is_valid(&self) -> bool {
        let range = self.min < self.max && (self.max - self.min).is_finite();
        let curve =
            self.curve == Curve::Linear || (self.min > 0.0 && (self.max / self.min).is_finite());
        let kind = match self.kind {
            Kind::Continuous => true,
            Kind::Switch => (self.min, self.max) == (0.0, 1.0),
            Kind::Stepped { steps } => {
                steps >= 2 && (self.min, self.max) == (0.0, f64::from(steps - 1))
            }
        };
        range && curve && kind
    }

    /// `value` as the control holds it: clamped to the range, a switch 0 or 1 (on from 0.5), a
    /// stepped control its nearest step. NaN is `min`, for a built-in control's spec as well;
    /// [`Param::set`], the way every built-in control is written, does not get here with a NaN
    /// and leaves the control as it was.
    pub fn snap(&self, value: f64) -> f64 {
        if value.is_nan() {
            return self.min;
        }
        let v = value.clamp(self.min, self.max);
        match self.kind {
            Kind::Continuous => v,
            Kind::Switch => f64::from(u8::from(v >= 0.5)),
            Kind::Stepped { .. } => v.round(),
        }
    }

    /// The 0..1 position of `value` (clamped to the range) on the control's curve.
    pub fn to_norm(&self, value: f64) -> f64 {
        let (lo, hi) = (self.min, self.max);
        if value.is_nan() {
            return 0.0;
        }
        let v = value.clamp(lo, hi);
        let t = match self.curve {
            Curve::Linear => (v - lo) / (hi - lo),
            Curve::Log => (v / lo).ln() / (hi / lo).ln(),
            Curve::ClassCompRatio => ratio_to_t(v),
        };
        t.clamp(0.0, 1.0)
    }

    /// The value at the 0..1 position `t` (clamped) of the control's curve: `min` and `max`
    /// exactly at the ends.
    pub fn from_norm(&self, t: f64) -> f64 {
        let (lo, hi) = (self.min, self.max);
        if t.is_nan() || t <= 0.0 {
            return lo;
        }
        if t >= 1.0 {
            return hi;
        }
        let v = match self.curve {
            Curve::Linear => lo + t * (hi - lo),
            Curve::Log => lo * (hi / lo).powf(t),
            Curve::ClassCompRatio => t_to_ratio(t),
        };
        v.clamp(lo, hi)
    }

    /// The control's value with a CV input: `knob` is the front panel's position, `cv` the
    /// signal (-1.0 to 1.0) and `trim` the input's trim knob (-1.0 to 1.0: -100 % to +100 %);
    /// both are clamped and NaN reads 0. The result is in the control's unit (task-191's rule):
    /// - continuous: the front position plus `cv * trim` of the whole range on the control's curve,
    ///   clamped to the range;
    /// - switch: the front position, inverted while `cv * trim` is above [`CV_SWITCH_ON`] until it
    ///   falls below [`CV_SWITCH_OFF`];
    /// - stepped: the continuous rule in steps, the step held until the position is
    ///   [`CV_STEP_HYSTERESIS`] past the middle to the next one.
    pub fn apply_cv(&self, knob: f64, cv: f64, trim: f64, hold: &mut CvHold) -> f64 {
        let unit = |x: f64| if x.is_nan() { 0.0 } else { x.clamp(-1.0, 1.0) };
        let u = unit(cv) * unit(trim);
        match self.kind {
            Kind::Continuous => self.from_norm(self.to_norm(knob) + u),
            Kind::Switch => {
                if hold.toggled {
                    hold.toggled = u >= CV_SWITCH_OFF;
                } else {
                    hold.toggled = u > CV_SWITCH_ON;
                }
                let on = knob >= 0.5;
                f64::from(u8::from(on != hold.toggled))
            }
            Kind::Stepped { steps } => {
                let n = f64::from(steps.saturating_sub(1));
                let x = (self.to_norm(knob) + u).clamp(0.0, 1.0) * n;
                let step = match hold.step {
                    Some(h) if (x - f64::from(h)).abs() <= 0.5 + CV_STEP_HYSTERESIS => h,
                    _ => x.round() as u8,
                };
                hold.step = Some(step);
                f64::from(step)
            }
        }
    }
}

/// ORB-ClassComp's RATIO knob marks: the ratio and the knob position it is printed at.
pub const CLASSCOMP_RATIO_MARKS: [(f64, f64); 5] = [
    (1.0, 0.0),
    (2.0, 0.25),
    (4.0, 0.5),
    (16.0, 0.75),
    (CLASSCOMP_RATIO_INF as f64, 1.0),
];

/// The COMPRESSOR's RELEASE knob reads this many ms while AUTO is on (it is locked there).
pub const COMPRESSOR_AUTO_KNOB_MS: f64 = 200.0;
/// The bottom of ORB-Rotary's AUTO knob, which is OFF (`auto_s` 0); the knob runs from here
/// to [`AUTO_MAX_S`].
pub const ROTARY_AUTO_OFF_S: f32 = AUTO_MIN_S - 0.4;
/// Below this the AUTO knob is OFF.
const ROTARY_AUTO_OFF_BELOW_S: f32 = AUTO_MIN_S - 0.2;

/// A switch toggles when `cv * trim` rises above this...
pub const CV_SWITCH_ON: f64 = 0.25;
/// ...and comes back when it falls below this.
pub const CV_SWITCH_OFF: f64 = 0.15;
/// A stepped control under CV leaves its step only when the position is this far (in steps)
/// past the middle between two steps.
pub const CV_STEP_HYSTERESIS: f64 = 0.1;

/// The fields of [`MasterRackSettings`] that are not CV targets, as paths of its `Debug`
/// form (a path covers the fields under it): `active`, the rack's POWER (bypass is the
/// original's sound bit for bit, and a cable cannot switch the rack in and out of the signal),
/// `cables`, the patch itself, and `classcomp.key_in`, the KEY's position IN, which follows the
/// cable in the KEY IN: the CV of KEY moves over the other three, as before there was a fourth,
/// and moves nothing while IN is on.
pub const NOT_CV_TARGETS: &[&str] = &["active", "cables", "classcomp.key_in"];

/// Whether the settings field at `path` (a path of the `Debug` form) is in
/// [`NOT_CV_TARGETS`], itself or under one of them.
pub fn is_excluded(path: &str) -> bool {
    NOT_CV_TARGETS.iter().any(|ex| {
        path.strip_prefix(ex)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '[']))
    })
}

type Settings = MasterRackSettings;

/// How a row reads and writes its field.
#[derive(Debug, Clone, Copy)]
enum Access {
    F32(fn(&Settings) -> &f32, fn(&mut Settings) -> &mut f32),
    Bool(fn(&Settings) -> &bool, fn(&mut Settings) -> &mut bool),
    /// Reads the value, and writes a value already clamped (and for a switch or a stepped
    /// control, already a whole number).
    Custom(fn(&Settings) -> f64, fn(&mut Settings, f64)),
}

/// One control.
#[derive(Debug, Clone, Copy)]
pub struct Param {
    /// The stable key: `<unit key>.<control>`.
    pub key: &'static str,
    pub unit: Unit,
    /// The short label printed on its CV jack (at most 10 characters, unique in its unit).
    pub label: &'static str,
    pub kind: Kind,
    /// The range, in the control's own units (dB, Hz, ms, 0..1, step index).
    pub min: f64,
    pub max: f64,
    pub curve: Curve,
    access: Access,
}

impl Param {
    /// The control's value in `settings`, in its own units.
    pub fn get(&self, settings: &Settings) -> f64 {
        match self.access {
            Access::F32(get, _) => *get(settings) as f64,
            Access::Bool(get, _) => f64::from(u8::from(*get(settings))),
            Access::Custom(get, _) => get(settings),
        }
    }

    /// The address of the settings field this row reads, when it is a plain `f32` or `bool`
    /// field (a computed row, such as a division index, has none). Only for telling which row
    /// a UI widget edits, by the address of the value it holds: never dereferenced.
    pub fn field_addr(&self, settings: &Settings) -> Option<usize> {
        match self.access {
            Access::F32(get, _) => Some(std::ptr::from_ref(get(settings)) as usize),
            Access::Bool(get, _) => Some(std::ptr::from_ref(get(settings)) as usize),
            Access::Custom(..) => None,
        }
    }

    /// Writes `value` (its own units) into `settings`, clamped to the range; a switch is on
    /// from 0.5, a stepped control takes the nearest step. NaN writes nothing.
    pub fn set(&self, settings: &mut Settings, value: f64) {
        if value.is_nan() {
            return;
        }
        let v = self.spec().snap(value);
        match self.access {
            Access::F32(_, set) => *set(settings) = v as f32,
            Access::Bool(_, set) => *set(settings) = v >= 0.5,
            Access::Custom(_, set) => set(settings, v),
        }
    }

    /// Its kind, range and curve, as a third-party control has them too.
    pub fn spec(&self) -> ControlSpec {
        ControlSpec {
            kind: self.kind,
            min: self.min,
            max: self.max,
            curve: self.curve,
        }
    }

    /// The 0..1 position of `value` (clamped to the range) on the control's curve.
    pub fn to_norm(&self, value: f64) -> f64 {
        self.spec().to_norm(value)
    }

    /// The value at the 0..1 position `t` (clamped) of the control's curve: `min` and `max`
    /// exactly at the ends.
    pub fn from_norm(&self, t: f64) -> f64 {
        self.spec().from_norm(t)
    }

    /// The control's 0..1 position in `settings`.
    pub fn get_norm(&self, settings: &Settings) -> f64 {
        self.to_norm(self.get(settings))
    }

    /// Sets the control to the 0..1 position `t`.
    pub fn set_norm(&self, settings: &mut Settings, t: f64) {
        self.set(settings, self.from_norm(t));
    }

    /// Its value in the default settings.
    pub fn default_value(&self) -> f64 {
        self.get(&Settings::default())
    }
}

/// A control of the registry: an index into [`params`], valid in this build only (store the
/// [`key`](Self::key)).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ParamId(u16);

impl ParamId {
    /// The control with this key.
    pub fn from_key(key: &str) -> Option<ParamId> {
        PARAMS
            .iter()
            .position(|p| p.key == key)
            .map(|i| ParamId(i as u16))
    }

    pub fn param(self) -> &'static Param {
        &PARAMS[self.0 as usize]
    }

    pub fn key(self) -> &'static str {
        self.param().key
    }

    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// Every control, unit by unit in the order of the rack.
pub fn params() -> &'static [Param] {
    PARAMS
}

/// Every control's id, in the order of [`params`].
pub fn ids() -> impl Iterator<Item = ParamId> {
    (0..PARAMS.len()).map(|i| ParamId(i as u16))
}

/// The controls of `unit`, in the order of the table (the order of its jacks).
pub fn ids_of(unit: Unit) -> impl Iterator<Item = ParamId> {
    ids().filter(move |id| id.param().unit == unit)
}

/// A control of one module instance (docs/modular_rack.md 7.1, 7.2): the row of the table
/// ([`ParamId`]) and the instance (0 to [`MAX_COPIES`] - 1, `#1` to `#4`), which picks the
/// bank (`RackSettings::banks[inst]`). Like a [`ParamId`] it is valid in this build only:
/// store its [`key`](Self::key).
///
/// Keys: instance #1 keeps the control's key (`eq.band3.freq`, the frozen keys of `.rbr`
/// versions 1 and 2); instance `n` = 2 to 4 is `<unit>#n.<control>`
/// (`eq#2.band3.freq`). `eq#1.band3.freq` reads as `eq.band3.freq` and is never written.
/// `input.trim_db` has one instance (MASTER IN's, task-212).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ParamRef {
    id: ParamId,
    inst: u8,
}

impl ParamRef {
    /// Control `id` of instance `inst` (0 is #1); `None` past the unit's
    /// [`copies`](Unit::copies).
    pub fn new(id: ParamId, inst: u8) -> Option<ParamRef> {
        (usize::from(inst) < id.param().unit.copies()).then_some(ParamRef { id, inst })
    }

    /// Control `id` of instance #1: every control has one.
    pub const fn first(id: ParamId) -> ParamRef {
        ParamRef { id, inst: 0 }
    }

    pub fn id(self) -> ParamId {
        self.id
    }

    /// The instance: 0 is #1.
    pub fn inst(self) -> u8 {
        self.inst
    }

    pub fn param(self) -> &'static Param {
        self.id.param()
    }

    /// The control's value in its instance's bank of `banks`.
    pub fn get(self, banks: &[Settings; MAX_COPIES]) -> f64 {
        self.param().get(&banks[self.inst as usize])
    }

    /// Writes the control in its instance's bank of `banks` ([`Param::set`]).
    pub fn set(self, banks: &mut [Settings; MAX_COPIES], value: f64) {
        self.param().set(&mut banks[self.inst as usize], value);
    }

    /// The stable key: `eq.band3.freq` for #1, `eq#2.band3.freq` for #2.
    pub fn key(self) -> String {
        self.to_string()
    }

    /// The control with this key; `<unit>#1.<control>` is `<unit>.<control>`.
    pub fn from_key(key: &str) -> Option<ParamRef> {
        let Some((unit, tail)) = key.split_once('#') else {
            return ParamId::from_key(key).map(ParamRef::first);
        };
        let (n, rest) = tail.split_once('.')?;
        let inst = instance_number(n)?;
        let i = PARAMS.iter().position(|p| {
            p.unit.key() == unit
                && p.key
                    .strip_prefix(unit)
                    .and_then(|r| r.strip_prefix('.'))
                    .is_some_and(|r| r == rest)
        })?;
        ParamRef::new(ParamId(i as u16), inst)
    }
}

impl From<ParamId> for ParamRef {
    /// Instance #1.
    fn from(id: ParamId) -> Self {
        ParamRef::first(id)
    }
}

impl std::fmt::Display for ParamRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let p = self.param();
        if self.inst == 0 {
            return f.write_str(p.key);
        }
        let unit = p.unit.key();
        // the table's keys all start with `<unit>.` (the table test)
        write!(f, "{unit}#{}{}", self.inst + 1, &p.key[unit.len()..])
    }
}

/// The instance of the number `n` of a key's `#n` (one digit, 1 to [`MAX_COPIES`]): 0 for 1.
pub(super) fn instance_number(n: &str) -> Option<u8> {
    match n.as_bytes() {
        &[d @ b'1'..=b'9'] if usize::from(d - b'0') <= MAX_COPIES => Some(d - b'1'),
        _ => None,
    }
}

/// Every control of every instance: instance by instance (#1 first), each in the order of
/// [`params`].
pub fn refs() -> impl Iterator<Item = ParamRef> {
    (0..MAX_COPIES as u8).flat_map(|inst| ids().filter_map(move |id| ParamRef::new(id, inst)))
}

/// The controls of instance `inst` of `unit` (none past its [`copies`](Unit::copies)).
pub fn refs_of(unit: Unit, inst: u8) -> impl Iterator<Item = ParamRef> {
    ids_of(unit).filter_map(move |id| ParamRef::new(id, inst))
}

/// The state a CV input keeps between calls of [`apply_cv`]: whether its switch is toggled,
/// the step its stepped control holds. One per cable; [`CvHold::default`] (or
/// [`reset`](Self::reset)) when the cable is plugged in or the render starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CvHold {
    toggled: bool,
    step: Option<u8>,
}

impl CvHold {
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// The value of control `id` with a CV input ([`ControlSpec::apply_cv`]): `settings` holds the
/// front panel's position. Returns the value in the control's units, for [`Param::set`] on the
/// settings the audio uses.
pub fn apply_cv(settings: &Settings, id: ParamId, cv: f64, trim: f64, hold: &mut CvHold) -> f64 {
    let p = id.param();
    p.spec().apply_cv(p.get(settings), cv, trim, hold)
}

/// The control a CV cable goes into: a built-in one, or one of a third-party module. Like a
/// [`ParamRef`] it is valid in this build only, and an [`ExtParam`] in this rack only: files
/// store the keys (docs/third_party_modules.md 5.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CvTarget {
    Param(ParamRef),
    Ext(ExtParam),
}

impl CvTarget {
    /// The built-in control, if it is one.
    pub fn param(self) -> Option<ParamRef> {
        match self {
            CvTarget::Param(p) => Some(p),
            CvTarget::Ext(_) => None,
        }
    }

    /// The third-party control, if it is one.
    pub fn ext(self) -> Option<ExtParam> {
        match self {
            CvTarget::Param(_) => None,
            CvTarget::Ext(p) => Some(p),
        }
    }
}

impl From<ParamRef> for CvTarget {
    fn from(p: ParamRef) -> Self {
        CvTarget::Param(p)
    }
}

impl From<ParamId> for CvTarget {
    /// Instance #1's.
    fn from(id: ParamId) -> Self {
        ParamRef::first(id).into()
    }
}

impl From<ExtParam> for CvTarget {
    fn from(p: ExtParam) -> Self {
        CvTarget::Ext(p)
    }
}

/// A control of the third-party module in a slot of the rack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ExtParam {
    /// The slot: `ModuleRef::inst` of its module.
    pub slot: u8,
    pub control: ExtControl,
}

/// Which control of a third-party module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExtControl {
    /// Its ON switch, which every module has and none sees.
    Active,
    /// The control at this place of its list (`ExtInfo::controls`).
    Nth(u8),
}

fn ratio_to_t(ratio: f64) -> f64 {
    let ratio = ratio.clamp(1.0, CLASSCOMP_RATIO_INF as f64);
    for w in CLASSCOMP_RATIO_MARKS.windows(2) {
        let ((r0, t0), (r1, t1)) = (w[0], w[1]);
        if ratio <= r1 {
            let f = (ratio / r0).ln() / (r1 / r0).ln();
            return t0 + f * (t1 - t0);
        }
    }
    1.0
}

fn t_to_ratio(t: f64) -> f64 {
    // the top stop is ∞:1 exactly
    if t >= 0.999 {
        return CLASSCOMP_RATIO_INF as f64;
    }
    for w in CLASSCOMP_RATIO_MARKS.windows(2) {
        let ((r0, t0), (r1, t1)) = (w[0], w[1]);
        if t <= t1 {
            let f = (t - t0) / (t1 - t0);
            return r0 * (r1 / r0).powf(f);
        }
    }
    CLASSCOMP_RATIO_INF as f64
}

/// The step of `value` in `all`.
fn step_of<T: PartialEq>(all: &[T], value: T) -> f64 {
    all.iter().position(|x| *x == value).unwrap_or(0) as f64
}

const EQ_TARGETS: [EqTarget; 3] = [EqTarget::Stereo, EqTarget::Mid, EqTarget::Side];

/// A knob: an `f32` field, continuous.
macro_rules! knob {
    ($key:literal, $unit:ident, $label:literal, $min:expr, $max:expr, $curve:ident,
     $($f:tt)+) => {
        Param {
            key: $key,
            unit: Unit::$unit,
            label: $label,
            kind: Kind::Continuous,
            min: $min,
            max: $max,
            curve: Curve::$curve,
            access: Access::F32(|s| &s.$($f)+, |s| &mut s.$($f)+),
        }
    };
}

/// A switch: a `bool` field.
macro_rules! switch {
    ($key:literal, $unit:ident, $label:literal, $($f:tt)+) => {
        Param {
            key: $key,
            unit: Unit::$unit,
            label: $label,
            kind: Kind::Switch,
            min: 0.0,
            max: 1.0,
            curve: Curve::Linear,
            access: Access::Bool(|s| &s.$($f)+, |s| &mut s.$($f)+),
        }
    };
}

/// A selector: an enum field whose positions are the array `$all`.
macro_rules! stepped {
    ($key:literal, $unit:ident, $label:literal, $all:expr, $($f:tt)+) => {
        Param {
            key: $key,
            unit: Unit::$unit,
            label: $label,
            kind: Kind::Stepped { steps: $all.len() as u8 },
            min: 0.0,
            max: ($all.len() - 1) as f64,
            curve: Curve::Linear,
            access: Access::Custom(
                |s| step_of(&$all, s.$($f)+),
                |s, v| s.$($f)+ = $all[v as usize],
            ),
        }
    };
}

/// The five controls of EQ band `$i` (0-based field index), key `eq.band<n>`.
macro_rules! eq_band_rows {
    ($i:literal, $on:literal, $freq:literal, $gain:literal, $q:literal, $ms:literal,
     $k_on:literal, $k_freq:literal, $k_gain:literal, $k_q:literal, $k_ms:literal) => {
        [
            switch!($k_on, Eq, $on, eq.bands[$i].enabled),
            knob!($k_freq, Eq, $freq, 20.0, 20_000.0, Log, eq.bands[$i].freq),
            knob!(
                $k_gain,
                Eq,
                $gain,
                -12.0,
                12.0,
                Linear,
                eq.bands[$i].gain_db
            ),
            knob!($k_q, Eq, $q, 0.3, 10.0, Log, eq.bands[$i].q),
            stepped!($k_ms, Eq, $ms, EQ_TARGETS, eq.bands[$i].target),
        ]
    };
}

const EQ_BAND_ROWS: [[Param; 5]; 6] = [
    eq_band_rows!(
        0,
        "B1 ON",
        "B1 FREQ",
        "B1 GAIN",
        "B1 Q",
        "B1 M/S",
        "eq.band1.enabled",
        "eq.band1.freq",
        "eq.band1.gain_db",
        "eq.band1.q",
        "eq.band1.target"
    ),
    eq_band_rows!(
        1,
        "B2 ON",
        "B2 FREQ",
        "B2 GAIN",
        "B2 Q",
        "B2 M/S",
        "eq.band2.enabled",
        "eq.band2.freq",
        "eq.band2.gain_db",
        "eq.band2.q",
        "eq.band2.target"
    ),
    eq_band_rows!(
        2,
        "B3 ON",
        "B3 FREQ",
        "B3 GAIN",
        "B3 Q",
        "B3 M/S",
        "eq.band3.enabled",
        "eq.band3.freq",
        "eq.band3.gain_db",
        "eq.band3.q",
        "eq.band3.target"
    ),
    eq_band_rows!(
        3,
        "B4 ON",
        "B4 FREQ",
        "B4 GAIN",
        "B4 Q",
        "B4 M/S",
        "eq.band4.enabled",
        "eq.band4.freq",
        "eq.band4.gain_db",
        "eq.band4.q",
        "eq.band4.target"
    ),
    eq_band_rows!(
        4,
        "B5 ON",
        "B5 FREQ",
        "B5 GAIN",
        "B5 Q",
        "B5 M/S",
        "eq.band5.enabled",
        "eq.band5.freq",
        "eq.band5.gain_db",
        "eq.band5.q",
        "eq.band5.target"
    ),
    eq_band_rows!(
        5,
        "B6 ON",
        "B6 FREQ",
        "B6 GAIN",
        "B6 Q",
        "B6 M/S",
        "eq.band6.enabled",
        "eq.band6.freq",
        "eq.band6.gain_db",
        "eq.band6.q",
        "eq.band6.target"
    ),
];

/// The nine controls of LFO `$i` (0-based), keys `lfo.lfo<n>.*`, labels `<n> ...`.
macro_rules! lfo_rows {
    ($i:literal, $k_on:literal, $k_rate:literal, $k_sync:literal, $k_div:literal,
     $k_wave:literal, $k_level:literal, $k_phase:literal, $k_shuffle:literal, $k_lag:literal,
     $on:literal, $rate:literal, $sync:literal, $div:literal, $wave:literal, $level:literal,
     $phase:literal, $shuffle:literal, $lag:literal) => {
        [
            switch!($k_on, Lfo, $on, lfo.lfo[$i].on),
            knob!(
                $k_rate,
                Lfo,
                $rate,
                LFO_RATE_MIN_HZ as f64,
                LFO_RATE_MAX_HZ as f64,
                Log,
                lfo.lfo[$i].rate_hz
            ),
            switch!($k_sync, Lfo, $sync, lfo.lfo[$i].sync),
            Param {
                key: $k_div,
                unit: Unit::Lfo,
                label: $div,
                kind: Kind::Stepped {
                    steps: SYNC_DIVISIONS.len() as u8,
                },
                min: 0.0,
                max: (SYNC_DIVISIONS.len() - 1) as f64,
                curve: Curve::Linear,
                access: Access::Custom(
                    |s| f64::from(s.lfo.lfo[$i].division),
                    |s, v| s.lfo.lfo[$i].division = v as u8,
                ),
            },
            stepped!($k_wave, Lfo, $wave, Waveform::ALL, lfo.lfo[$i].waveform),
            knob!($k_level, Lfo, $level, 0.0, 1.0, Linear, lfo.lfo[$i].level),
            knob!(
                $k_phase,
                Lfo,
                $phase,
                0.0,
                360.0,
                Linear,
                lfo.lfo[$i].phase_deg
            ),
            knob!(
                $k_shuffle,
                Lfo,
                $shuffle,
                0.0,
                LFO_SHUFFLE_MAX as f64,
                Linear,
                lfo.lfo[$i].shuffle
            ),
            knob!($k_lag, Lfo, $lag, 0.0, 1.0, Linear, lfo.lfo[$i].lag),
        ]
    };
}

const LFO_ROWS: [[Param; 9]; 2] = [
    lfo_rows!(
        0,
        "lfo.lfo1.on",
        "lfo.lfo1.rate_hz",
        "lfo.lfo1.sync",
        "lfo.lfo1.division",
        "lfo.lfo1.waveform",
        "lfo.lfo1.level",
        "lfo.lfo1.phase_deg",
        "lfo.lfo1.shuffle",
        "lfo.lfo1.lag",
        "1 ON",
        "1 RATE",
        "1 SYNC",
        "1 DIV",
        "1 WAVE",
        "1 LEVEL",
        "1 PHASE",
        "1 SHUFFLE",
        "1 LAG"
    ),
    lfo_rows!(
        1,
        "lfo.lfo2.on",
        "lfo.lfo2.rate_hz",
        "lfo.lfo2.sync",
        "lfo.lfo2.division",
        "lfo.lfo2.waveform",
        "lfo.lfo2.level",
        "lfo.lfo2.phase_deg",
        "lfo.lfo2.shuffle",
        "lfo.lfo2.lag",
        "2 ON",
        "2 RATE",
        "2 SYNC",
        "2 DIV",
        "2 WAVE",
        "2 LEVEL",
        "2 PHASE",
        "2 SHUFFLE",
        "2 LAG"
    ),
];

/// The table. Ranges and curves are the front panel's (crates/orb-ui/src/masterrack.rs and
/// masterrack/*.rs); keys never change once added.
static PARAMS: &[Param] = &[
    // ORB-LFO2000 (task-191: its controls; task-194: their rows)
    LFO_ROWS[0][0],
    LFO_ROWS[0][1],
    LFO_ROWS[0][2],
    LFO_ROWS[0][3],
    LFO_ROWS[0][4],
    LFO_ROWS[0][5],
    LFO_ROWS[0][6],
    LFO_ROWS[0][7],
    LFO_ROWS[0][8],
    LFO_ROWS[1][0],
    LFO_ROWS[1][1],
    LFO_ROWS[1][2],
    LFO_ROWS[1][3],
    LFO_ROWS[1][4],
    LFO_ROWS[1][5],
    LFO_ROWS[1][6],
    LFO_ROWS[1][7],
    LFO_ROWS[1][8],
    knob!("lfo.cross", Lfo, "2>1 RATE", -1.0, 1.0, Linear, lfo.cross),
    // INPUT
    knob!(
        "input.trim_db",
        Input,
        "TRIM",
        INPUT_TRIM_MIN_DB as f64,
        INPUT_TRIM_MAX_DB as f64,
        Linear,
        input_trim_db
    ),
    // ORB-EQ1: SUB CLEAN at its input (task-235: the keys of SUB CLEAN's module, `sub_clean.*`,
    // became these, at the same place in the table)
    switch!("eq.sub_clean.enabled", Eq, "SUB ON", sub_clean.enabled),
    knob!(
        "eq.sub_clean.cutoff_hz",
        Eq,
        "SUB CUTOFF",
        20.0,
        40.0,
        Linear,
        sub_clean.cutoff_hz
    ),
    switch!("eq.enabled", Eq, "ON", eq.enabled),
    switch!("eq.low_cut.enabled", Eq, "LC ON", eq.low_cut.enabled),
    knob!(
        "eq.low_cut.freq",
        Eq,
        "LC FREQ",
        20.0,
        400.0,
        Log,
        eq.low_cut.freq
    ),
    switch!("eq.low_cut.steep", Eq, "LC 24DB", eq.low_cut.steep),
    switch!("eq.high_cut.enabled", Eq, "HC ON", eq.high_cut.enabled),
    knob!(
        "eq.high_cut.freq",
        Eq,
        "HC FREQ",
        3_000.0,
        20_000.0,
        Log,
        eq.high_cut.freq
    ),
    switch!("eq.high_cut.steep", Eq, "HC 24DB", eq.high_cut.steep),
    EQ_BAND_ROWS[0][0],
    EQ_BAND_ROWS[0][1],
    EQ_BAND_ROWS[0][2],
    EQ_BAND_ROWS[0][3],
    EQ_BAND_ROWS[0][4],
    EQ_BAND_ROWS[1][0],
    EQ_BAND_ROWS[1][1],
    EQ_BAND_ROWS[1][2],
    EQ_BAND_ROWS[1][3],
    EQ_BAND_ROWS[1][4],
    EQ_BAND_ROWS[2][0],
    EQ_BAND_ROWS[2][1],
    EQ_BAND_ROWS[2][2],
    EQ_BAND_ROWS[2][3],
    EQ_BAND_ROWS[2][4],
    EQ_BAND_ROWS[3][0],
    EQ_BAND_ROWS[3][1],
    EQ_BAND_ROWS[3][2],
    EQ_BAND_ROWS[3][3],
    EQ_BAND_ROWS[3][4],
    EQ_BAND_ROWS[4][0],
    EQ_BAND_ROWS[4][1],
    EQ_BAND_ROWS[4][2],
    EQ_BAND_ROWS[4][3],
    EQ_BAND_ROWS[4][4],
    EQ_BAND_ROWS[5][0],
    EQ_BAND_ROWS[5][1],
    EQ_BAND_ROWS[5][2],
    EQ_BAND_ROWS[5][3],
    EQ_BAND_ROWS[5][4],
    knob!(
        "eq.output_db",
        Eq,
        "OUTPUT",
        -12.0,
        12.0,
        Linear,
        eq.output_db
    ),
    // STEREO
    switch!("stereo.enabled", Stereo, "ON", stereo.enabled),
    switch!(
        "stereo.bass_mono",
        Stereo,
        "MONO ON",
        stereo.bass_mono_enabled
    ),
    knob!(
        "stereo.bass_mono_hz",
        Stereo,
        "MONO FREQ",
        60.0,
        200.0,
        Linear,
        stereo.bass_mono_freq
    ),
    knob!(
        "stereo.width",
        Stereo,
        "WIDTH",
        0.0,
        2.0,
        Linear,
        stereo.width
    ),
    // ORB-Vinyl
    switch!("vinyl.enabled", Vinyl, "ON", vinyl.enabled),
    stepped!(
        "vinyl.cartridge",
        Vinyl,
        "CARTRIDGE",
        Cartridge::ALL,
        vinyl.cartridge
    ),
    switch!("vinyl.rpm45", Vinyl, "45 RPM", vinyl.rpm45),
    knob!(
        "vinyl.crackle",
        Vinyl,
        "CRACKLE",
        0.0,
        1.0,
        Linear,
        vinyl.crackle
    ),
    knob!(
        "vinyl.density",
        Vinyl,
        "DENSITY",
        0.0,
        1.0,
        Linear,
        vinyl.density
    ),
    knob!("vinyl.hiss", Vinyl, "HISS", 0.0, 1.0, Linear, vinyl.hiss),
    knob!(
        "vinyl.rumble",
        Vinyl,
        "RUMBLE",
        0.0,
        1.0,
        Linear,
        vinyl.rumble
    ),
    knob!("vinyl.wow", Vinyl, "WOW", 0.0, 1.0, Linear, vinyl.wow),
    knob!(
        "vinyl.flutter",
        Vinyl,
        "FLUTTER",
        0.0,
        1.0,
        Linear,
        vinyl.flutter
    ),
    knob!("vinyl.wear", Vinyl, "WEAR", 0.0, 1.0, Linear, vinyl.wear),
    knob!("vinyl.mix", Vinyl, "MIX", 0.0, 1.0, Linear, vinyl.mix),
    // F38-BCSH
    switch!("bitcrush.enabled", Bitcrush, "ON", bitcrush.enabled),
    stepped!(
        "bitcrush.mode",
        Bitcrush,
        "MODE",
        CrushMode::ALL,
        bitcrush.mode
    ),
    knob!(
        "bitcrush.rate",
        Bitcrush,
        "RATE",
        0.0,
        1.0,
        Linear,
        bitcrush.rate
    ),
    knob!(
        "bitcrush.bits",
        Bitcrush,
        "BITS",
        1.0,
        16.0,
        Linear,
        bitcrush.bits
    ),
    knob!(
        "bitcrush.mix",
        Bitcrush,
        "MIX",
        0.0,
        1.0,
        Linear,
        bitcrush.mix
    ),
    knob!(
        "bitcrush.level_db",
        Bitcrush,
        "LEVEL",
        -24.0,
        6.0,
        Linear,
        bitcrush.level_db
    ),
    // ORB-Rotary
    switch!("rotary.enabled", Rotary, "ON", rotary.enabled),
    knob!(
        "rotary.slow_trim",
        Rotary,
        "SLOW TRIM",
        -1.0,
        1.0,
        Linear,
        rotary.slow_trim
    ),
    Param {
        key: "rotary.fast",
        unit: Unit::Rotary,
        label: "FAST",
        kind: Kind::Switch,
        min: 0.0,
        max: 1.0,
        curve: Curve::Linear,
        access: Access::Custom(
            |s| f64::from(u8::from(s.rotary.speed == RotorSpeed::Fast)),
            |s, v| {
                s.rotary.speed = if v >= 0.5 {
                    RotorSpeed::Fast
                } else {
                    RotorSpeed::Slow
                }
            },
        ),
    },
    knob!(
        "rotary.fast_trim",
        Rotary,
        "FAST TRIM",
        -1.0,
        1.0,
        Linear,
        rotary.fast_trim
    ),
    switch!("rotary.stop", Rotary, "STOP", rotary.stop),
    Param {
        key: "rotary.auto_s",
        unit: Unit::Rotary,
        label: "AUTO",
        kind: Kind::Continuous,
        min: ROTARY_AUTO_OFF_S as f64,
        max: AUTO_MAX_S as f64,
        curve: Curve::Linear,
        access: Access::Custom(
            |s| match s.rotary.auto_s {
                a if a > 0.0 => a.clamp(AUTO_MIN_S, AUTO_MAX_S) as f64,
                _ => ROTARY_AUTO_OFF_S as f64,
            },
            |s, v| {
                s.rotary.auto_s = if v < ROTARY_AUTO_OFF_BELOW_S as f64 {
                    0.0
                } else {
                    (v as f32).clamp(AUTO_MIN_S, AUTO_MAX_S)
                }
            },
        ),
    },
    knob!(
        "rotary.drive",
        Rotary,
        "DRIVE",
        0.0,
        1.0,
        Linear,
        rotary.drive
    ),
    switch!("rotary.crunch", Rotary, "CRUNCH", rotary.crunch),
    knob!(
        "rotary.xover_hz",
        Rotary,
        "X-OVER",
        200.0,
        2_000.0,
        Log,
        rotary.xover_hz
    ),
    knob!(
        "rotary.accel",
        Rotary,
        "ACCEL",
        0.0,
        1.0,
        Linear,
        rotary.accel
    ),
    knob!(
        "rotary.doppler",
        Rotary,
        "DOPPLER",
        0.0,
        1.0,
        Linear,
        rotary.doppler
    ),
    knob!(
        "rotary.blend",
        Rotary,
        "BLEND",
        0.0,
        1.0,
        Linear,
        rotary.blend
    ),
    knob!(
        "rotary.mic_distance",
        Rotary,
        "MIC DIST",
        0.0,
        1.0,
        Linear,
        rotary.mic_distance
    ),
    knob!(
        "rotary.mix",
        Rotary,
        "DRY/WET",
        0.0,
        1.0,
        Linear,
        rotary.mix
    ),
    knob!(
        "rotary.volume_db",
        Rotary,
        "VOLUME",
        -24.0,
        12.0,
        Linear,
        rotary.volume_db
    ),
    // SATURATION
    switch!("saturation.enabled", Saturation, "ON", saturation.enabled),
    knob!(
        "saturation.drive",
        Saturation,
        "DRIVE",
        0.0,
        10.0,
        Linear,
        saturation.drive
    ),
    knob!(
        "saturation.warmth",
        Saturation,
        "WARMTH",
        0.0,
        1.0,
        Linear,
        saturation.warmth
    ),
    knob!(
        "saturation.mix",
        Saturation,
        "MIX",
        0.0,
        1.0,
        Linear,
        saturation.mix
    ),
    // COMPRESSOR
    switch!("compressor.enabled", Compressor, "ON", compressor.enabled),
    knob!(
        "compressor.threshold_db",
        Compressor,
        "THRESHOLD",
        -30.0,
        0.0,
        Linear,
        compressor.threshold_db
    ),
    knob!(
        "compressor.ratio",
        Compressor,
        "RATIO",
        1.0,
        10.0,
        Log,
        compressor.ratio
    ),
    knob!(
        "compressor.attack_ms",
        Compressor,
        "ATTACK",
        0.1,
        100.0,
        Log,
        compressor.attack_ms
    ),
    Param {
        key: "compressor.release_ms",
        unit: Unit::Compressor,
        label: "RELEASE",
        kind: Kind::Continuous,
        min: 20.0,
        max: 1_500.0,
        curve: Curve::Log,
        access: Access::Custom(
            |s| match s.compressor.release_ms {
                r if r < 0.0 => COMPRESSOR_AUTO_KNOB_MS,
                r => r as f64,
            },
            // locked while AUTO is on
            |s, v| {
                if s.compressor.release_ms >= 0.0 {
                    s.compressor.release_ms = v as f32;
                }
            },
        ),
    },
    Param {
        key: "compressor.release_auto",
        unit: Unit::Compressor,
        label: "AUTO REL",
        kind: Kind::Switch,
        min: 0.0,
        max: 1.0,
        curve: Curve::Linear,
        access: Access::Custom(
            |s| f64::from(u8::from(s.compressor.release_ms < 0.0)),
            |s, v| {
                let auto = v >= 0.5;
                if auto != (s.compressor.release_ms < 0.0) {
                    s.compressor.release_ms = if auto {
                        -1.0
                    } else {
                        COMPRESSOR_AUTO_KNOB_MS as f32
                    };
                }
            },
        ),
    },
    knob!(
        "compressor.knee_db",
        Compressor,
        "KNEE",
        0.0,
        12.0,
        Linear,
        compressor.knee_db
    ),
    knob!(
        "compressor.makeup_db",
        Compressor,
        "MAKE-UP",
        0.0,
        15.0,
        Linear,
        compressor.makeup_db
    ),
    knob!(
        "compressor.mix",
        Compressor,
        "MIX",
        0.0,
        1.0,
        Linear,
        compressor.mix
    ),
    switch!(
        "compressor.sidechain_hpf",
        Compressor,
        "SC HPF",
        compressor.sidechain_hpf
    ),
    knob!(
        "compressor.sidechain_hz",
        Compressor,
        "SC FREQ",
        20.0,
        300.0,
        Log,
        compressor.sidechain_hz
    ),
    // ORB-ClassComp
    switch!("classcomp.enabled", ClassComp, "ON", classcomp.enabled),
    knob!(
        "classcomp.input_db",
        ClassComp,
        "INPUT",
        -12.0,
        12.0,
        Linear,
        classcomp.input_db
    ),
    knob!(
        "classcomp.threshold_db",
        ClassComp,
        "THRESHOLD",
        -36.0,
        0.0,
        Linear,
        classcomp.threshold_db
    ),
    switch!(
        "classcomp.soft_knee",
        ClassComp,
        "SOFT KNEE",
        classcomp.soft_knee
    ),
    knob!(
        "classcomp.ratio",
        ClassComp,
        "RATIO",
        1.0,
        CLASSCOMP_RATIO_INF as f64,
        ClassCompRatio,
        classcomp.ratio
    ),
    stepped!(
        "classcomp.key",
        ClassComp,
        "KEY",
        KeySource::ALL,
        classcomp.key
    ),
    switch!(
        "classcomp.sidechain",
        ClassComp,
        "KEY HPF",
        classcomp.sidechain
    ),
    switch!("classcomp.solo", ClassComp, "SOLO", classcomp.solo),
    knob!(
        "classcomp.attack_ms",
        ClassComp,
        "ATTACK",
        0.1,
        100.0,
        Log,
        classcomp.attack_ms
    ),
    knob!(
        "classcomp.release_ms",
        ClassComp,
        "RELEASE",
        10.0,
        1_000.0,
        Log,
        classcomp.release_ms
    ),
    switch!(
        "classcomp.adapt_release",
        ClassComp,
        "ADAPT",
        classcomp.adapt_release
    ),
    knob!(
        "classcomp.output_db",
        ClassComp,
        "OUTPUT",
        -12.0,
        24.0,
        Linear,
        classcomp.output_db
    ),
    // ORB-LIMAX
    switch!("limiter.enabled", Limiter, "ON", limiter.enabled),
    knob!(
        "limiter.boost_db",
        Limiter,
        "BOOST",
        0.0,
        12.0,
        Linear,
        limiter.boost_db
    ),
    knob!(
        "limiter.ceiling_db",
        Limiter,
        "CEILING",
        -3.0,
        -0.1,
        Linear,
        limiter.ceiling_db
    ),
    knob!(
        "limiter.release_ms",
        Limiter,
        "RELEASE",
        10.0,
        200.0,
        Log,
        limiter.release_ms
    ),
    switch!("limiter.true_peak", Limiter, "TRUE PEAK", limiter.true_peak),
    switch!("limiter.soft_clip", Limiter, "SOFT CLIP", limiter.soft_clip),
    knob!(
        "limiter.soft_clip_amount",
        Limiter,
        "CLIP AMT",
        0.0,
        1.0,
        Linear,
        limiter.soft_clip_amount
    ),
    // the 4-channel mixer (task-213, docs/modular_rack.md 1.5): appended, keys never change
    knob!(
        "mixer.ch1.level_db",
        Mixer,
        "1 LEVEL",
        MIXER_OFF_DB as f64,
        MIXER_MAX_DB as f64,
        Linear,
        mixer.ch[0].level_db
    ),
    knob!(
        "mixer.ch1.pan",
        Mixer,
        "1 PAN",
        -1.0,
        1.0,
        Linear,
        mixer.ch[0].pan
    ),
    knob!(
        "mixer.ch2.level_db",
        Mixer,
        "2 LEVEL",
        MIXER_OFF_DB as f64,
        MIXER_MAX_DB as f64,
        Linear,
        mixer.ch[1].level_db
    ),
    knob!(
        "mixer.ch2.pan",
        Mixer,
        "2 PAN",
        -1.0,
        1.0,
        Linear,
        mixer.ch[1].pan
    ),
    knob!(
        "mixer.ch3.level_db",
        Mixer,
        "3 LEVEL",
        MIXER_OFF_DB as f64,
        MIXER_MAX_DB as f64,
        Linear,
        mixer.ch[2].level_db
    ),
    knob!(
        "mixer.ch3.pan",
        Mixer,
        "3 PAN",
        -1.0,
        1.0,
        Linear,
        mixer.ch[2].pan
    ),
    knob!(
        "mixer.ch4.level_db",
        Mixer,
        "4 LEVEL",
        MIXER_OFF_DB as f64,
        MIXER_MAX_DB as f64,
        Linear,
        mixer.ch[3].level_db
    ),
    knob!(
        "mixer.ch4.pan",
        Mixer,
        "4 PAN",
        -1.0,
        1.0,
        Linear,
        mixer.ch[3].pan
    ),
    // MASTER IN's PAD (task-268): added last, so the keys before it keep their places
    switch!("input.pad", Input, "PAD", input_pad),
];

#[cfg(test)]
mod tests;
