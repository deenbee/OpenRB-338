//! The third-party modules of a `.rbr` file of version 5 (docs/third_party_modules.md 5.2 to
//! 5.4). The engine knows slots, port and control numbers; the file knows ids and keys.
//! [`RackModules`] is what joins them, and what keeps of the file everything the app does not
//! understand: a module that is not installed keeps its table as it was read.
//!
//! A module runs ([`ModuleState::Installed`]) or is missing ([`ModuleState::Missing`]); a
//! missing one is in the patch with no latency and no instance, so it passes its main input on.
//! **Make instances only for installed ones.**

use std::collections::BTreeMap;

use orb_engine::master_rack::params::{ControlSpec, Curve, ExtControl, ExtParam, Kind};
use orb_engine::master_rack::{
    CvSource, EXT_SLOTS, ExtId, ExtSettings, ExtShape, MAX_COPIES, MAX_EXT_CONTROLS,
    MAX_EXT_OUTPUTS, MAX_MODULES, ModuleKind, ModuleRef, PortRef, RackPatch, RackSettings,
};
use orb_modules::manifest::{self, Control, ControlKind, Manifest, RESERVED_VENDORS};
use orb_modules::{Registry, Unavailable};
use toml::{Table, Value};

use super::{CableReport, RackCvTrims};

#[cfg(test)]
mod tests;

/// The ids of modules that are not installed: past any index of a registry.
const NOT_INSTALLED_IDS: u32 = 1 << 31;
/// The most inputs a module's port list is read with.
const MAX_INPUTS: usize = 4;
/// The key of the ON switch as a CV target.
const ACTIVE: &str = "active";

/// A module's version.
pub type Version = (u32, u32, u32);

/// Why a module of the file does not run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    NotInstalled,
    /// Another major version (for 0.x, another 0.x) is installed, or the file's version is no
    /// version.
    OtherVersion,
    /// The installed one has an error.
    Broken,
    /// The file has a cable on a port the installed one does not have.
    Ports,
    /// With the installed one's latency the file's cables would delay too much.
    Latency,
}

/// Whether a module of the rack runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModuleState {
    Installed,
    /// It passes the audio; `installed` is the version there is, if one is.
    Missing {
        why: Why,
        installed: Option<Version>,
    },
}

/// A module the file wants and that does not run, for the message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingModule {
    pub id: String,
    /// The version that saved it; empty when the file has none.
    pub version: String,
    pub installed: Option<Version>,
    pub why: Why,
}

impl std::fmt::Display for MissingModule {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.id)?;
        if !self.version.is_empty() {
            write!(f, " {}", self.version)?;
        }
        if let Some(v) = self.installed {
            let v = version_text(v);
            match self.why {
                Why::Broken => write!(f, " ({v} is installed and has an error)")?,
                Why::Ports => write!(f, " ({v} is installed, without a cabled port)")?,
                Why::Latency => write!(f, " ({v} is installed, its latency does not fit)")?,
                _ => write!(f, " ({v} is installed)")?,
            }
        } else if self.why == Why::Broken {
            f.write_str(" (the installed one has an error)")?;
        }
        Ok(())
    }
}

/// A control of a module of the file, by its number in the engine.
#[derive(Clone, Debug, PartialEq)]
struct Named {
    key: String,
    /// The installed manifest's; none for a missing module.
    control: Option<Control>,
}

/// A third-party module of a rack: its keys, and what the file held of it.
#[derive(Clone, Debug, PartialEq)]
pub struct SavedModule {
    pub id: String,
    /// 0 is #1.
    pub copy: u8,
    /// The name for its plate and for messages.
    pub name: String,
    /// The version it runs, or the one the file wants (empty when the file has none).
    pub version: String,
    pub state: ModuleState,
    module: ExtId,
    inputs: Vec<String>,
    outputs: Vec<String>,
    controls: Vec<Named>,
    /// Its table of the file, as read.
    table: Table,
    /// The `[[cv]]` tables of the cables into it, as read: their colors and unknown keys.
    cables: Vec<(CvSource, Table)>,
    /// The `[[cv]]` tables of cables into controls the installed version has no jack for.
    kept_cables: Vec<(CvSource, Table)>,
    /// The `cv_trim` entries of such controls.
    kept_trims: BTreeMap<String, Value>,
}

