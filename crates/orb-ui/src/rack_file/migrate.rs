//! The files written before SUB CLEAN became ORB-EQ1's input stage (task-235, decided in
//! task-234; docs/modular_rack.md 1.2): versions 1 to 3 turned into the layout of version 4
//! before they are read, with the same sound.
//!
//! - Without a `rack` (versions 1 and 2, or a version 3 by hand) the file is the default patch,
//!   whose SUB CLEAN #1 was right before ORB-EQ1 #1: its `sub_clean` table becomes the EQ's, and a
//!   CV cable or trim of `sub_clean.<control>` goes to `eq.sub_clean.<control>`.
//! - In a version 3 `rack`, a SUB CLEAN whose output's one cable goes into an EQ's input folds into
//!   that EQ: its table becomes the EQ's `sub_clean`, the cable into its input goes into the EQ's.
//!   Any other SUB CLEAN is replaced, at its place and with its cables, by a copy of ORB-EQ1 with
//!   the EQ off (`enabled = false`; an EQ that is off gives out its input exactly,
//!   `EqModule::process`) and the SUB CLEAN's table. Every other EQ gets SUB CLEAN off, as it had
//!   none. The CV cables and trims of a SUB CLEAN follow it to its EQ.
//! - With the four copies of ORB-EQ1 taken, a SUB CLEAN that would need a fifth is dropped and
//!   counted (its cables joined around it), as the user decided in task-236 (2026-12-19).
//!
//! A table, entry or cable this does not understand is left alone for the reader, which drops
//! and counts it as it always did.

use std::collections::HashSet;

use orb_engine::master_rack::{MAX_COPIES, MAX_MODULES, ModuleKind, ModuleRef};
use toml::{Table, Value};

use super::{CableReport, module_from_key, module_key, port_names};

/// The key of the module kind that is gone.
const SUB: &str = "sub_clean";

/// The instance key of a SUB CLEAN of an old file (`sub_clean`, `sub_clean#2`; `#1` reads as the
/// plain key), as the old writer wrote it; none for another key.
fn sub_key(key: &str) -> Option<String> {
    let (name, n) = match key.split_once('#') {
        None => (key, None),
        Some((name, n)) => (name, Some(n)),
    };
    if name != SUB {
        return None;
    }
    match n.map(str::as_bytes) {
        None | Some(b"1") => Some(SUB.into()),
        Some(&[d @ b'2'..=b'9']) if usize::from(d - b'0') <= MAX_COPIES => Some(key.into()),
        Some(_) => None,
    }
}

/// The key of a module of an old file as the writer writes it (`eq#1` is `eq`): a SUB CLEAN or
/// a movable module of today; none for an unknown key.
fn canon(key: &str) -> Option<String> {
    sub_key(key).or_else(|| module_from_key(key).map(module_key))
}

/// A port key (`<module>.<port>`) with its module's key as the writer writes it; unchanged for
/// an unknown module.
fn canon_port(key: &str) -> String {
    match key.split_once('.').and_then(|(m, p)| Some((canon(m)?, p))) {
        Some((m, p)) => format!("{m}.{p}"),
        None => key.into(),
    }
}

/// Whether the module of key `key` (a [`canon`] key) has audio ports.
fn has_audio(key: &str) -> bool {
    sub_key(key).is_some() || module_from_key(key).is_some_and(|m| m.kind.has_audio())
}

/// The main input or output port of module `key`.
fn main_port(key: &str, output: bool) -> String {
    let name = match module_from_key(key) {
        Some(m) => port_names(m.kind, output).first().copied().unwrap_or(""),
        None if output => "out",
        None => "in",
    };
    format!("{key}.{name}")
}

/// `root`'s table `key`, made a table if it is missing or is not one.
fn table<'a>(root: &'a mut Table, key: &str) -> &'a mut Table {
    let v = root
        .entry(key)
        .or_insert_with(|| Value::Table(Table::new()));
    if !v.is_table() {
        *v = Value::Table(Table::new());
    }
    match v {
        Value::Table(t) => t,
        _ => unreachable!("made a table above"),
    }
}

