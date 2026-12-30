//! What the reader skips without a sound: a key it does not know and a value of the wrong
//! type (task-221). Only the report is made here; nothing that is read changes. Numbers out of
//! range are counted where they are clamped.
//!
//! The keys and types of an instance's table are those of the writer's own tables of the
//! default settings with KEY on IN: the writer writes every key of those, and every key an older
//! version wrote is one of today's (or is moved by `migrate.rs` before this looks).

use orb_engine::master_rack::{MasterRackSettings, RackPatch};
use toml::{Table, Value};

use super::{CableColor, CableReport, FixedCable, bank_tables, ext, module_from_key, module_key};

/// Counts in `report` the unknown keys and the unusable values of the file `root` (already
/// migrated), whose patch is `patch`; `has_rack`: it has a `rack` array.
pub(super) fn skipped(
    root: &Table,
    version: i64,
    patch: &RackPatch,
    has_rack: bool,
    report: &mut CableReport,
) {
    let mut all = MasterRackSettings::default();
    // written only when on
    all.classcomp.key_in = true;
    let units = bank_tables(&all);
    for (key, v) in root {
        match key.as_str() {
            "format" | "version" | "rack" | "audio" => {}
            // versions 1 and 2 are always on
            "active" => expect(version < 3 || v.is_bool(), report),
            "input_trim_db" => expect(is_number(v), report),
            "input_pad" => expect(v.is_bool(), report),
            // version 1 has no CV; a wrong-typed `cv_trim` entry is counted as a trim
            "cv" => expect(version < 2 || v.is_array(), report),
            "cv_trim" => expect(version < 2 || v.is_table(), report),
            "fixed_cable_colors" => fixed_colors(v, report),
            // a third-party module's table (version 5): its reader's to check (`ext.rs`)
            _ if version >= 5 && v.is_table() && ext::parse_key(key).is_some() => {}
            _ => {
                let module = module_from_key(key).filter(|m| m.kind.unit().is_some());
                match module {
                    Some(m) if patch.contains(m) && module_key(m) == *key => {
                        let template = m.kind.unit().and_then(|u| units.get(u.key()));
                        if let Some(template) = template {
                            value(v, template, report);
                        }
                    }
                    // with `rack`, a table of a module not in it is counted as a module
                    Some(m) if has_rack && !patch.contains(m) => {}
                    _ => report.unknown_keys += 1,
                }
            }
        }
    }
    for (array, keys) in [
        ("audio", &["from", "to", "color"][..]),
        ("cv", &["from", "to", "trim", "color"][..]),
    ] {
        let Some(Value::Array(items)) = root.get(array) else {
            continue;
        };
        if array == "cv" && version < 2 {
            continue;
        }
        // without `rack` the `audio` cables are not read
        if array == "audio" && !has_rack {
            continue;
        }
        // an item that is not a table is a dropped cable, counted by its reader; the colors
        // are counted with the cables that are plugged ([`cable_color`])
        for item in items.iter().filter_map(Value::as_table) {
            report.unknown_keys += item.keys().filter(|k| !keys.contains(&k.as_str())).count();
        }
    }
}

/// Counts the `color` of a plugged cable's table (none is the automatic color).
pub(super) fn cable_color(v: Option<&Value>, report: &mut CableReport) {
    if let Some(v) = v {
        color(v, report);
    }
}

fn fixed_colors(v: &Value, report: &mut CableReport) {
    let Value::Table(t) = v else {
        report.values_ignored += 1;
        return;
    };
    for (k, v) in t {
        if FixedCable::ALL.iter().any(|c| c.key() == k) {
            color(v, report);
        } else {
            report.unknown_keys += 1;
        }
    }
}

/// A color by name: an unknown one is read as automatic.
fn color(v: &Value, report: &mut CableReport) {
    expect(v.as_str().and_then(CableColor::from_key).is_some(), report);
}

fn expect(ok: bool, report: &mut CableReport) {
    if !ok {
        report.values_ignored += 1;
    }
}

/// A number a knob can take.
fn is_number(v: &Value) -> bool {
    match v {
        Value::Float(f) => (*f as f32).is_finite(),
        Value::Integer(_) => true,
        _ => false,
    }
}

/// `v` against `template`, the writer's value at the same place.
fn value(v: &Value, template: &Value, report: &mut CableReport) {
    match template {
        Value::Table(template) => match v {
            Value::Table(t) => {
                for (k, v) in t {
                    match template.get(k) {
                        Some(template) => value(v, template, report),
                        None => report.unknown_keys += 1,
                    }
                }
            }
            _ => report.values_ignored += 1,
        },
        // the EQ's bands: the ones past the last are not read
        Value::Array(template) => match v {
            Value::Array(items) => {
                for (i, v) in items.iter().enumerate() {
                    match template.get(i) {
                        Some(template) => value(v, template, report),
                        None => report.values_ignored += 1,
                    }
                }
            }
            _ => report.values_ignored += 1,
        },
        Value::Boolean(_) => expect(v.is_bool(), report),
        // an unknown name is refused by the reader itself
        Value::String(_) => expect(v.is_str(), report),
        _ => expect(is_number(v), report),
    }
}

#[cfg(test)]
mod tests;