impl SavedModule {
    /// Its instance key: `acme.tapedelay`, `acme.tapedelay#2`.
    pub fn key(&self) -> String {
        match self.copy {
            0 => self.id.clone(),
            n => format!("{}#{}", self.id, n + 1),
        }
    }

    /// Its name with the copy's number: `Tape Delay #2`.
    pub fn title(&self) -> String {
        match self.copy {
            0 => self.name.clone(),
            n => format!("{} #{}", self.name, n + 1),
        }
    }

    fn port(&self, name: &str, output: bool) -> Option<u8> {
        let list = if output { &self.outputs } else { &self.inputs };
        list.iter().position(|k| k == name).map(|p| p as u8)
    }

    fn control_key(&self, control: ExtControl) -> Option<&str> {
        match control {
            ExtControl::Active => Some(ACTIVE),
            ExtControl::Nth(k) => self.controls.get(usize::from(k)).map(|c| c.key.as_str()),
        }
    }

    /// The CV target of the control `key`: none when the installed version has no jack for it.
    /// A missing module takes any key.
    fn target(&mut self, key: &str) -> Option<ExtControl> {
        if key == ACTIVE {
            return Some(ExtControl::Active);
        }
        if let Some(k) = self.controls.iter().position(|c| c.key == key) {
            let jack = self.controls[k].control.as_ref().is_none_or(|c| c.cv);
            return jack.then_some(ExtControl::Nth(k as u8));
        }
        let free = self.controls.len() < MAX_EXT_CONTROLS;
        if self.state == ModuleState::Installed || !free || !is_control_key(key) {
            return None;
        }
        self.controls.push(Named {
            key: key.into(),
            control: None,
        });
        Some(ExtControl::Nth(self.controls.len() as u8 - 1))
    }

    /// The table to write, for the panel `settings` of its slot.
    fn to_table(&self, settings: Option<&ExtSettings>) -> Table {
        let mut t = self.table.clone();
        let Some(settings) = settings.filter(|_| self.state == ModuleState::Installed) else {
            return t;
        };
        let keys = |k: &[String]| Value::Array(k.iter().cloned().map(Value::String).collect());
        t.insert("name".into(), Value::String(self.name.clone()));
        t.insert("module_version".into(), Value::String(self.version.clone()));
        t.insert("inputs".into(), keys(&self.inputs));
        t.insert("outputs".into(), keys(&self.outputs));
        t.insert(ACTIVE.into(), Value::Boolean(settings.active));
        let mut controls = match t.remove("controls") {
            Some(Value::Table(c)) => c,
            _ => Table::new(),
        };
        for (named, &now) in self.controls.iter().zip(&settings.controls) {
            let Some(c) = &named.control else { continue };
            let spec = spec(c);
            let now = spec.snap(now);
            // the file's own value stays while it still reads as the one the rack has: a
            // value out of this version's range, or a step it does not know, is kept
            let kept = controls
                .get(&named.key)
                .is_some_and(|raw| read_value(c, raw).map_or(default_value(c), |(v, _)| v) == now);
            if !kept {
                controls.insert(named.key.clone(), write_value(c, now));
            }
        }
        t.insert("controls".into(), Value::Table(controls));
        t
    }
}

/// The third-party modules of a rack, by slot.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RackModules(BTreeMap<u8, SavedModule>);

impl RackModules {
    /// The module `m` of `patch`, if it is a third-party one these know. An entry left of a
    /// module that was removed is not taken for another in its slot.
    pub fn get(&self, patch: &RackPatch, m: ModuleRef) -> Option<&SavedModule> {
        if m != ModuleRef::ext(m.inst) {
            return None;
        }
        let place = patch.ext(m.inst)?;
        self.0
            .get(&m.inst)
            .filter(|s| s.module == place.shape.module() && s.copy == place.copy)
    }