/// A SUB CLEAN table that is off.
fn sub_off() -> Value {
    let mut t = Table::new();
    t.insert("enabled".into(), Value::Boolean(false));
    Value::Table(t)
}

/// An audio cable of the file.
fn cable(from: &str, to: &str) -> Value {
    let mut t = Table::new();
    t.insert("from".into(), Value::String(from.into()));
    t.insert("to".into(), Value::String(to.into()));
    Value::Table(t)
}

/// The `from` or `to` port of an audio cable, with its module's key as the writer writes it.
fn end(c: &Value, which: &str) -> Option<String> {
    c.get(which).and_then(Value::as_str).map(canon_port)
}

/// Sets the `from` or `to` port of an audio cable.
fn set_end(c: &mut Value, which: &str, port: &str) {
    if let Some(t) = c.as_table_mut() {
        t.insert(which.into(), Value::String(port.into()));
    }
}

/// Turns the old file `root` (version 1 to 3) into the layout of version 4 (see the module
/// comment), counting in `report` what it drops.
pub(super) fn sub_clean_into_eq(root: &mut Table, report: &mut CableReport) {
    let Some(Value::Array(items)) = root.get("rack") else {
        // the default patch: SUB CLEAN #1 into ORB-EQ1 #1
        if let Some(t) = root.remove(SUB) {
            table(root, "eq").insert(SUB.into(), t);
        }
        follow_cv(root, &[(SUB.into(), Some(module_key(eq(0))))]);
        return;
    };
    // the entries, with the key of each the old reader took (the first of its key)
    let mut seen = HashSet::new();
    let mut entries: Vec<(Value, Option<String>)> = items
        .iter()
        .map(|v| {
            let key = v
                .as_str()
                .and_then(canon)
                .filter(|k| seen.insert(k.clone()));
            (v.clone(), key)
        })
        .collect();
    let subs: Vec<String> = entries
        .iter()
        .filter_map(|(_, k)| k.clone().filter(|k| sub_key(k).is_some()))
        .collect();
    // the tables of SUB CLEANs that are not in the rack, ignored and counted as before
    let stray: Vec<String> = root
        .keys()
        .filter(|k| sub_key(k).is_some_and(|s| s == **k && !subs.contains(&s)))
        .cloned()
        .collect();
    for k in stray {
        root.remove(&k);
        report.modules_dropped += 1;
    }
    let mut audio = match root.get("audio") {
        Some(Value::Array(a)) => Some(a.clone()),
        Some(_) => None,
        None if subs.is_empty() => None,
        // without `audio` the old reader cabled the modules in series in the order of `rack`
        None => Some(series(&entries)),
    };
    let mut given: HashSet<String> = HashSet::new();
    let mut follow: Vec<(String, Option<String>)> = Vec::new();
    for s in subs {
        let (s_in, s_out) = (format!("{s}.in"), format!("{s}.out"));
        let sub = root.remove(&s).filter(Value::is_table);
        let sub = sub.unwrap_or_else(|| Value::Table(Table::new()));
        let in_rack = |entries: &[(Value, Option<String>)], k: &str| {
            entries.iter().any(|(_, e)| e.as_deref() == Some(k))
        };
        let Some(cables) = audio.as_mut() else {
            // no audio cable at all: the SUB CLEAN's place takes a flat EQ
            follow.push((
                s.clone(),
                replace(root, &mut entries, &s, sub, &mut given, report),
            ));
            continue;
        };
        let outs: Vec<usize> = (0..cables.len())
            .filter(|&i| end(&cables[i], "from").as_deref() == Some(s_out.as_str()))
            .collect();
        // the EQ its one output cable goes into, if it has no SUB CLEAN yet
        let into = match outs[..] {
            [i] => end(&cables[i], "to").and_then(|to| {
                let m = to.strip_suffix(".in")?.to_string();
                let is_eq = module_from_key(&m).is_some_and(|m| m.kind == ModuleKind::Eq);
                (is_eq && in_rack(&entries, &m) && !given.contains(&m)).then_some(m)
            }),
            _ => None,
        };
        if let Some(e) = into {
            // folded: the EQ takes its input cable and its table
            cables.remove(outs[0]);
            let e_in = format!("{e}.in");
            for c in cables.iter_mut() {
                if end(c, "to").as_deref() == Some(s_in.as_str()) {
                    set_end(c, "to", &e_in);
                }
            }
            entries.retain(|(_, k)| k.as_deref() != Some(s.as_str()));
            table(root, &e).insert(SUB.into(), sub);
            given.insert(e.clone());
            follow.push((s, Some(e)));
            continue;
        }
        let e = replace(root, &mut entries, &s, sub, &mut given, report);
        match &e {
            Some(e) => {
                let (e_in, e_out) = (format!("{e}.in"), format!("{e}.out"));
                for c in cables.iter_mut() {
                    if end(c, "to").as_deref() == Some(s_in.as_str()) {
                        set_end(c, "to", &e_in);
                    }
                    if end(c, "from").as_deref() == Some(s_out.as_str()) {
                        set_end(c, "from", &e_out);
                    }
                }
            }
            None => {
                // dropped: what fed it feeds what it fed
                let from = cables
                    .iter()
                    .filter(|c| end(c, "to").as_deref() == Some(s_in.as_str()))
                    .filter_map(|c| end(c, "from"))
                    .collect::<Vec<_>>();
                let to = cables
                    .iter()
                    .filter(|c| end(c, "from").as_deref() == Some(s_out.as_str()))
                    .filter_map(|c| end(c, "to"))
                    .collect::<Vec<_>>();
                let its = |c: &Value| {
                    end(c, "to").as_deref() == Some(s_in.as_str())
                        || end(c, "from").as_deref() == Some(s_out.as_str())
                };
                let at = cables.iter().position(its).unwrap_or(cables.len());
                cables.retain(|c| !its(c));
                // a port takes one cable: the old reader kept the first valid cable into the
                // SUB CLEAN and the first out of it, and dropped and counted the rest. Every
                // source is joined to the first target and the first source to every target,
                // in file order and at the place of its first cable, so the reader keeps the
                // same pair (also when one of the first two cables was the invalid one) and
                // drops the others as before; a pair of two extra cables, which the old reader
                // never joined, is not made
                let joined = from.iter().enumerate().flat_map(|(i, from)| {
                    to.iter()
                        .enumerate()
                        .filter(move |&(j, _)| i == 0 || j == 0)
                        .map(move |(_, to)| cable(from, to))
                });
                let joined: Vec<Value> = joined.collect();
                cables.splice(at..at, joined);
            }
        }
        follow.push((s, e));
    }
    // the other EQs had no SUB CLEAN
    for (_, k) in &entries {
        if let Some(k) = k
            && module_from_key(k).is_some_and(|m| m.kind == ModuleKind::Eq)
            && !given.contains(k)
        {
            table(root, k).insert(SUB.into(), sub_off());
        }
    }
    let rack = entries.into_iter().map(|(v, _)| v).collect();
    root.insert("rack".into(), Value::Array(rack));
    if let Some(a) = audio {
        root.insert("audio".into(), Value::Array(a));
    }
    follow_cv(root, &follow);
}

