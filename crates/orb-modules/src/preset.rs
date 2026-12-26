//! `presets/*.toml` (docs/third_party_modules.md 4.5).

use toml::{Table, Value};

use crate::manifest::{ControlKind, Manifest, parse_toml};
use crate::problem::{Problem, Problems, is_bidi_control};

/// A preset: a value for every control of the module, in the manifest's order.
#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub name: String,
    pub values: Vec<PresetValue>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PresetValue {
    Continuous(f64),
    Switch(bool),
    /// The number of the step, from 0.
    Stepped(usize),
}

fn default_of(kind: &ControlKind) -> PresetValue {
    match kind {
        ControlKind::Continuous { default, .. } => PresetValue::Continuous(*default),
        ControlKind::Switch { default } => PresetValue::Switch(*default),
        ControlKind::Stepped { default, .. } => PresetValue::Stepped(*default),
    }
}

/// The preset's value of a control, or what was expected.
fn value_of(kind: &ControlKind, value: &Value) -> Result<PresetValue, &'static str> {
    match kind {
        ControlKind::Continuous { min, max, .. } => {
            let n = match value {
                Value::Integer(i) => Some(*i as f64),
                Value::Float(f) => Some(*f),
                _ => None,
            };
            n.filter(|n| (*min..=*max).contains(n))
                .map(PresetValue::Continuous)
                .ok_or("a number from the control's min to its max")
        }
        ControlKind::Switch { .. } => value
            .as_bool()
            .map(PresetValue::Switch)
            .ok_or("true or false"),
        ControlKind::Stepped { steps, .. } => match value {
            Value::String(s) => steps.iter().position(|step| step == s),
            Value::Integer(i) => usize::try_from(*i).ok().filter(|i| *i < steps.len()),
            _ => None,
        }
        .map(PresetValue::Stepped)
        .ok_or("a step's name, or its number from 0"),
    }
}

/// Reads the preset file `file` of the module `manifest`. A preset with an error is left out; the
/// module is not affected. Controls the file leaves out take their default, and those the module
/// does not have are ignored.
pub fn parse_preset(file: &str, text: &str, manifest: &Manifest) -> (Option<Preset>, Vec<Problem>) {
    let mut p = Problems::new(file);
    let table = match parse_toml(text) {
        Ok(table) => table,
        Err(found) => {
            p.error("$", found, "TOML");
            return (None, p.into_vec());
        }
    };
    let text_of = |key: &str| table.get(key).and_then(Value::as_str);
    let shown = |key: &str| match table.get(key) {
        Some(Value::String(s)) => format!("{s:?}"),
        Some(_) => "not a text".to_string(),
        None => "nothing".to_string(),
    };
    if text_of("format") != Some("orb-module-preset") {
        p.error("format", shown("format"), "\"orb-module-preset\"");
    }
    if text_of("id") != Some(manifest.id.as_str()) {
        p.error("id", shown("id"), "the module's id");
    }
    let name = text_of("name").filter(|n| {
        (1..=24).contains(&n.chars().count())
            && !n.trim().is_empty()
            && !n.chars().any(|c| c.is_control() || is_bidi_control(c))
    });
    if name.is_none() {
        p.error("name", shown("name"), "1 to 24 characters");
    }
    for key in table.keys() {
        if !["format", "id", "name", "controls"].contains(&key.as_str()) {
            p.warn(key, "an unknown key", "a key of the format (it is ignored)");
        }
    }
    let empty = Table::new();
    let controls = match table.get("controls") {
        Some(v) => v.as_table().unwrap_or_else(|| {
            p.error(
                "controls",
                "not a table",
                "a table of values by control key",
            );
            &empty
        }),
        None => &empty,
    };
    let values = manifest
        .controls
        .iter()
        .map(|c| match controls.get(&c.key) {
            Some(v) => value_of(&c.kind, v).unwrap_or_else(|expected| {
                p.error(&format!("controls.{}", c.key), v.to_string(), expected);
                default_of(&c.kind)
            }),
            None => default_of(&c.kind),
        })
        .collect();
    let preset = name.filter(|_| !p.has_errors()).map(|name| Preset {
        name: name.to_string(),
        values,
    });
    (preset, p.into_vec())
}