    /// The third-party modules of `patch`, top to bottom.
    pub fn of<'a>(
        &'a self,
        patch: &'a RackPatch,
    ) -> impl Iterator<Item = (ModuleRef, &'a SavedModule)> + 'a {
        let modules = patch.modules().iter();
        modules.filter_map(|&m| Some((m, self.get(patch, m)?)))
    }

    /// Notes the installed module `manifest` that was put into `patch` as `m` (by
    /// [`RackSettings::insert_ext`] with a shape of [`shape_of`]).
    pub fn add(&mut self, patch: &RackPatch, m: ModuleRef, manifest: &Manifest) -> bool {
        let Some(place) = patch.ext(m.inst).filter(|_| m == ModuleRef::ext(m.inst)) else {
            return false;
        };
        let module = place.shape.module();
        let new = installed(manifest, module, place.copy, Table::new());
        self.0.insert(m.inst, new);
        true
    }
}

/// The engine's shape of the installed module `manifest`, the `index`-th of its registry.
pub fn shape_of(index: usize, manifest: &Manifest) -> Option<ExtShape> {
    ExtShape::new(
        ExtId(index as u32),
        manifest.inputs.len(),
        manifest.outputs.len(),
        manifest.latency as usize,
    )
}

/// The engine's description of a control of a manifest.
pub fn spec(control: &Control) -> ControlSpec {
    match &control.kind {
        ControlKind::Continuous {
            min, max, curve, ..
        } => ControlSpec {
            kind: Kind::Continuous,
            min: *min,
            max: *max,
            curve: match curve {
                manifest::Curve::Linear => Curve::Linear,
                manifest::Curve::Log => Curve::Log,
            },
        },
        ControlKind::Switch { .. } => ControlSpec::SWITCH,
        ControlKind::Stepped { steps, .. } => ControlSpec {
            kind: Kind::Stepped {
                steps: steps.len() as u8,
            },
            min: 0.0,
            max: steps.len().saturating_sub(1) as f64,
            curve: Curve::Linear,
        },
    }
}

fn default_value(c: &Control) -> f64 {
    match &c.kind {
        ControlKind::Continuous { default, .. } => *default,
        ControlKind::Switch { default } => f64::from(u8::from(*default)),
        ControlKind::Stepped { default, .. } => *default as f64,
    }
}

/// A file's value of a control, in its range, and whether it was clamped into it; none for one
/// of the wrong type or a step that is not there.
fn read_value(c: &Control, raw: &Value) -> Option<(f64, bool)> {
    match &c.kind {
        ControlKind::Continuous { .. } => {
            let v = match raw {
                Value::Float(f) => *f,
                Value::Integer(i) => *i as f64,
                _ => return None,
            };
            v.is_finite().then(|| {
                let snapped = spec(c).snap(v);
                (snapped, snapped != v)
            })
        }
        ControlKind::Switch { .. } => raw.as_bool().map(|b| (f64::from(u8::from(b)), false)),
        ControlKind::Stepped { steps, .. } => {
            let name = raw.as_str()?;
            let k = steps.iter().position(|s| s == name)?;
            Some((k as f64, false))
        }
    }
}

fn write_value(c: &Control, v: f64) -> Value {
    match &c.kind {
        ControlKind::Continuous { .. } => Value::Float(v),
        ControlKind::Switch { .. } => Value::Boolean(v >= 0.5),
        ControlKind::Stepped { steps, .. } => {
            Value::String(steps.get(v as usize).cloned().unwrap_or_default())
        }
    }
}

fn is_control_key(key: &str) -> bool {
    (1..=32).contains(&key.len())
        && key.starts_with(|c: char| c.is_ascii_lowercase())
        && key
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// The id and the copy of a third-party instance key; `#1` reads as the plain key.
pub(super) fn parse_key(key: &str) -> Option<(&str, u8)> {
    let (id, copy) = match key.split_once('#') {
        None => (key, 0),
        Some((id, n)) => match n.as_bytes() {
            &[d @ b'1'..=b'9'] if usize::from(d - b'0') <= MAX_COPIES => (id, d - b'1'),
            _ => return None,
        },
    };
    let vendor = id.split('.').next().unwrap_or_default();
    (manifest::is_id(id) && !RESERVED_VENDORS.contains(&vendor)).then_some((id, copy))
}

fn version_text((a, b, c): Version) -> String {
    format!("{a}.{b}.{c}")
}

fn parse_version(text: &str) -> Option<Version> {
    let mut parts = text.split('.').map(|p| {
        let digits = !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit());
        digits.then(|| p.parse::<u32>().ok()).flatten()
    });
    let v = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(v)
}