/// ORB-EQ1's instance `inst`.
fn eq(inst: usize) -> ModuleRef {
    ModuleRef::new(ModuleKind::Eq, inst as u8)
}

/// Puts a copy of ORB-EQ1 with the EQ off and SUB CLEAN `sub` in the place of SUB CLEAN `s`: the
/// lowest instance not in the rack. With the four taken, `s` is dropped and counted. The EQ's
/// key, if any.
fn replace(
    root: &mut Table,
    entries: &mut Vec<(Value, Option<String>)>,
    s: &str,
    sub: Value,
    given: &mut HashSet<String>,
    report: &mut CableReport,
) -> Option<String> {
    let at = entries.iter().position(|(_, k)| k.as_deref() == Some(s))?;
    let free = (0..MAX_COPIES).map(|i| module_key(eq(i))).find(|k| {
        !entries
            .iter()
            .any(|(_, e)| e.as_deref() == Some(k.as_str()))
    });
    let Some(e) = free else {
        entries.remove(at);
        report.modules_dropped += 1;
        return None;
    };
    entries[at] = (Value::String(e.clone()), Some(e.clone()));
    let mut t = Table::new();
    t.insert("enabled".into(), Value::Boolean(false));
    t.insert(SUB.into(), sub);
    root.insert(e.clone(), Value::Table(t));
    given.insert(e.clone());
    Some(e)
}

