//! `module.toml`: its types and its one validator, which collects every problem of the file
//! (docs/third_party_modules.md, sections 4 and 7).

use toml::{Table, Value};

use crate::license;
use crate::problem::{Problem, Problems, is_bidi_control};

/// The `manifest` version this code reads.
pub const MANIFEST_VERSION: i64 = 1;
/// The ABI version the host runs (section 3.7).
pub const ABI: (u32, u32) = (1, 0);

pub const MAX_INPUTS: usize = 4;
pub const MAX_OUTPUTS: usize = 2;
pub const MAX_CONTROLS: usize = 64;
pub const MAX_METERS: usize = 8;
pub const MAX_PARTS: usize = 256;
pub const MAX_LATENCY: i64 = 4096;
/// The panel's width in units.
pub const PANEL_WIDTH: f64 = 840.0;
const DEFAULT_KNOB: f64 = 42.0;

/// The vendors no module can take: the first word of every built-in key, the built-in ports and
/// outputs, the four fixed machines, and `orb`, this project's own.
pub const RESERVED_VENDORS: &[&str] = &[
    "bitcrush",
    "classcomp",
    "compressor",
    "eq",
    "input",
    "lfo",
    "lfo1",
    "lfo2",
    "limiter",
    "machine",
    "machine_303a",
    "machine_303b",
    "machine_808",
    "machine_909",
    "master-in",
    "master-out",
    "master_in",
    "master_out",
    "mixer",
    "orb",
    "rotary",
    "saturation",
    "splitter",
    "stereo",
    "sub-clean",
    "sub_clean",
    "sum",
    "vinyl",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Manifest {
    /// `vendor.name`, equal to the folder's name.
    pub id: String,
    pub name: String,
    /// `MAJOR.MINOR.PATCH`.
    pub version: (u32, u32, u32),
    pub author: String,
    /// An SPDX expression or `LicenseRef-...`; only its form is checked here.
    pub license: String,
    pub description: Option<String>,
    pub homepage: Option<String>,
    /// Frames at 44100 Hz.
    pub latency: u32,
    /// In ABI order; the first one is the main input.
    pub inputs: Vec<Port>,
    /// In ABI order; the first one is the main output.
    pub outputs: Vec<Port>,
    pub controls: Vec<Control>,
    pub meters: Vec<Meter>,
    pub panel: Panel,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Port {
    pub key: String,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Control {
    pub key: String,
    pub label: String,
    pub kind: ControlKind,
    /// Whether it has a CV jack.
    pub cv: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ControlKind {
    Continuous {
        min: f64,
        max: f64,
        default: f64,
        curve: Curve,
        unit: Option<String>,
        /// The value is shown multiplied by it.
        scale: f64,
        decimals: u8,
    },
    Switch {
        default: bool,
    },
    Stepped {
        steps: Vec<String>,
        /// The number of the step, from 0.
        default: usize,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Curve {
    Linear,
    Log,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Meter {
    pub key: String,
    pub label: String,
    pub min: f64,
    pub max: f64,
    pub hold: Hold,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    /// The largest value of a 1024-frame call.
    Max,
    /// The newest value.
    Last,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Panel {
    /// `None` without parts: the height then follows from the rows orb lays out (7.1).
    pub height: Option<f64>,
    /// Empty when orb lays the controls out.
    pub parts: Vec<Part>,
}

/// A part of the panel; `x` and `y` are its center.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub x: f64,
    pub y: f64,
    pub kind: PartKind,
}

/// Controls and meters are named by their place in the manifest.
#[derive(Clone, Debug, PartialEq)]
pub enum PartKind {
    Knob {
        control: usize,
        size: f64,
        /// The module's own art, or `None` for the rack's knob.
        art: Option<KnobArt>,
    },
    Switch {
        control: usize,
    },
    Selector {
        control: usize,
    },
    Meter {
        meter: usize,
        w: f64,
        h: f64,
    },
    Led {
        meter: usize,
        size: f64,
    },
    Value {
        of: Shown,
        w: f64,
    },
}

/// The files of a knob, `parts/<name>.svg`.
#[derive(Clone, Debug, PartialEq)]
pub struct KnobArt {
    pub body: String,
    pub pointer: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    Control(usize),
    Meter(usize),
}

/// Whether `text` is `vendor.name` as section 4.2 has it (reserved vendors aside).
pub fn is_id(text: &str) -> bool {
    let part = |p: &str| {
        (2..=32).contains(&p.len())
            && p.starts_with(|c: char| c.is_ascii_lowercase())
            && p.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    };
    text.split_once('.')
        .is_some_and(|(v, n)| part(v) && part(n))
}

fn is_key(text: &str) -> bool {
    (1..=32).contains(&text.len())
        && text.starts_with(|c: char| c.is_ascii_lowercase())
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// A name Windows takes for a device, whatever the folder or the extension.
fn is_device_name(name: &str) -> bool {
    matches!(name, "con" | "prn" | "aux" | "nul")
        || (name.len() == 4
            && (name.starts_with("com") || name.starts_with("lpt"))
            && matches!(name.as_bytes()[3], b'1'..=b'9'))
}

/// `parts/<name>.svg`: the only paths a manifest can name, so none leaves the module's folder.
pub(crate) fn part_name(path: &str) -> Option<&str> {
    let name = path.strip_prefix("parts/")?.strip_suffix(".svg")?;
    let ok = (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
        && !is_device_name(name);
    ok.then_some(name)
}

/// A value of the file, short.
fn show(value: &Value) -> String {
    match value {
        Value::String(s) => format!("{s:?}"),
        Value::Integer(i) => i.to_string(),
        Value::Float(f) => format!("{f:?}"),
        Value::Boolean(b) => b.to_string(),
        Value::Datetime(d) => d.to_string(),
        Value::Array(a) => format!("an array of {}", a.len()),
        Value::Table(_) => "a table".to_string(),
    }
}

/// One table of the file: the keys that are read are noted, the others are warnings.
struct Reader<'a> {
    path: String,
    table: &'a Table,
    seen: Vec<&'static str>,
}

impl<'a> Reader<'a> {
    fn new(path: impl Into<String>, table: &'a Table) -> Self {
        Reader {
            path: path.into(),
            table,
            seen: Vec::new(),
        }
    }

    fn key(&self, key: &str) -> String {
        if self.path.is_empty() {
            key.to_string()
        } else {
            format!("{}.{key}", self.path)
        }
    }

    fn get(&mut self, key: &'static str) -> Option<&'a Value> {
        self.seen.push(key);
        self.table.get(key)
    }

    /// The value, or an error when it is not there.
    fn need(&mut self, p: &mut Problems, key: &'static str, expected: &str) -> Option<&'a Value> {
        let value = self.get(key);
        if value.is_none() {
            p.error(&self.key(key), "nothing", expected);
        }
        value
    }

    fn wrong(&self, p: &mut Problems, key: &str, value: &Value, expected: &str) {
        p.error(&self.key(key), show(value), expected);
    }

    /// `value` as `read` takes it, or an error.
    fn take<T>(
        &self,
        p: &mut Problems,
        key: &str,
        value: &'a Value,
        expected: &str,
        read: impl FnOnce(&'a Value) -> Option<T>,
    ) -> Option<T> {
        let out = read(value);
        if out.is_none() {
            self.wrong(p, key, value, expected);
        }
        out
    }

    fn required<T>(
        &mut self,
        p: &mut Problems,
        key: &'static str,
        expected: &str,
        read: impl FnOnce(&'a Value) -> Option<T>,
    ) -> Option<T> {
        let value = self.need(p, key, expected)?;
        self.take(p, key, value, expected, read)
    }

    /// `None` when the key is absent or wrong (and then reported).
    fn optional<T>(
        &mut self,
        p: &mut Problems,
        key: &'static str,
        expected: &str,
        read: impl FnOnce(&'a Value) -> Option<T>,
    ) -> Option<T> {
        let value = self.get(key)?;
        self.take(p, key, value, expected, read)
    }

    fn finish(self, p: &mut Problems) {
        for key in self.table.keys() {
            if !self.seen.iter().any(|s| s == key) {
                p.warn(
                    &self.key(key),
                    "an unknown key",
                    "a key of the format (it is ignored)",
                );
            }
        }
    }
}

/// An integer or a float, finite.
fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Integer(i) => Some(*i as f64),
        Value::Float(f) => f.is_finite().then_some(*f),
        _ => None,
    }
}

fn within(min: f64, max: f64) -> impl Fn(&Value) -> Option<f64> {
    move |v| number(v).filter(|n| (min..=max).contains(n))
}

/// A text of `min` to `max` characters for a plate or a tooltip.
fn text(min: usize, max: usize) -> impl Fn(&Value) -> Option<String> {
    move |v| {
        let s = v.as_str()?;
        let n = s.chars().count();
        ((min..=max).contains(&n)
            && !s.chars().any(|c| c.is_control() || is_bidi_control(c))
            && (min == 0 || !s.trim().is_empty()))
        .then(|| s.to_string())
    }
}

fn boolean(value: &Value) -> Option<bool> {
    value.as_bool()
}

/// The tables of `[[name]]`, at most `max` of them; more are reported and not read.
fn tables<'a>(
    p: &mut Problems,
    path: &str,
    value: Option<&'a Value>,
    max: usize,
) -> Vec<(String, &'a Table)> {
    let Some(value) = value else {
        return Vec::new();
    };
    let Some(array) = value.as_array() else {
        p.error(path, show(value), "an array of tables");
        return Vec::new();
    };
    if array.len() > max {
        p.error(
            path,
            format!("{} entries", array.len()),
            &format!("at most {max}"),
        );
    }
    let mut out = Vec::new();
    for (i, v) in array.iter().take(max).enumerate() {
        match v.as_table() {
            Some(t) => out.push((format!("{path}[{i}]"), t)),
            None => p.error(&format!("{path}[{i}]"), show(v), "a table"),
        }
    }
    out
}

/// A key or a label must not be in the list twice.
fn unique(p: &mut Problems, path: &str, seen: &mut Vec<String>, value: &str) {
    if seen.iter().any(|s| s == value) {
        p.error(path, format!("{value:?} again"), "a value used once");
    } else {
        seen.push(value.to_string());
    }
}

fn read_key(p: &mut Problems, r: &mut Reader, seen: &mut Vec<String>) -> Option<String> {
    let expected = "1 to 32 of a-z, 0-9 and _, starting with a letter";
    let key = r.required(p, "key", expected, |v| v.as_str().filter(|s| is_key(s)))?;
    unique(p, &r.key("key"), seen, key);
    Some(key.to_string())
}

fn read_ports(p: &mut Problems, tables: Vec<(String, &Table)>) -> Vec<Port> {
    let mut keys = Vec::new();
    let mut ports = Vec::new();
    for (path, table) in tables {
        let mut r = Reader::new(path, table);
        let key = read_key(p, &mut r, &mut keys);
        let label = r.required(p, "label", "1 to 12 characters", text(1, 12));
        r.finish(p);
        if let (Some(key), Some(label)) = (key, label) {
            ports.push(Port { key, label });
        }
    }
    ports
}

/// What a control entry declared, for the parts that name it: its key, and its `kind` when that is
/// one of the three.
struct Declared {
    key: Option<String>,
    kind: Option<&'static str>,
}

fn read_control(
    p: &mut Problems,
    r: &mut Reader,
    keys: &mut Vec<String>,
    labels: &mut Vec<String>,
) -> (Declared, Option<Control>) {
    let key = read_key(p, r, keys);
    if key.as_deref() == Some("active") {
        p.error(
            &r.key("key"),
            "\"active\"",
            "another key: it is orb's switch",
        );
    }
    let label = r.required(p, "label", "1 to 10 characters", text(1, 10));
    if let Some(label) = &label {
        unique(p, &r.key("label"), labels, label);
    }
    let expected = "\"continuous\", \"switch\" or \"stepped\"";
    let kind = r.required(p, "kind", expected, |v| {
        ["continuous", "switch", "stepped"]
            .into_iter()
            .find(|k| v.as_str() == Some(k))
    });
    let cv = r
        .optional(p, "cv", "true or false", boolean)
        .unwrap_or(true);
    let kind_read = match kind {
        Some("continuous") => read_continuous(p, r),
        Some("switch") => r
            .required(p, "default", "true or false", boolean)
            .map(|default| ControlKind::Switch { default }),
        Some("stepped") => read_stepped(p, r),
        // Without a kind the other keys cannot be judged.
        _ => {
            r.seen
                .extend(["default", "min", "max", "curve", "unit", "scale"]);
            r.seen.extend(["decimals", "steps"]);
            None
        }
    };
    let declared = Declared {
        key: key.clone(),
        kind,
    };
    let control = match (key, label, kind_read) {
        (Some(key), Some(label), Some(kind)) => Some(Control {
            key,
            label,
            kind,
            cv,
        }),
        _ => None,
    };
    (declared, control)
}

fn read_continuous(p: &mut Problems, r: &mut Reader) -> Option<ControlKind> {
    let limit = "a number, at most 1e9 in size";
    let min = r.required(p, "min", limit, within(-1e9, 1e9));
    let max = r.required(p, "max", limit, within(-1e9, 1e9));
    if let (Some(min), Some(max)) = (min, max)
        && min >= max
    {
        p.error(&r.key("max"), format!("{max:?}"), "more than min");
    }
    let default = r.required(p, "default", "a number from min to max", number);
    if let (Some(d), Some(min), Some(max)) = (default, min, max)
        && min < max
        && !(min..=max).contains(&d)
    {
        p.error(
            &r.key("default"),
            format!("{d:?}"),
            "a number from min to max",
        );
    }
    let curve = r
        .optional(p, "curve", "\"linear\" or \"log\"", |v| {
            match v.as_str()? {
                "linear" => Some(Curve::Linear),
                "log" => Some(Curve::Log),
                _ => None,
            }
        })
        .unwrap_or(Curve::Linear);
    if curve == Curve::Log
        && let Some(min) = min
        && min <= 0.0
    {
        p.error(
            &r.key("min"),
            format!("{min:?}"),
            "more than 0, for a log curve",
        );
    }
    let unit = r.optional(p, "unit", "at most 6 characters", text(0, 6));
    let scale = r
        .optional(p, "scale", "a number, not 0, at most 1e9 in size", |v| {
            within(-1e9, 1e9)(v).filter(|s| *s != 0.0)
        })
        .unwrap_or(1.0);
    let decimals = r
        .optional(p, "decimals", "an integer from 0 to 3", |v| {
            v.as_integer()
                .filter(|d| (0..=3).contains(d))
                .map(|d| d as u8)
        })
        .unwrap_or(1);
    Some(ControlKind::Continuous {
        min: min?,
        max: max?,
        default: default?,
        curve,
        unit,
        scale,
        decimals,
    })
}

fn read_stepped(p: &mut Problems, r: &mut Reader) -> Option<ControlKind> {
    let expected = "2 to 64 different names of 1 to 12 characters";
    let array = r.required(p, "steps", expected, |v| {
        v.as_array().filter(|a| (2..=64).contains(&a.len()))
    });
    let steps = array.and_then(|array| {
        let mut out: Vec<String> = Vec::new();
        let mut ok = true;
        for (i, value) in array.iter().enumerate() {
            let key = r.key(&format!("steps[{i}]"));
            match text(1, 12)(value) {
                Some(step) if !out.contains(&step) => out.push(step),
                Some(_) => {
                    p.error(&key, format!("{} again", show(value)), "a name used once");
                    ok = false;
                }
                None => {
                    p.error(&key, show(value), "a name of 1 to 12 characters");
                    ok = false;
                }
            }
        }
        ok.then_some(out)
    });
    let last = array.map_or(63, |a| a.len() - 1);
    let default = r.required(p, "default", "the number of a step, from 0", |v| {
        v.as_integer()
            .and_then(|d| usize::try_from(d).ok())
            .filter(|d| *d <= last)
    });
    Some(ControlKind::Stepped {
        steps: steps?,
        default: default?,
    })
}

fn read_meters(p: &mut Problems, tables: Vec<(String, &Table)>) -> Vec<(Option<String>, Meter)> {
    let (mut keys, mut labels) = (Vec::new(), Vec::new());
    let mut meters = Vec::new();
    for (path, table) in tables {
        let mut r = Reader::new(path, table);
        let key = read_key(p, &mut r, &mut keys);
        let label = r.required(p, "label", "1 to 10 characters", text(1, 10));
        if let Some(label) = &label {
            unique(p, &r.key("label"), &mut labels, label);
        }
        let limit = "a number, at most 1e9 in size";
        let min = r.required(p, "min", limit, within(-1e9, 1e9));
        let max = r.required(p, "max", limit, within(-1e9, 1e9));
        if let (Some(min), Some(max)) = (min, max)
            && min >= max
        {
            p.error(&r.key("max"), format!("{max:?}"), "more than min");
        }
        let hold = r.required(p, "hold", "\"max\" or \"last\"", |v| match v.as_str()? {
            "max" => Some(Hold::Max),
            "last" => Some(Hold::Last),
            _ => None,
        });
        r.finish(p);
        // A meter with a problem is kept by its place, so that a part that names it is not
        // reported as well; the manifest is refused anyway.
        meters.push((
            key.clone(),
            Meter {
                key: key.unwrap_or_default(),
                label: label.unwrap_or_default(),
                min: min.unwrap_or(0.0),
                max: max.unwrap_or(1.0),
                hold: hold.unwrap_or(Hold::Last),
            },
        ));
    }
    meters
}

/// The control the part names and its kind, among `kinds`.
fn part_control(
    p: &mut Problems,
    r: &mut Reader,
    controls: &[Declared],
    kinds: &[&str],
    expected: &str,
) -> Option<usize> {
    let value = r.need(p, "control", expected)?;
    let found = value
        .as_str()
        .and_then(|k| controls.iter().position(|c| c.key.as_deref() == Some(k)));
    match found {
        Some(i) if controls[i].kind.is_none_or(|k| kinds.contains(&k)) => Some(i),
        _ => {
            r.wrong(p, "control", value, expected);
            None
        }
    }
}

fn part_meter(
    p: &mut Problems,
    r: &mut Reader,
    meters: &[(Option<String>, Meter)],
) -> Option<usize> {
    r.required(p, "meter", "the key of a meter", |v| {
        let k = v.as_str()?;
        meters.iter().position(|(key, _)| key.as_deref() == Some(k))
    })
}

fn knob_art(p: &mut Problems, r: &mut Reader) -> Option<KnobArt> {
    let expected = "\"parts/<name>.svg\", the name of a-z, 0-9, _ and -";
    let mut read = |key| {
        r.optional(p, key, expected, |v| {
            v.as_str()
                .filter(|s| part_name(s).is_some())
                .map(str::to_string)
        })
    };
    let body = read("body");
    let pointer = read("pointer");
    let (has_body, has_pointer) = (
        r.table.contains_key("body"),
        r.table.contains_key("pointer"),
    );
    if has_body != has_pointer {
        let missing = if has_body { "pointer" } else { "body" };
        p.error(
            &r.key(missing),
            "nothing",
            "both body and pointer, or neither",
        );
    }
    Some(KnobArt {
        body: body?,
        pointer: pointer?,
    })
}

/// The part's size on the panel, as far as section 7.3 says it: (width, height).
fn extent(kind: &PartKind) -> (f64, f64) {
    match kind {
        PartKind::Knob { size, .. } => (size + 28.0, size + 46.0),
        PartKind::Meter { w, h, .. } => (*w, *h),
        PartKind::Led { size, .. } => (*size, *size),
        PartKind::Value { w, .. } => (*w, 0.0),
        PartKind::Switch { .. } | PartKind::Selector { .. } => (0.0, 0.0),
    }
}

fn read_part(
    p: &mut Problems,
    r: &mut Reader,
    controls: &[Declared],
    meters: &[(Option<String>, Meter)],
) -> Option<Part> {
    let x = r.required(p, "x", "a number", number);
    let y = r.required(p, "y", "a number", number);
    let expected = "\"knob\", \"switch\", \"selector\", \"meter\", \"led\" or \"value\"";
    let name = r.required(p, "kind", expected, |v| {
        ["knob", "switch", "selector", "meter", "led", "value"]
            .into_iter()
            .find(|k| v.as_str() == Some(k))
    });
    let width = "a number above 0, at most 840";
    let positive = |max: f64| move |v: &Value| number(v).filter(|n| *n > 0.0 && *n <= max);
    let kind = match name {
        Some("knob") => {
            let control = part_control(
                p,
                r,
                controls,
                &["continuous", "stepped"],
                "the key of a continuous or stepped control",
            );
            let size = r
                .optional(p, "size", "a number from 24 to 96", within(24.0, 96.0))
                .unwrap_or(DEFAULT_KNOB);
            let art = knob_art(p, r);
            control.map(|control| PartKind::Knob { control, size, art })
        }
        Some("switch") => part_control(p, r, controls, &["switch"], "the key of a switch")
            .map(|control| PartKind::Switch { control }),
        Some("selector") => {
            part_control(p, r, controls, &["stepped"], "the key of a stepped control")
                .map(|control| PartKind::Selector { control })
        }
        Some("meter") => {
            let meter = part_meter(p, r, meters);
            let w = r.required(p, "w", width, positive(PANEL_WIDTH));
            let h = r.required(p, "h", "a number above 0, at most 480", positive(480.0));
            match (meter, w, h) {
                (Some(meter), Some(w), Some(h)) => Some(PartKind::Meter { meter, w, h }),
                _ => None,
            }
        }
        Some("led") => {
            let meter = part_meter(p, r, meters);
            let size = r.required(p, "size", "a number from 6 to 24", within(6.0, 24.0));
            match (meter, size) {
                (Some(meter), Some(size)) => Some(PartKind::Led { meter, size }),
                _ => None,
            }
        }
        Some("value") => {
            let of = match (
                r.table.contains_key("control"),
                r.table.contains_key("meter"),
            ) {
                (true, false) => part_control(
                    p,
                    r,
                    controls,
                    &["continuous", "switch", "stepped"],
                    "the key of a control",
                )
                .map(Shown::Control),
                (false, true) => part_meter(p, r, meters).map(Shown::Meter),
                _ => {
                    r.seen.extend(["control", "meter"]);
                    p.error(
                        &r.path,
                        "not one of control and meter",
                        "either a control or a meter",
                    );
                    None
                }
            };
            let w = r.required(p, "w", width, positive(PANEL_WIDTH));
            match (of, w) {
                (Some(of), Some(w)) => Some(PartKind::Value { of, w }),
                _ => None,
            }
        }
        _ => {
            r.seen
                .extend(["control", "meter", "size", "body", "pointer", "w", "h"]);
            None
        }
    };
    Some(Part {
        x: x?,
        y: y?,
        kind: kind?,
    })
}

fn read_panel(
    p: &mut Problems,
    value: Option<&Value>,
    controls: &[Declared],
    meters: &[(Option<String>, Meter)],
    has_panel_svg: bool,
) -> Panel {
    let empty = Table::new();
    let table = match value {
        Some(v) => v.as_table().unwrap_or_else(|| {
            p.error("panel", show(v), "a table");
            &empty
        }),
        None => &empty,
    };
    let mut r = Reader::new("panel", table);
    let parts_value = r.get("part");
    let has_parts = parts_value.is_some_and(|v| v.as_array().is_none_or(|a| !a.is_empty()));
    let height_value = r.get("height");
    let expected = "a number from 40 to 480";
    let mut height = None;
    match height_value {
        Some(v) if has_parts || has_panel_svg => {
            height = r.take(p, "height", v, expected, within(40.0, 480.0));
        }
        Some(v) => r.wrong(
            p,
            "height",
            v,
            "no height without parts and panel.svg: it follows from the rows",
        ),
        None if has_parts || has_panel_svg => p.error("panel.height", "nothing", expected),
        None => {}
    }
    if has_panel_svg && !has_parts && !(controls.is_empty() && meters.is_empty()) {
        p.error(
            "panel.part",
            "no parts",
            "a part for every control, because there is a panel.svg",
        );
    }

    let mut parts = Vec::new();
    // How many knobs, switches and selectors each control has.
    let mut operated = vec![0usize; controls.len()];
    let entries = tables(p, "panel.part", parts_value, MAX_PARTS);
    for (number, (path, table)) in entries.into_iter().enumerate() {
        let mut pr = Reader::new(path, table);
        let part = read_part(p, &mut pr, controls, meters);
        // Counted by the name, so that a part with another problem still is the control's part.
        if matches!(
            table.get("kind").and_then(Value::as_str),
            Some("knob" | "switch" | "selector")
        ) && let Some(k) = table.get("control").and_then(Value::as_str)
            && let Some(i) = controls.iter().position(|c| c.key.as_deref() == Some(k))
        {
            operated[i] += 1;
        }
        if let Some(part) = &part {
            let (w, h) = extent(&part.kind);
            let inside = part.x - w / 2.0 >= 0.0
                && part.x + w / 2.0 <= PANEL_WIDTH
                && part.y - h / 2.0 >= 0.0
                && height.is_none_or(|height| part.y + h / 2.0 <= height);
            if !inside {
                p.error(
                    &pr.path,
                    format!("{w} by {h} around {}, {}", part.x, part.y),
                    "a part inside the panel",
                );
            }
        }
        pr.finish(p);
        parts.extend(part.map(|part| (number, part)));
    }
    if has_parts {
        for (c, n) in controls.iter().zip(&operated) {
            if let Some(key) = &c.key
                && *n != 1
            {
                p.error(
                    "panel.part",
                    format!("{n} knobs, switches or selectors for {key:?}"),
                    "exactly one for every control",
                );
            }
        }
    }
    r.finish(p);
    check_overlaps(p, &parts);
    let parts = parts.into_iter().map(|(_, part)| part).collect();
    Panel { height, parts }
}

/// Knobs may not overlap, each with its label and value (7.3). At most one problem per part; the
/// parts come with their numbers in the file.
fn check_overlaps(p: &mut Problems, parts: &[(usize, Part)]) {
    let cells: Vec<(usize, &Part)> = parts
        .iter()
        .filter(|(_, part)| matches!(part.kind, PartKind::Knob { .. }))
        .map(|(i, part)| (*i, part))
        .collect();
    for (n, (i, a)) in cells.iter().enumerate() {
        let (aw, ah) = extent(&a.kind);
        let hit = cells[..n].iter().find(|(_, b)| {
            let (bw, bh) = extent(&b.kind);
            (a.x - b.x).abs() < (aw + bw) / 2.0 && (a.y - b.y).abs() < (ah + bh) / 2.0
        });
        if let Some((j, _)) = hit {
            p.error(
                &format!("panel.part[{i}]"),
                format!("a knob over that of panel.part[{j}]"),
                "knobs size + 28 wide and size + 46 high that do not overlap",
            );
        }
    }
}

fn semver(value: &Value) -> Option<(u32, u32, u32)> {
    let mut parts = value.as_str()?.split('.').map(|n| {
        let plain = !n.is_empty()
            && n.bytes().all(|b| b.is_ascii_digit())
            && (n.len() == 1 || !n.starts_with('0'));
        n.parse::<u32>().ok().filter(|_| plain)
    });
    let out = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(out)
}

fn read_abi(p: &mut Problems, r: &mut Reader) {
    let expected = "\"1.0\"";
    let Some(value) = r.need(p, "abi", expected) else {
        return;
    };
    let version = value.as_str().and_then(|s| {
        let (major, minor) = s.split_once('.')?;
        Some((major.parse::<u32>().ok()?, minor.parse::<u32>().ok()?))
    });
    if value.as_str() == Some("1.0") {
        return;
    }
    let newer = version.is_some_and(|v| v > ABI);
    let expected = if newer {
        "\"1.0\": the module needs a newer OpenRB-338"
    } else {
        expected
    };
    r.wrong(p, "abi", value, expected);
}

struct Head {
    id: Option<String>,
    name: Option<String>,
    version: Option<(u32, u32, u32)>,
    author: Option<String>,
    license: Option<String>,
    description: Option<String>,
    homepage: Option<String>,
    latency: u32,
}

fn read_head(p: &mut Problems, table: &Table, folder: &str) -> Head {
    let mut r = Reader::new("module", table);
    let expected = "vendor.name, each part 2 to 32 of a-z, 0-9 and -, starting with a letter";
    let id = r.required(p, "id", expected, |v| v.as_str().filter(|s| is_id(s)));
    if let Some(id) = id {
        let vendor = id.split('.').next().unwrap_or_default();
        if RESERVED_VENDORS.contains(&vendor) || is_device_name(vendor) {
            p.error(
                "module.id",
                format!("the vendor {vendor:?}"),
                "a vendor that is not reserved",
            );
        }
        if id != folder {
            p.error(
                "module.id",
                format!("{id:?} in the folder {folder:?}"),
                "the folder's name",
            );
        }
    }
    let name = r.required(p, "name", "1 to 24 characters", text(1, 24));
    let version = r.required(p, "version", "\"MAJOR.MINOR.PATCH\"", semver);
    read_abi(p, &mut r);
    let author = r.required(p, "author", "1 to 64 characters", text(1, 64));
    let expected = "an SPDX expression or \"LicenseRef-...\"";
    let license = r.required(p, "license", expected, |v| {
        v.as_str().filter(|s| license::check_form(s).is_ok())
    });
    let description = r.optional(p, "description", "at most 200 characters", text(0, 200));
    let homepage = r.optional(p, "homepage", "an https:// address", |v| {
        v.as_str()
            .filter(|s| {
                s.strip_prefix("https://")
                    .is_some_and(|rest| !rest.is_empty())
                    && !s
                        .chars()
                        .any(|c| c.is_control() || c.is_whitespace() || is_bidi_control(c))
            })
            .map(str::to_string)
    });
    let latency = r
        .optional(p, "latency", "an integer from 0 to 4096", |v| {
            v.as_integer()
                .filter(|l| (0..=MAX_LATENCY).contains(l))
                .map(|l| l as u32)
        })
        .unwrap_or(0);
    r.finish(p);
    Head {
        id: id.map(str::to_string),
        name,
        version,
        author,
        license: license.map(str::to_string),
        description,
        homepage,
        latency,
    }
}

fn read(p: &mut Problems, table: &Table, folder: &str, has_panel_svg: bool) -> Option<Manifest> {
    let mut top = Reader::new("", table);
    top.required(p, "format", "\"orb-module\"", |v| {
        v.as_str().filter(|s| *s == "orb-module")
    });
    let version = top.required(p, "manifest", "1", |v| {
        v.as_integer().filter(|n| *n >= MANIFEST_VERSION)
    });
    if let Some(v) = version
        && v > MANIFEST_VERSION
    {
        // The rules of a later layout are not known: nothing else is judged.
        p.error(
            "manifest",
            v.to_string(),
            "1: the module needs a newer OpenRB-338",
        );
        return None;
    }
    let head = top
        .required(p, "module", "the [module] table", Value::as_table)
        .map(|t| read_head(p, t, folder));

    let value = top.get("input");
    let inputs = tables(p, "input", value, MAX_INPUTS);
    let inputs = read_ports(p, inputs);
    let value = top.get("output");
    if value.is_none_or(|v| v.as_array().is_some_and(Vec::is_empty)) {
        p.error("output", "nothing", "1 or 2 [[output]] tables");
    }
    let outputs = tables(p, "output", value, MAX_OUTPUTS);
    let outputs = read_ports(p, outputs);

    let value = top.get("control");
    let (mut keys, mut labels) = (Vec::new(), Vec::new());
    let (mut declared, mut controls) = (Vec::new(), Vec::new());
    for (path, table) in tables(p, "control", value, MAX_CONTROLS) {
        let mut r = Reader::new(path, table);
        let (d, control) = read_control(p, &mut r, &mut keys, &mut labels);
        r.finish(p);
        declared.push(d);
        controls.extend(control);
    }
    let value = top.get("meter");
    let meters = tables(p, "meter", value, MAX_METERS);
    let meters = read_meters(p, meters);
    let value = top.get("panel");
    let panel = read_panel(p, value, &declared, &meters, has_panel_svg);
    top.finish(p);

    if p.has_errors() {
        return None;
    }
    let head = head?;
    Some(Manifest {
        id: head.id?,
        name: head.name?,
        version: head.version?,
        author: head.author?,
        license: head.license?,
        description: head.description,
        homepage: head.homepage,
        latency: head.latency,
        inputs,
        outputs,
        controls,
        meters: meters.into_iter().map(|(_, m)| m).collect(),
        panel,
    })
}

/// Reads `module.toml` of the folder named `folder`; `has_panel_svg` says whether that folder has
/// a `panel.svg`, which changes what the panel must hold. The manifest is there when no problem is
/// an error. The files the manifest names are not looked at.
pub fn parse_manifest(
    text: &str,
    folder: &str,
    has_panel_svg: bool,
) -> (Option<Manifest>, Vec<Problem>) {
    let mut p = Problems::new("module.toml");
    let table = match parse_toml(text) {
        Ok(table) => table,
        Err(found) => {
            p.error("$", found, "TOML");
            return (None, p.into_vec());
        }
    };
    let manifest = read(&mut p, &table, folder, has_panel_svg);
    (manifest, p.into_vec())
}

/// The table of a TOML file, or what is wrong with it and where.
pub(crate) fn parse_toml(text: &str) -> Result<Table, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    toml::from_str::<Table>(text).map_err(|e| {
        let line = e.span().map(|s| {
            let before = &text.as_bytes()[..s.start.min(text.len())];
            1 + before.iter().filter(|b| **b == b'\n').count()
        });
        let message = e.message().lines().next().unwrap_or_default();
        match line {
            Some(line) => format!("line {line}: {message}"),
            None => message.to_string(),
        }
    })
}