/// Whether a file saved by version `saved` runs with `installed`.
fn compatible(saved: Version, installed: Version) -> bool {
    saved.0 == installed.0 && (saved.0 != 0 || saved.1 == installed.1)
}

/// A text of the file as a plate shows it: one line of at most 24 characters.
fn shown(text: &str) -> String {
    let odd = |c: char| {
        c.is_control()
            || matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}')
            || matches!(
                c,
                '\u{2066}'..='\u{2069}' | '\u{61c}' | '\u{2028}' | '\u{2029}'
            )
    };
    let text: String = text.chars().filter(|&c| !odd(c)).take(24).collect();
    text.trim().into()
}

fn installed(m: &Manifest, module: ExtId, copy: u8, table: Table) -> SavedModule {
    let keys = |p: &[manifest::Port]| p.iter().map(|p| p.key.clone()).collect();
    SavedModule {
        id: m.id.clone(),
        copy,
        name: m.name.clone(),
        version: version_text(m.version),
        state: ModuleState::Installed,
        module,
        inputs: keys(&m.inputs),
        outputs: keys(&m.outputs),
        controls: m
            .controls
            .iter()
            .map(|c| Named {
                key: c.key.clone(),
                control: Some(c.clone()),
            })
            .collect(),
        table,
        cables: Vec::new(),
        kept_cables: Vec::new(),
        kept_trims: BTreeMap::new(),
    }
}

/// The names the file's `audio` cables give the ports of each instance, inputs and outputs, in
/// the order they come. No more than one past what a module can have: with that many, no
/// installed module has them all.
type Cabled<'a> = BTreeMap<(&'a str, u8), [Vec<&'a str>; 2]>;

/// Reads the cables once, whatever the number of modules that ask.
fn cabled_ports(audio: Option<&Value>) -> Cabled<'_> {
    let mut all = Cabled::new();
    for cable in audio.and_then(Value::as_array).into_iter().flatten() {
        for (side, end, max) in [(0, "to", MAX_INPUTS), (1, "from", MAX_EXT_OUTPUTS)] {
            let key = cable.get(end).and_then(Value::as_str);
            if let Some((instance, port)) = key.and_then(|k| k.rsplit_once('.'))
                && let Some(instance) = parse_key(instance)
            {
                let names = &mut all.entry(instance).or_default()[side];
                if names.len() <= max && !names.contains(&port) {
                    names.push(port);
                }
            }
        }
    }
    all
}

/// The ports of a missing module: the table's list, else those its cables name.
fn listed_ports(table: &Table, key: &str, cabled: &[&str], max: usize) -> Vec<String> {
    let own = |name: &str| String::from(name);
    match table.get(key).and_then(Value::as_array) {
        Some(list) => {
            let names = list.iter().filter_map(Value::as_str);
            names.take(max).map(own).collect()
        }
        None => cabled.iter().take(max).copied().map(own).collect(),
    }
}

/// What the reader puts the third-party modules of a file into.
pub(super) struct Reading<'a> {
    registry: &'a Registry,
    root: &'a Table,
    /// Installed modules with latency are taken as missing: their cables did not fit.
    no_latency: bool,
    /// The ids of the modules of the file that are not installed.
    absent: BTreeMap<String, u32>,
    /// The ports the cables name, read when the first module is looked up.
    cabled: Option<Cabled<'a>>,
    pub modules: RackModules,
}

impl<'a> Reading<'a> {
    pub fn new(registry: &'a Registry, root: &'a Table, no_latency: bool) -> Self {
        Self {
            registry,
            root,
            no_latency,
            absent: BTreeMap::new(),
            cabled: None,
            modules: RackModules::default(),
        }
    }