/// The cables the old reader made for a `rack` without `audio`: the modules with audio in
/// series, in their order, from MASTER IN to MASTER OUT.
fn series(entries: &[(Value, Option<String>)]) -> Vec<Value> {
    let mut v = Vec::new();
    let mut prev = "master_in.mix".to_string();
    let keys = entries
        .iter()
        .filter_map(|(_, k)| k.as_deref())
        .take(MAX_MODULES);
    for k in keys.filter(|k| has_audio(k)) {
        v.push(cable(&prev, &main_port(k, false)));
        prev = main_port(k, true);
    }
    v.push(cable(&prev, "master_out.in"));
    v
}

/// The control key `key` of a SUB CLEAN (`sub_clean#2.cutoff_hz`) as the EQ's that took it
/// (`eq#3.sub_clean.cutoff_hz`), by `follow` (the SUB CLEANs and their EQs): `Some(None)` for a
/// SUB CLEAN that was dropped, `None` for another key.
fn followed(key: &str, follow: &[(String, Option<String>)]) -> Option<Option<String>> {
    let (m, rest) = key.split_once('.')?;
    let s = sub_key(m)?;
    let e = follow
        .iter()
        .find(|(f, _)| *f == s)
        .and_then(|(_, e)| e.as_ref());
    Some(e.map(|e| format!("{e}.{SUB}.{rest}")))
}