    /// Puts the instance `key` of `rack` at the bottom of `patch`; false when it cannot be.
    pub fn place(&mut self, patch: &mut RackPatch, key: &str) -> bool {
        let Some((id, copy)) = parse_key(key) else {
            return false;
        };
        // a full rack takes nothing more, so nothing more of the file is looked up for it
        if patch.len() >= MAX_MODULES
            || self
                .modules
                .0
                .values()
                .any(|s| s.id == id && s.copy == copy)
        {
            return false;
        }
        let table = self.root.get(key).and_then(Value::as_table);
        let (shape, module) = self.resolve(id, copy, table.cloned().unwrap_or_default());
        let Some(Ok(m)) = shape.map(|s| patch.place_ext(s, copy)) else {
            return false;
        };
        self.modules.0.insert(m.inst, module);
        true
    }

    /// The module of the instance, running or missing, and its shape.
    fn resolve(&mut self, id: &str, copy: u8, table: Table) -> (Option<ExtShape>, SavedModule) {
        let registry = self.registry;
        let audio = self.root.get("audio");
        let cabled = self.cabled.get_or_insert_with(|| cabled_ports(audio));
        let [ins, outs] = cabled.get(&(id, copy)).cloned().unwrap_or_default();
        let index = registry.modules().iter().position(|m| m.id() == id);
        let saved = table.get("module_version").and_then(Value::as_str);
        let version = saved.and_then(parse_version);
        let (why, there) = match registry.get(id) {
            Err(Unavailable::NotInstalled) => (Why::NotInstalled, None),
            Err(Unavailable::Refused(_)) => {
                let entry = index.and_then(|i| registry.modules().get(i));
                (Why::Broken, entry.and_then(|e| e.version()))
            }
            Ok(found) => {
                let m = found.manifest();
                let same = match (saved, version) {
                    (None, _) => true,
                    (_, Some(v)) => compatible(v, m.version),
                    _ => false,
                };
                let fits = |cabled: &[&str], list: &[manifest::Port]| {
                    cabled.iter().all(|n| list.iter().any(|p| p.key == *n))
                };
                let why = if !same {
                    Why::OtherVersion
                } else if !fits(&ins, &m.inputs) || !fits(&outs, &m.outputs) {
                    Why::Ports
                } else if self.no_latency && m.latency > 0 {
                    Why::Latency
                } else {
                    let index = index.unwrap_or_default();
                    let new = installed(m, ExtId(index as u32), copy, table);
                    return (shape_of(index, m), new);
                };
                (why, Some(m.version))
            }
        };
        let module = match index {
            Some(i) => ExtId(i as u32),
            None => {
                let next = self.absent.len() as u32;
                let n = *self.absent.entry(id.into()).or_insert(next);
                ExtId(NOT_INSTALLED_IDS + n)
            }
        };
        let inputs = listed_ports(&table, "inputs", &ins, MAX_INPUTS);
        let mut outputs = listed_ports(&table, "outputs", &outs, MAX_EXT_OUTPUTS);
        if outputs.is_empty() {
            outputs.push("out".into());
        }
        let mut controls = Vec::new();
        if let Some(Value::Table(t)) = table.get("controls") {
            let keys = t.keys().filter(|k| is_control_key(k));
            controls.extend(keys.take(MAX_EXT_CONTROLS).map(|k| Named {
                key: k.clone(),
                control: None,
            }));
        }
        let name = table.get("name").and_then(Value::as_str);
        let name = name.map(shown).filter(|n| !n.is_empty());
        let shape = ExtShape::new(module, inputs.len(), outputs.len(), 0);
        let new = SavedModule {
            id: id.into(),
            copy,
            name: name.unwrap_or_else(|| id.into()),
            version: version.map(version_text).unwrap_or_default(),
            state: ModuleState::Missing {
                why,
                installed: there,
            },
            module,
            inputs,
            outputs,
            controls,
            table,
            cables: Vec::new(),
            kept_cables: Vec::new(),
            kept_trims: BTreeMap::new(),
        };
        (shape, new)
    }

    /// Whether `key` is that of a third-party instance that is not in the rack.
    pub fn is_absent_instance(&self, key: &str) -> bool {
        parse_key(key).is_some_and(|(id, copy)| {
            !self
                .modules
                .0
                .values()
                .any(|s| s.id == id && s.copy == copy)
        })
    }

    /// The panels of the installed and the missing modules, into `rack`, and what was odd
    /// about them into `report`.
    pub fn panels(&self, rack: &mut RackSettings, report: &mut CableReport) {
        for (&slot, s) in &self.modules.0 {
            let active = match s.table.get(ACTIVE) {
                Some(Value::Boolean(b)) => *b,
                other => {
                    report.values_ignored += usize::from(other.is_some());
                    true
                }
            };
            let mut panel = ExtSettings::new(active, &[]);
            if let ModuleState::Missing { why, installed } = s.state {
                let missing = MissingModule {
                    id: s.id.clone(),
                    version: s.version.clone(),
                    installed,
                    why,
                };
                if !report.missing.contains(&missing) {
                    report.missing.push(missing);
                }
            } else {
                let file = s.table.get("controls");
                report.values_ignored += usize::from(file.is_some_and(|c| !c.is_table()));
                let file = file.and_then(Value::as_table);
                for (value, named) in panel.controls.iter_mut().zip(&s.controls) {
                    let Some(c) = &named.control else { continue };
                    *value = default_value(c);
                    if let Some(raw) = file.and_then(|t| t.get(&named.key)) {
                        match read_value(c, raw) {
                            Some((v, clamped)) => {
                                *value = v;
                                report.values_clamped += usize::from(clamped);
                            }
                            None => report.values_ignored += 1,
                        }
                    }
                }
                let unknown = file.into_iter().flat_map(|t| t.keys());
                report.unknown_controls += unknown
                    .filter(|k| !s.controls.iter().any(|c| c.key == **k))
                    .count();
            }
            if let Some(to) = rack.ext.get_mut(usize::from(slot).min(EXT_SLOTS)) {
                *to = Some(panel);
            }
        }
    }

    /// The port of a third-party `<instance>.<port>` key.
    pub fn port(&self, key: &str, output: bool) -> Option<PortRef> {
        port_of(&self.modules, key, output)
    }

    /// The slot of the instance whose control `key` names, and the control's key.
    fn control<'k>(&self, key: &'k str) -> Option<(u8, &'k str)> {
        let (instance, control) = key.rsplit_once('.')?;
        let (id, copy) = parse_key(instance)?;
        let mut all = self.modules.0.iter();
        let (&slot, _) = all.find(|(_, s)| s.id == id && s.copy == copy)?;
        Some((slot, control))
    }

    /// The CV target `key` names: the slot, and the control if it has a jack.
    pub fn cv_target(&mut self, key: &str) -> Option<(u8, Option<ExtParam>)> {
        let (slot, control) = self.control(key)?;
        let target = self.modules.0.get_mut(&slot)?.target(control);
        Some((slot, target.map(|control| ExtParam { slot, control })))
    }

    /// Notes the `[[cv]]` table of a cable from `from` into the module in `slot`: plugged, or
    /// kept aside because there is no jack.
    pub fn note_cable(&mut self, slot: u8, from: CvSource, item: &Value, plugged: bool) {
        let (Some(s), Some(t)) = (self.modules.0.get_mut(&slot), item.as_table()) else {
            return;
        };
        if plugged {
            s.cables.push((from, t.clone()));
        } else if !s.kept_cables.iter().any(|(f, _)| *f == from) {
            s.kept_cables.push((from, t.clone()));
        }
    }

    /// Keeps the `cv_trim` entry of a control without a jack.
    pub fn keep_trim(&mut self, slot: u8, key: &str, value: &Value) {
        let control = key.rsplit_once('.').map(|(_, c)| c);
        if let (Some(s), Some(c)) = (self.modules.0.get_mut(&slot), control) {
            s.kept_trims.insert(c.into(), value.clone());
        }
    }
}