/// The CV cables and the trims of the SUB CLEANs go to their EQs' controls. A cable into a
/// SUB CLEAN that went nowhere stays as it is, for the reader to drop and count; such a trim
/// goes.
fn follow_cv(root: &mut Table, follow: &[(String, Option<String>)]) {
    if let Some(Value::Array(cv)) = root.get_mut("cv") {
        for c in cv.iter_mut() {
            let to = c.get("to").and_then(Value::as_str);
            if let Some(Some(key)) = to.and_then(|k| followed(k, follow)) {
                set_end(c, "to", &key);
            }
        }
    }
    if let Some(Value::Table(trims)) = root.get_mut("cv_trim") {
        let old = std::mem::take(trims);
        for (k, v) in old {
            match followed(&k, follow) {
                None => {
                    trims.insert(k, v);
                }
                Some(Some(key)) => {
                    trims.insert(key, v);
                }
                Some(None) => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    //! The old files against the version 4 files of the same rack, written by hand. That an EQ
    //! with only SUB CLEAN on is the old SUB CLEAN module bit for bit is `orb-engine`'s
    //! `an_eq_with_only_sub_clean_on_is_the_old_sub_clean_module_bit_for_bit`; that the
    //! default patch is the fixed chain, its `equivalence.rs`.

    use orb_engine::master_rack::params::ParamRef;
    use orb_engine::master_rack::{RackSettings, SongTransport, process_interleaved_f32_keyed};

    use super::super::{CableReport, RackCvTrims, from_text_rack, port_key};
    use super::*;

    fn rbr(version: u8, body: &str) -> String {
        format!("format = \"OpenRB-F38 Master Rack\"\nversion = {version}\n{body}")
    }

    fn read(text: &str) -> (RackSettings, RackCvTrims, CableReport) {
        from_text_rack(text).unwrap_or_else(|e| panic!("{e}: {text}"))
    }

    fn keys(s: &RackSettings) -> Vec<String> {
        s.patch.modules().iter().map(|&m| module_key(m)).collect()
    }

    fn cables(s: &RackSettings) -> Vec<(String, String)> {
        let mut v: Vec<_> = s
            .patch
            .cables()
            .map(|(f, t)| (port_key(f, true), port_key(t, false)))
            .collect();
        v.sort();
        v
    }

    /// A loud signal with deep bass and LFO-driven cables running: three seconds.
    fn render(s: &RackSettings) -> Vec<u32> {
        let mut x = 7u32;
        let signal: Vec<i16> = (0..2 * 132_300)
            .map(|i| {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let noise = (x >> 17) as i16 as f64 / 32_768.0;
                let v = 0.4 * (i as f64 * 0.05).sin() + 0.35 * (i as f64 * 0.0012).sin();
                ((v + 0.2 * noise) * 24_000.0) as i16
            })
            .collect();
        let t = SongTransport {
            tempo: 131_000,
            start_ticks: 0.0,
        };
        let out = process_interleaved_f32_keyed(s, &signal, &[], t);
        out.iter().map(|v| v.to_bits()).collect()
    }

    /// The old file reads as the version 4 file, with nothing dropped, renders the same
    /// samples, and its SUB CLEAN `sub` (the EQ instance) is heard.
    fn same_rack(old: &str, new: &str, sub: usize) {
        let (a, ta, ra) = read(old);
        let (b, tb, rb) = read(new);
        assert_eq!(ra, CableReport::default(), "{old}");
        assert_eq!(rb, CableReport::default(), "{new}");
        assert_eq!(keys(&a), keys(&b));
        assert_eq!(cables(&a), cables(&b));
        assert_eq!(a, b);
        assert_eq!(ta, tb);
        let sound = render(&a);
        assert_eq!(sound, render(&b));
        let mut off = a;
        off.banks[sub].sub_clean.enabled = false;
        assert_ne!(sound, render(&off), "SUB CLEAN of instance {sub} is heard");
    }

    #[test]
    fn a_sub_clean_before_an_eq_folds_into_it() {
        let old = rbr(
            3,
            r#"rack = ["eq", "sub_clean#2", "eq#3", "compressor"]
audio = [
  { from = "master_in.mix", to = "eq.in" },
  { from = "eq.out", to = "sub_clean#2.in" },
  { from = "sub_clean#2.out", to = "eq#3.in" },
  { from = "eq#3.out", to = "compressor.in" },
  { from = "compressor.out", to = "master_out.in" },
]
[eq]
enabled = true
[[eq.bands]]
enabled = true
freq = 200
gain_db = -5
q = 2
["sub_clean#2"]
enabled = true
cutoff_hz = 35
["eq#3"]
enabled = false
output_db = 3
[compressor]
enabled = true
threshold_db = -25
ratio = 6
"#,
        );
        let new = rbr(
            4,
            r#"rack = ["eq", "eq#3", "compressor"]
audio = [
  { from = "master_in.mix", to = "eq.in" },
  { from = "eq.out", to = "eq#3.in" },
  { from = "eq#3.out", to = "compressor.in" },
  { from = "compressor.out", to = "master_out.in" },
]
[eq]
enabled = true
[[eq.bands]]
enabled = true
freq = 200
gain_db = -5
q = 2
[eq.sub_clean]
enabled = false
["eq#3"]
enabled = false
output_db = 3
["eq#3".sub_clean]
enabled = true
cutoff_hz = 35
[compressor]
enabled = true
threshold_db = -25
ratio = 6
"#,
        );
        same_rack(&old, &new, 2);
    }

    #[test]
    fn a_sub_clean_without_an_eq_after_it_becomes_a_flat_eq_in_its_place() {
        let old = rbr(
            3,
            r#"rack = ["sub_clean", "stereo", "eq", "saturation"]
audio = [
  { from = "master_in.mix", to = "sub_clean.in" },
  { from = "sub_clean.out", to = "stereo.in" },
  { from = "stereo.out", to = "eq.in" },
  { from = "eq.out", to = "saturation.in" },
  { from = "saturation.out", to = "master_out.in" },
]
[sub_clean]
cutoff_hz = 40
[stereo]
enabled = true
width = 1.8
[eq]
enabled = true
[saturation]
enabled = true
drive = 8
"#,
        );
        let new = rbr(
            4,
            r#"rack = ["eq#2", "stereo", "eq", "saturation"]
audio = [
  { from = "master_in.mix", to = "eq#2.in" },
  { from = "eq#2.out", to = "stereo.in" },
  { from = "stereo.out", to = "eq.in" },
  { from = "eq.out", to = "saturation.in" },
  { from = "saturation.out", to = "master_out.in" },
]
["eq#2"]
enabled = false
["eq#2".sub_clean]
cutoff_hz = 40
[stereo]
enabled = true
width = 1.8
[eq]
enabled = true
[eq.sub_clean]
enabled = false
[saturation]
enabled = true
drive = 8
"#,
        );
        same_rack(&old, &new, 1);
        // the last module, into MASTER OUT
        let old = rbr(
            3,
            r#"rack = ["saturation", "sub_clean#4"]
audio = [
  { from = "master_in.mix", to = "saturation.in" },
  { from = "saturation.out", to = "sub_clean#4.in" },
  { from = "sub_clean#4.out", to = "master_out.in" },
]
[saturation]
enabled = true
["sub_clean#4"]
cutoff_hz = 39
"#,
        );
        let new = rbr(
            4,
            r#"rack = ["saturation", "eq"]
audio = [
  { from = "master_in.mix", to = "saturation.in" },
  { from = "saturation.out", to = "eq.in" },
  { from = "eq.out", to = "master_out.in" },
]
[saturation]
enabled = true
[eq]
enabled = false
[eq.sub_clean]
cutoff_hz = 39
"#,
        );
        same_rack(&old, &new, 0);
    }

    /// Two SUB CLEANs in a row: the first takes a flat EQ, the second folds into the EQ after
    /// it; and a rack without `audio`, cabled in series as before.
    #[test]
    fn sub_cleans_in_a_row_and_a_rack_without_audio() {
        let old = rbr(
            3,
            r#"rack = ["sub_clean", "sub_clean#2", "eq#2"]
[sub_clean]
cutoff_hz = 20
["sub_clean#2"]
cutoff_hz = 40
["eq#2"]
enabled = true
"#,
        );
        let new = rbr(
            4,
            r#"rack = ["eq", "eq#2"]
[eq]
enabled = false
[eq.sub_clean]
cutoff_hz = 20
["eq#2"]
enabled = true
["eq#2".sub_clean]
cutoff_hz = 40
"#,
        );
        same_rack(&old, &new, 1);
        same_rack(&old, &new, 0);
        let (s, _, _) = read(&old);
        assert_eq!(
            cables(&s),
            [
                ("eq#2.out".into(), "master_out.in".into()),
                ("eq.out".into(), "eq#2.in".into()),
                ("master_in.mix".into(), "eq.in".into()),
            ]
        );
    }

    /// The CV cables and the trims of a SUB CLEAN go to its EQ's controls.
    #[test]
    fn cv_cables_and_trims_follow_the_sub_clean_to_its_eq() {
        let old = rbr(
            3,
            r#"rack = ["lfo", "sub_clean", "eq", "sub_clean#2", "saturation"]
audio = [
  { from = "master_in.mix", to = "sub_clean.in" },
  { from = "sub_clean.out", to = "eq.in" },
  { from = "eq.out", to = "sub_clean#2.in" },
  { from = "sub_clean#2.out", to = "saturation.in" },
  { from = "saturation.out", to = "master_out.in" },
]
[lfo.lfo1]
on = true
rate_hz = 7
[sub_clean]
cutoff_hz = 22
[eq]
enabled = false
["sub_clean#2"]
enabled = false
[saturation]
enabled = true
drive = 7
[[cv]]
from = "lfo1.out1"
to = "sub_clean.cutoff_hz"
trim = 0.9
[[cv]]
from = "lfo2.out1"
to = "sub_clean#2.enabled"
trim = 1.0
[cv_trim]
"sub_clean#2.cutoff_hz" = 0.3
"sub_clean#3.cutoff_hz" = 0.2
"#,
        );
        let new = rbr(
            4,
            r#"rack = ["lfo", "eq", "eq#2", "saturation"]
audio = [
  { from = "master_in.mix", to = "eq.in" },
  { from = "eq.out", to = "eq#2.in" },
  { from = "eq#2.out", to = "saturation.in" },
  { from = "saturation.out", to = "master_out.in" },
]
[lfo.lfo1]
on = true
rate_hz = 7
[eq]
enabled = false
[eq.sub_clean]
cutoff_hz = 22
["eq#2"]
enabled = false
["eq#2".sub_clean]
enabled = false
[saturation]
enabled = true
drive = 7
[[cv]]
from = "lfo1.out1"
to = "eq.sub_clean.cutoff_hz"
trim = 0.9
[[cv]]
from = "lfo2.out1"
to = "eq#2.sub_clean.enabled"
trim = 1.0
[cv_trim]
"eq#2.sub_clean.cutoff_hz" = 0.3
"#,
        );
        same_rack(&old, &new, 0);
        let (s, trims, _) = read(&old);
        assert_eq!(s.cv.cables().count(), 2);
        let key = |k: &str| ParamRef::from_key(k).unwrap();
        assert!(s.cv.cable_into(key("eq#2.sub_clean.enabled")).is_some());
        assert_eq!(trims.get(key("eq#2.sub_clean.cutoff_hz")), 0.3);
    }

    /// A version 2 file (no `rack`): SUB CLEAN #1 into ORB-EQ1 #1, its cables too.
    #[test]
    fn a_version_2_sub_clean_is_the_first_eqs() {
        let body = r#"[sub_clean]
cutoff_hz = 39
[eq]
enabled = true
[lfo.lfo1]
on = true
[[cv]]
from = "lfo1.out1"
to = "sub_clean.cutoff_hz"
trim = 0.8
"#;
        let new = r#"[eq]
enabled = true
[eq.sub_clean]
cutoff_hz = 39
[lfo.lfo1]
on = true
[[cv]]
from = "lfo1.out1"
to = "eq.sub_clean.cutoff_hz"
trim = 0.8
"#;
        let (a, _, ra) = read(&rbr(2, body));
        let (b, _, rb) = read(&rbr(4, new));
        assert_eq!((ra, rb), (CableReport::default(), CableReport::default()));
        assert_eq!(a.banks[0].sub_clean.cutoff_hz, 39.0);
        assert_eq!(a, b);
        // a version 1 file has no cables; its SUB CLEAN is the first EQ's too
        let (a, _, _) = read(&rbr(1, "[sub_clean]\nenabled = false\n"));
        assert!(!a.banks[0].sub_clean.enabled);
    }

    /// With the four copies of ORB-EQ1 taken, a SUB CLEAN that feeds none of them is dropped
    /// and counted, and what fed it feeds what it fed (the user's decision, task-236).
    #[test]
    fn a_sub_clean_that_needs_a_fifth_eq_is_dropped_and_counted() {
        let old = rbr(
            3,
            r#"rack = ["eq", "eq#2", "eq#3", "eq#4", "saturation", "sub_clean", "limiter"]
audio = [
  { from = "master_in.mix", to = "eq.in" },
  { from = "eq.out", to = "eq#2.in" },
  { from = "eq#2.out", to = "eq#3.in" },
  { from = "eq#3.out", to = "eq#4.in" },
  { from = "eq#4.out", to = "saturation.in" },
  { from = "saturation.out", to = "sub_clean.in" },
  { from = "sub_clean.out", to = "limiter.in" },
  { from = "limiter.out", to = "master_out.in" },
]
[[cv]]
from = "lfo1.out1"
to = "sub_clean.cutoff_hz"
"#,
        );
        let (s, _, report) = read(&old);
        assert_eq!(
            keys(&s),
            ["eq", "eq#2", "eq#3", "eq#4", "saturation", "limiter"]
        );
        assert!(cables(&s).contains(&("saturation.out".into(), "limiter.in".into())));
        assert_eq!(report.modules_dropped, 1);
        assert_eq!(report.dropped, 1, "its CV cable");
        assert!(s.banks.iter().all(|b| !b.sub_clean.enabled));
    }

    /// A dropped SUB CLEAN with extra cables on its ports (by hand: a port takes one cable, the
    /// old reader kept the first valid one of each and dropped the rest): the pair the old
    /// reader kept is joined, so what it fed keeps its input, and the extra cables are still
    /// dropped and counted, also when the first cable into it was the invalid one.
    #[test]
    fn a_dropped_sub_clean_with_extra_cables_keeps_the_chain_connected() {
        for first in ["", "  { from = \"nowhere.out\", to = \"sub_clean.in\" },\n"] {
            let old = rbr(
                3,
                &format!(
                    r#"rack = ["eq", "eq#2", "eq#3", "eq#4", "splitter", "sub_clean", "mixer"]
audio = [
  {{ from = "master_in.mix", to = "eq.in" }},
  {{ from = "eq.out", to = "eq#2.in" }},
  {{ from = "eq#2.out", to = "eq#3.in" }},
  {{ from = "eq#3.out", to = "eq#4.in" }},
  {{ from = "eq#4.out", to = "splitter.in" }},
{first}  {{ from = "splitter.out_a", to = "sub_clean.in" }},
  {{ from = "splitter.out_b", to = "sub_clean.in" }},
  {{ from = "sub_clean.out", to = "mixer.in1" }},
  {{ from = "sub_clean.out", to = "mixer.in2" }},
  {{ from = "mixer.out", to = "master_out.in" }},
]
"#
                ),
            );
            let (s, _, report) = read(&old);
            assert_eq!(
                keys(&s),
                ["eq", "eq#2", "eq#3", "eq#4", "splitter", "mixer"]
            );
            let c = cables(&s);
            assert!(
                c.contains(&("splitter.out_a".into(), "mixer.in1".into())),
                "{c:?}"
            );
            assert!(
                c.contains(&("mixer.out".into(), "master_out.in".into())),
                "{c:?}"
            );
            assert!(!c.iter().any(|(_, to)| to == "mixer.in2"), "{c:?}");
            assert!(!c.iter().any(|(from, _)| from == "splitter.out_b"), "{c:?}");
            assert_eq!(report.modules_dropped, 1);
            // as the old reader: the second cable into it and the second out of it (and the
            // invalid first one)
            let extra = if first.is_empty() { 2 } else { 3 };
            assert_eq!(report.audio_dropped, extra, "{old}");
        }
    }

    #[test]
    fn the_old_keys_read_as_they_were_written() {
        assert_eq!(sub_key("sub_clean#1").as_deref(), Some("sub_clean"));
        assert_eq!(sub_key("sub_clean#4").as_deref(), Some("sub_clean#4"));
        for bad in ["sub_clean#5", "sub_clean#0", "sub_clean#22", "eq", "sub"] {
            assert_eq!(sub_key(bad), None, "{bad}");
        }
        assert_eq!(canon_port("eq#1.in"), "eq.in");
        assert_eq!(canon_port("master_in.mix"), "master_in.mix");
        let follow = [("sub_clean#2".to_string(), Some("eq#3".to_string()))];
        assert_eq!(
            followed("sub_clean#2.cutoff_hz", &follow),
            Some(Some("eq#3.sub_clean.cutoff_hz".into()))
        );
        assert_eq!(followed("sub_clean.enabled", &follow), Some(None));
        assert_eq!(followed("eq.enabled", &follow), None);
    }
}