/// The port of a third-party `<instance>.<port>` key among `modules`.
pub(super) fn port_of(modules: &RackModules, key: &str, output: bool) -> Option<PortRef> {
    let (instance, port) = key.rsplit_once('.')?;
    let (id, copy) = parse_key(instance)?;
    let (&slot, s) = modules
        .0
        .iter()
        .find(|(_, s)| s.id == id && s.copy == copy)?;
    Some(PortRef {
        module: ModuleRef::ext(slot),
        port: s.port(port, output)?,
    })
}

/// The key of a port of a third-party module.
pub(super) fn port_key(module: &SavedModule, port: u8, output: bool) -> Option<String> {
    let list = if output {
        &module.outputs
    } else {
        &module.inputs
    };
    Some(format!("{}.{}", module.key(), list.get(usize::from(port))?))
}

/// The tables of the third-party modules of `rack`, by instance key.
pub(super) fn tables<'a>(
    rack: &'a RackSettings,
    modules: &'a RackModules,
) -> impl Iterator<Item = (String, Table)> + 'a {
    modules.of(&rack.patch).map(|(m, s)| {
        let panel = rack.ext.get(usize::from(m.inst)).and_then(Option::as_ref);
        (s.key(), s.to_table(panel))
    })
}

/// The `[[cv]]` table of a cable from `from` into a third-party control, without its trim.
pub(super) fn cable_table(
    rack: &RackPatch,
    modules: &RackModules,
    from: CvSource,
    to: ExtParam,
) -> Option<Table> {
    let s = modules.get(rack, ModuleRef::ext(to.slot))?;
    let to = format!("{}.{}", s.key(), s.control_key(to.control)?);
    let read = s.cables.iter().find(|(f, t)| {
        let key = t.get("to").and_then(Value::as_str);
        let control = key.and_then(|k| k.rsplit_once('.'));
        *f == from && control.is_some_and(|(_, c)| to.ends_with(&format!(".{c}")))
    });
    let mut t = read.map(|(_, t)| t.clone()).unwrap_or_default();
    t.insert("from".into(), Value::String(from.key()));
    t.insert("to".into(), Value::String(to));
    Some(t)
}

/// The kept `[[cv]]` tables that are still to be written: their LFO is in the rack and nothing
/// else was plugged into their output.
pub(super) fn kept_cables<'a>(
    rack: &'a RackSettings,
    modules: &'a RackModules,
    lfo: impl Fn(u8) -> bool + 'a,
) -> impl Iterator<Item = Table> + 'a {
    let mut used = Vec::new();
    let all = modules.of(&rack.patch).flat_map(|(_, s)| &s.kept_cables);
    all.filter_map(move |(from, t)| {
        let free = rack.cv.cable_from(*from).is_none() && !used.contains(from);
        (free && lfo(from.inst())).then(|| {
            used.push(*from);
            t.clone()
        })
    })
}

/// How many kept cables [`kept_cables`] leaves out although their LFO is in the rack: their
/// output has another cable.
pub(super) fn given_way(rack: &RackSettings, modules: &RackModules) -> usize {
    let lfo = |inst| rack.patch.contains(ModuleRef::new(ModuleKind::Lfo, inst));
    let all = modules.of(&rack.patch).flat_map(|(_, s)| &s.kept_cables);
    all.filter(|(from, _)| lfo(from.inst())).count() - kept_cables(rack, modules, lfo).count()
}

/// The `cv_trim` entries of the third-party modules of `rack`: the trims off `default`, and the
/// kept ones.
pub(super) fn trim_entries(
    rack: &RackPatch,
    modules: &RackModules,
    trims: &RackCvTrims,
    default: f32,
) -> Vec<(String, Result<f32, Value>)> {
    let mut all = Vec::new();
    for (m, s) in modules.of(rack) {
        for (k, v) in &s.kept_trims {
            all.push((format!("{}.{k}", s.key()), Err(v.clone())));
        }
        let controls = (0..s.controls.len()).map(|k| ExtControl::Nth(k as u8));
        for control in std::iter::once(ExtControl::Active).chain(controls) {
            let trim = trims.get_ext(ExtParam {
                slot: m.inst,
                control,
            });
            if let Some(key) = s.control_key(control).filter(|_| trim != default) {
                all.push((format!("{}.{key}", s.key()), Ok(trim)));
            }
        }
    }
    all
}
