//! The AI song format's export (`orb song export`, docs/ai_song_format.md section 15): an `.rbs`
//! song (RBS 4.x or ReBirth 1.x) becomes a document of the format.
//!
//! The values are the ones the original's load makes of the file: the export reads the engine's
//! model of the song (`orb_engine::load`), which already holds the version paths of
//! `docs/song_load.md` section 2 (the 4.1 mixer's channels all on, the 808 tom tunings of files
//! before 4.2, the 4.0 mixer chunk and track, the vintage byte of files before 4.2) and only the
//! track events the load accepts, so the import builds a 4.2 file that plays the same. A song
//! without `preserve` is rebuilt from these values; `preserve` keeps the bytes of every chunk the
//! rebuilt one does not reproduce (`preserve.rs` puts them back).

use std::collections::BTreeMap;
use std::path::Path;

use orb_engine::song::{DrumPattern, Pattern303, Song as EngineSong};

use super::iff::{self, DEVICE_KEYS};
use super::json::J;
use super::tables::*;
use super::{base64_encode, import_text};
use crate::Fail;

/// What to write.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// Every key of every section and all 32 patterns, not only the values that differ from a new
    /// song's.
    pub full: bool,
    /// The `preserve` object (RBS 4.x files only).
    pub preserve: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            full: false,
            preserve: true,
        }
    }
}

/// The document and what the format could not say.
#[derive(Debug)]
pub struct Exported {
    /// The document, pretty-printed, ending with a line break.
    pub text: String,
    /// Each thing of the file the document does not hold (only `preserve` keeps it).
    pub warnings: Vec<String>,
}

/// The song information of a file.
struct Info {
    title: String,
    text: String,
    web_page: String,
    show_on_open: bool,
    copyright: String,
}

const KEYS: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];
const MACHINES: [&str; 4] = ["tb303_1", "tb303_2", "tr808", "tr909"];
/// The last position the format can say (docs/ai_song_format.md section 4: bar 999, beat 4,
/// 16th 4, 32nd 2).
const LAST_POS: u32 = 31967;

/// Exports an RBS 4.x song.
pub fn export_rbs(song: &rbs::Song, opts: Options) -> Result<Exported, String> {
    let loaded = orb_engine::load::load(song).map_err(|e| e.to_string())?;
    let info = Info {
        title: song.usri.window_title.clone(),
        text: song.usri.text.clone(),
        web_page: song.usri.web_page.clone(),
        show_on_open: song.usri.show_on_open != 0,
        copyright: song.head.copyright.clone(),
    };
    let mut w = Warnings::default();
    if !opts.preserve {
        // with `preserve` these bytes are kept; without it they are lost
        lost_bytes(song, &mut w);
    }
    let mut doc = build(&loaded.song, &info, opts.full, &mut w);
    if opts.preserve {
        let kept = preserve(song, &doc)?;
        if let (J::Obj(o), J::Obj(k)) = (&mut doc, &kept)
            && !k.is_empty()
        {
            o.push(("preserve".into(), kept));
        }
    }
    Ok(Exported {
        text: doc.to_text(),
        warnings: w.list,
    })
}

/// Exports a ReBirth 1.x song: what the original's import makes of it, as a 4.2 song. A 1.x
/// song has no copyright, no mod and no chunk bytes of its own, so there is no `preserve`.
pub fn export_1x(song: &rbs::rb1x::Song1x, opts: Options) -> Result<Exported, String> {
    let engine = orb_engine::load::convert_1x(song).map_err(|e| e.to_string())?;
    let u = crate::info::Usri1x::of(song);
    let info = Info {
        title: u.title,
        text: u.text,
        web_page: u.web_page,
        show_on_open: u.show_on_open != 0,
        copyright: String::new(),
    };
    let mut w = Warnings::default();
    let doc = build(&engine, &info, opts.full, &mut w);
    Ok(Exported {
        text: doc.to_text(),
        warnings: w.list,
    })
}

/// Exports the song file at `path` (an RBS 4.x file or a ReBirth 1.x file).
pub fn export_file(path: &Path, opts: Options) -> Result<Exported, Fail> {
    let data = std::fs::read(path)
        .map_err(|e| crate::fail(1, format!("{}: cannot read the song: {e}", path.display())))?;
    let bad = |e: String| crate::fail(1, format!("{}: {e}", path.display()));
    if rbs::rb1x::is_1x(&data) {
        let s = rbs::rb1x::Song1x::parse(&data).map_err(|e| bad(e.to_string()))?;
        return export_1x(&s, opts).map_err(bad);
    }
    let s = rbs::Song::parse(&data).map_err(|e| bad(format!("not a valid .rbs song: {e}")))?;
    export_rbs(&s, opts).map_err(bad)
}

/// `orb song export`: writes the document to `output` (the standard output when `None` or `-`);
/// the warnings go to the standard error.
pub fn run_export(input: &Path, output: Option<&Path>, opts: Options) -> Result<(), Fail> {
    let ex = export_file(input, opts)?;
    for w in &ex.warnings {
        eprintln!("warning: {w}");
    }
    match output {
        Some(p) if p != Path::new("-") => {
            std::fs::write(p, &ex.text).map_err(|e| crate::fail(1, format!("{}: {e}", p.display())))
        }
        _ => {
            print!("{}", ex.text);
            Ok(())
        }
    }
}

/// The text of a song file for a prompt: an `.orb.json` as it is, an `.rbs` exported.
pub fn song_text(path: &Path) -> Result<String, Fail> {
    let data =
        std::fs::read(path).map_err(|e| crate::fail(1, format!("{}: {e}", path.display())))?;
    if data.starts_with(b"CAT ") || rbs::rb1x::is_1x(&data) {
        let opts = Options {
            full: false,
            preserve: false,
        };
        return export_file(path, opts).map(|e| e.text);
    }
    String::from_utf8(data)
        .map_err(|e| crate::fail(1, format!("{}: not UTF-8 ({e})", path.display())))
}

// ---------------------------------------------------------------------------- warnings

#[derive(Default)]
struct Warnings {
    list: Vec<String>,
}

impl Warnings {
    fn add(&mut self, s: impl Into<String>) {
        let s = s.into();
        if !self.list.contains(&s) {
            self.list.push(s);
        }
    }
}

/// The bytes of the file that the engine's model does not keep and the format cannot say.
fn lost_bytes(song: &rbs::Song, w: &mut Warnings) {
    for (i, t) in song.tb303.iter().enumerate() {
        let n = t
            .patterns
            .iter()
            .flat_map(|p| p.steps.iter())
            .filter(|s| s.flags_hi != 0)
            .count();
        if n > 0 {
            w.add(format!(
                "tb303_{}: {n} step(s) with the unused flag bits 5..7 set",
                i + 1
            ));
        }
    }
    let high = |d: &rbs::Drums, max: u8| {
        d.patterns
            .iter()
            .flat_map(|p| p.steps.iter().flatten())
            .filter(|b| **b > max)
            .count()
    };
    let n = high(&song.tr808, 1);
    if n > 0 {
        w.add(format!(
            "tr808: {n} step byte(s) above 1 (the original plays them as 1)"
        ));
    }
    let n = high(&song.tr909, 4);
    if n > 0 {
        w.add(format!("tr909: {n} step byte(s) above 4 (written as F)"));
    }
    if !song.glob.mod_ftp.is_empty() || !song.glob.mod_www.is_empty() {
        w.add("the mod's ftp and www addresses");
    }
}

// ---------------------------------------------------------------------------- the document

fn nl(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\r', "\n")
}

fn pos_text(pos: u32) -> String {
    let (bar, r) = (pos / 32 + 1, pos % 32);
    let (beat, s16, s32) = (r / 8 + 1, r % 8 / 2 + 1, r % 2 + 1);
    if s32 == 2 {
        format!("{bar}.{beat}.{s16}.2")
    } else {
        format!("{bar}.{beat}.{s16}")
    }
}

fn pat_name(i: u8) -> String {
    format!("{}{}", (b'A' + i / 8) as char, i % 8 + 1)
}

/// A value of a field in the document.
fn value(kind: Kind, v: u8, what: &str, w: &mut Warnings) -> J {
    match kind {
        Kind::Int(lo, hi) => {
            let c = v.clamp(lo, hi);
            if c != v {
                w.add(format!(
                    "{what}: the value {v} is outside {lo}..{hi} (written as {c})"
                ));
            }
            J::int(c)
        }
        Kind::Bool => J::Bool(v != 0),
        Kind::Enum(names) => {
            // The DLL plays any non-zero byte of a two-name switch as the second name.
            let i = if (v as usize) < names.len() {
                v as usize
            } else if names.len() == 2 {
                1
            } else {
                w.add(format!(
                    "{what}: the value {v} names nothing (written as {})",
                    names[0]
                ));
                0
            };
            J::str(names[i])
        }
        Kind::Pattern => {
            if v > 31 {
                w.add(format!(
                    "{what}: the pattern {v} is outside 0..31 (written as D8)"
                ));
            }
            J::str(pat_name(v.min(31)))
        }
    }
}

fn step303(s: &orb_engine::song::Step303, w: &mut Warnings, what: &str) -> String {
    if s.note > 12 {
        w.add(format!("{what}: the note {} is above C3", s.note));
    }
    let note = s.note.min(12) as usize;
    let key = if note == 12 {
        "C3".to_string()
    } else {
        format!("{}2", KEYS[note])
    };
    let mut t = String::new();
    if s.rest != 0 {
        if s.note == 0 && s.slide == 0 && s.accent == 0 && s.up == 0 && s.down == 0 {
            return "-".into();
        }
        t.push_str("- ");
    }
    t.push_str(&key);
    for (on, word) in [
        (s.accent, "acc"),
        (s.slide, "slide"),
        (s.up, "up"),
        (s.down, "down"),
    ] {
        if on != 0 {
            t.push(' ');
            t.push_str(word);
        }
    }
    t
}

fn is_rest_step(s: &orb_engine::song::Step303) -> bool {
    s.rest != 0 && s.note == 0 && s.slide == 0 && s.accent == 0 && s.up == 0 && s.down == 0
}

/// The length of a pattern, and the number of steps (or characters) to write.
fn extent(length: u8, beyond_default: bool, what: &str, w: &mut Warnings) -> (u8, usize) {
    let l = length.clamp(1, 16);
    if l != length {
        w.add(format!(
            "{what}: the length {length} is outside 1..16 (written as {l})"
        ));
    }
    (l, if beyond_default { l as usize } else { 16 })
}

fn pattern303(p: &Pattern303, full: bool, what: &str, w: &mut Warnings) -> Option<J> {
    let (length, n) = extent(
        p.length,
        p.steps[(p.length.clamp(1, 16) as usize).min(16)..]
            .iter()
            .all(is_rest_step),
        what,
        w,
    );
    let steps_default = p.steps[..n].iter().all(is_rest_step);
    if !full && length == 16 && p.shuffle == 0 && steps_default {
        return None;
    }
    let mut m = Vec::new();
    if length != 16 || full {
        m.push(("length".to_string(), J::int(length)));
    }
    if p.shuffle != 0 || full {
        m.push(("shuffle".to_string(), J::Bool(p.shuffle != 0)));
    }
    if !steps_default || full {
        let steps = p.steps[..n]
            .iter()
            .enumerate()
            .map(|(i, s)| J::Str(step303(s, w, &format!("{what}.steps[{i}]"))))
            .collect();
        m.push(("steps".to_string(), J::Arr(steps)));
    }
    Some(J::Obj(m))
}

fn drum_char(b: u8, is909: bool, acc_row: bool, what: &str, w: &mut Warnings) -> char {
    match (b, is909, acc_row) {
        (0, ..) => '.',
        (_, false, _) => 'x',
        (2, true, true) => 'x',
        (b, true, true) => {
            w.add(format!(
                "{what}: an accent byte {b} (written as x, which makes it 2)"
            ));
            'x'
        }
        (1, true, false) => 'x',
        (2, true, false) => 'X',
        (3, true, false) => 'f',
        (4, true, false) => 'F',
        _ => 'F',
    }
}

fn pattern_drum(
    p: &DrumPattern,
    is909: bool,
    full: bool,
    what: &str,
    w: &mut Warnings,
) -> Option<J> {
    let names = if is909 { &ROWS_909 } else { &ROWS_808 };
    let l = p.length.clamp(1, 16) as usize;
    let beyond_default = p.steps[l..].iter().all(|s| s.iter().all(|b| *b == 0));
    let (length, n) = extent(p.length, beyond_default, what, w);
    let mut rows = Vec::new();
    for (col, name) in names.iter().enumerate() {
        let row: String = (0..n)
            .map(|s| {
                drum_char(
                    p.steps[s][col],
                    is909,
                    col == 0,
                    &format!("{what}.rows.{name}"),
                    w,
                )
            })
            .collect();
        if full || row.contains(|c| c != '.') {
            rows.push((name.to_string(), J::Str(row)));
        }
    }
    if !full && length == 16 && p.shuffle == 0 && rows.is_empty() {
        return None;
    }
    let mut m = Vec::new();
    if length != 16 || full {
        m.push(("length".to_string(), J::int(length)));
    }
    if p.shuffle != 0 || full {
        m.push(("shuffle".to_string(), J::Bool(p.shuffle != 0)));
    }
    if !rows.is_empty() {
        m.push(("rows".to_string(), J::Obj(rows)));
    }
    Some(J::Obj(m))
}

/// The static values of a section: its fields (the ones that differ from a new song's, or all
/// of them with `full`) and its patterns.
fn section(
    sec: &Sec,
    params: &[u8],
    patterns: Option<J>,
    full: bool,
    w: &mut Warnings,
) -> Option<J> {
    let mut m = Vec::new();
    for f in sec.fields {
        let v = params[f.ctrl as usize];
        if full || v != f.def {
            let what = format!("{}.{}", sec.name, f.key);
            m.push((f.key.to_string(), value(f.kind, v, &what, w)));
        }
    }
    if let Some(p) = patterns {
        m.push(("patterns".to_string(), p));
    }
    (!m.is_empty()).then_some(J::Obj(m))
}

/// The mixer section.
fn mixer(e: &EngineSong, full: bool, w: &mut Warnings) -> Option<J> {
    let mx = &e.mixer;
    let mut m = Vec::new();
    if full || mx.master != 100 {
        m.push((
            "master".to_string(),
            value(Kind::Int(0, 127), mx.master, "mixer.master", w),
        ));
    }
    let comp = value(Kind::Enum(&COMP_ROUTES), mx.comp_id, "mixer.comp", w);
    if full || mx.comp_id != 0 {
        m.push(("comp".to_string(), comp));
    }
    let pcf = value(Kind::Enum(&PCF_ROUTES), mx.pcf_id, "mixer.pcf", w);
    if full || mx.pcf_id != 0 {
        m.push(("pcf".to_string(), pcf));
    }
    for (c, name) in MACHINES.iter().enumerate() {
        let ch = &mx.channels;
        let vals = [
            ch[c].enabled,
            ch[c].level,
            ch[c].pan,
            ch[c].delay_send,
            ch[c].dist,
        ];
        let defs = [1u8, 100, 64, 0, 0];
        let mut o = Vec::new();
        for (k, key) in CHANNEL_KEYS.iter().enumerate() {
            if full || vals[k] != defs[k] {
                let kind = if matches!(*key, "on" | "dist") {
                    Kind::Bool
                } else {
                    Kind::Int(0, 127)
                };
                let what = format!("mixer.{name}.{key}");
                o.push((key.to_string(), value(kind, vals[k], &what, w)));
            }
        }
        if !o.is_empty() {
            m.push((name.to_string(), J::Obj(o)));
        }
    }
    (!m.is_empty()).then_some(J::Obj(m))
}

/// One automatable control of a track.
struct Target {
    /// The key in `automation` (`tb303_1.cutoff`); for a machine's on and pattern the key in an
    /// arrangement entry.
    key: String,
    ctrl: u8,
    kind: Kind,
    def: u8,
}

fn targets(track: usize) -> Vec<Target> {
    if track == 0 {
        let mut v = vec![
            Target {
                key: "mixer.comp".into(),
                ctrl: 1,
                kind: Kind::Enum(&COMP_ROUTES),
                def: 0,
            },
            Target {
                key: "mixer.pcf".into(),
                ctrl: 2,
                kind: Kind::Enum(&PCF_ROUTES),
                def: 0,
            },
        ];
        for (c, m) in MACHINES.iter().enumerate() {
            for (k, (key, def)) in [("level", 100), ("pan", 64), ("delay_send", 0), ("dist", 0)]
                .into_iter()
                .enumerate()
            {
                v.push(Target {
                    key: format!("mixer.{m}.{key}"),
                    ctrl: (6 + 6 * c + k) as u8,
                    kind: if k == 3 {
                        Kind::Bool
                    } else {
                        Kind::Int(0, 127)
                    },
                    def,
                });
            }
        }
        return v;
    }
    let sec = SECS
        .iter()
        .find(|s| s.track == track)
        .expect("a track with a section");
    sec.fields
        .iter()
        .map(|f| Target {
            key: format!("{}.{}", sec.name, f.key),
            ctrl: f.ctrl,
            kind: f.kind,
            def: f.def,
        })
        .collect()
}

/// The static value of controller `ctrl` of a track: the chunk's byte, as the load makes it.
fn static_of(e: &EngineSong, track: usize, ctrl: u8) -> u8 {
    let i = ctrl as usize;
    match track {
        0 => match ctrl {
            1 => e.mixer.comp_id,
            2 => e.mixer.pcf_id,
            _ => {
                let (c, k) = ((i - 6) / 6, (i - 6) % 6);
                let ch = &e.mixer.channels[c];
                [ch.level, ch.pan, ch.delay_send, ch.dist][k]
            }
        },
        1 | 2 => e.tb303[track - 1].params[i],
        3 => e.tr808.params[i],
        4 => e.tr909.params[i],
        5 => e.delay.params[i],
        6 => e.dist.params[i],
        7 => e.pcf.params[i],
        _ => e.comp.params[i],
    }
}

/// The events of one track by (position, controller), each controller once per position as the
/// DLL's list holds them (the last value wins); a machine's on and pattern events move to the
/// next bar start, where the original latches them.
fn track_events(e: &EngineSong, track: usize, w: &mut Warnings) -> BTreeMap<(u32, u8), u8> {
    let machine = (1..=4).contains(&track);
    let name = rbs::TRACK_NAMES[track];
    let mut map = BTreeMap::new();
    for ev in &e.tracks[track] {
        let mut pos = ev.tick / 24;
        if ev.tick % 24 != 0 {
            w.add(format!(
                "track {name}: an event off the 32nd-note grid (ticks {})",
                ev.tick
            ));
        }
        if machine && ev.ctrl <= 1 && pos % 32 != 0 {
            w.add(format!(
                "track {name}: a controller {} event at {} moves to the next bar start, \
                 where the original latches it",
                ev.ctrl,
                pos_text(pos)
            ));
            pos = pos.div_ceil(32) * 32;
        }
        if pos > LAST_POS {
            w.add(format!("track {name}: an event after bar 999 is dropped"));
            continue;
        }
        map.insert((pos, ev.ctrl), ev.value);
    }
    map
}

/// The points of one control: its position-0 value when it is not the static one (the
/// constructor's default when the file has none), then the events after position 0.
fn points(map: &BTreeMap<(u32, u8), u8>, ctrl: u8, stat: u8, def: u8) -> Vec<(u32, u8)> {
    let mut v = Vec::new();
    let p0 = map.get(&(0, ctrl)).copied().unwrap_or(def);
    if p0 != stat {
        v.push((0, p0));
    }
    v.extend(
        map.range((1, 0)..)
            .filter(|((_, c), _)| *c == ctrl)
            .map(|((p, _), x)| (*p, *x)),
    );
    v
}

/// The points of one target with every run that is exactly a ramp folded into one (docs
/// sections 12 and 15, task-230): from each point, the longest run of points `i..=j` (`j >= i +
/// 2`, so that at least one point goes) whose ramp from point `i` to point `j` expands to
/// exactly these points; point `j` may start the next ramp. Only a numeric target with every
/// value in its range folds (an out-of-range value is written clamped, so it is not the event).
/// The result is expanded again with the import's rule and must give the same events, else the
/// points are written as they are: folding is lossless or not done.
fn fold_ramps(points: Vec<(u32, u8)>, kind: Kind) -> Vec<(u32, u8, bool)> {
    let flat = |points: Vec<(u32, u8)>| points.into_iter().map(|(p, v)| (p, v, false)).collect();
    let Kind::Int(lo, hi) = kind else {
        return flat(points);
    };
    if points.iter().any(|&(_, v)| v < lo || v > hi) {
        return flat(points);
    }
    let mut out = Vec::with_capacity(points.len());
    let mut i = 0;
    while i < points.len() {
        // A ramp's events between its points step one way: the candidates end at most one
        // point after the strictly monotone run that starts at point i.
        let mut end = i + 1;
        if let Some(&(_, v1)) = points.get(i + 1) {
            let dir = v1.cmp(&points[i].1);
            if dir != std::cmp::Ordering::Equal {
                while end + 1 < points.len() && points[end + 1].1.cmp(&points[end].1) == dir {
                    end += 1;
                }
                end = (end + 1).min(points.len() - 1);
            }
        }
        match (i + 2..=end).rev().find(|&j| is_ramp(&points[i..=j])) {
            Some(j) => {
                out.push((points[i].0, points[i].1, true));
                i = j;
            }
            None => {
                out.push((points[i].0, points[i].1, false));
                i += 1;
            }
        }
    }
    if super::import::expand_points(&out) == points {
        out
    } else {
        flat(points)
    }
}

/// Whether the ramp from the first point of `run` to its last expands to exactly `run`. The
/// ramp's value is monotone, so it is enough that each inner point has the ramp's value and
/// differs from the point before it, and that the value before each point (one 32nd note
/// earlier) is still the previous point's: then nothing changes between two points.
fn is_ramp(run: &[(u32, u8)]) -> bool {
    let ((a, va), (b, vb)) = (run[0], run[run.len() - 1]);
    let f = |p: u32| super::import::ramp_value(a, va, b, vb, p);
    for k in 1..run.len() {
        let ((q, prev), (p, v)) = (run[k - 1], run[k]);
        let inner = k + 1 < run.len();
        if inner && (v == prev || f(p) != i64::from(v)) {
            return false;
        }
        if p - 1 > q && f(p - 1) != i64::from(prev) {
            return false;
        }
    }
    true
}

fn arrangement(e: &EngineSong, w: &mut Warnings) -> Option<J> {
    let mut out = Vec::new();
    for (m, name) in MACHINES.iter().enumerate() {
        let track = m + 1;
        let map = track_events(e, track, w);
        let mut entries: BTreeMap<u32, (Option<u8>, Option<u8>)> = BTreeMap::new();
        for (ctrl, def) in [(1u8, 0u8), (0, 1)] {
            let stat = static_of(e, track, ctrl);
            for (pos, v) in points(&map, ctrl, stat, def) {
                let slot = entries.entry(pos).or_default();
                if ctrl == 1 {
                    slot.0 = Some(v);
                } else {
                    slot.1 = Some(v);
                }
            }
        }
        if entries.is_empty() {
            continue;
        }
        let list = entries
            .into_iter()
            .map(|(pos, (pat, on))| {
                let mut o = vec![("at".to_string(), J::str((pos / 32 + 1).to_string()))];
                if let Some(p) = pat {
                    let what = format!("arrangement.{name}");
                    o.push(("pattern".to_string(), value(Kind::Pattern, p, &what, w)));
                }
                if let Some(x) = on {
                    o.push(("on".to_string(), J::Bool(x != 0)));
                }
                J::Obj(o)
            })
            .collect();
        out.push((name.to_string(), J::Arr(list)));
    }
    (!out.is_empty()).then_some(J::Obj(out))
}

fn automation(e: &EngineSong, w: &mut Warnings) -> Option<J> {
    let mut out: Vec<(String, J)> = Vec::new();
    for track in 0..9 {
        let map = track_events(e, track, w);
        let machine = (1..=4).contains(&track);
        for t in targets(track) {
            if machine && t.ctrl <= 1 {
                continue;
            }
            let pts = points(&map, t.ctrl, static_of(e, track, t.ctrl), t.def);
            if pts.is_empty() {
                continue;
            }
            let list = fold_ramps(pts, t.kind)
                .into_iter()
                .map(|(pos, v, ramp)| {
                    let mut o = vec![
                        ("at".to_string(), J::str(pos_text(pos))),
                        ("value".to_string(), value(t.kind, v, &t.key, w)),
                    ];
                    if ramp {
                        o.push(("ramp".to_string(), J::Bool(true)));
                    }
                    J::Obj(o)
                })
                .collect();
            out.push((t.key.clone(), J::Arr(list)));
        }
    }
    (!out.is_empty()).then_some(J::Obj(out))
}

fn patterns_j(
    name: &str,
    count: usize,
    pat: impl Fn(usize, &str, &mut Warnings) -> Option<J>,
    w: &mut Warnings,
) -> Option<J> {
    let mut m = Vec::new();
    for p in 0..count {
        let pname = pat_name(p as u8);
        if let Some(j) = pat(p, &format!("{name}.patterns.{pname}"), w) {
            m.push((pname, j));
        }
    }
    (!m.is_empty()).then_some(J::Obj(m))
}

fn build(e: &EngineSong, info: &Info, full: bool, w: &mut Warnings) -> J {
    let g = &e.globals;
    let mut d: Vec<(String, J)> = vec![
        ("format".into(), J::str("orb-song")),
        ("version".into(), J::int(1)),
    ];
    let mut inf = Vec::new();
    let text = nl(&info.text);
    for (k, v) in [
        ("title", &info.title),
        ("text", &text),
        ("web_page", &info.web_page),
    ] {
        if full || !v.is_empty() {
            inf.push((k.to_string(), J::str(v.clone())));
        }
    }
    if full || info.show_on_open {
        inf.push(("show_on_open".into(), J::Bool(info.show_on_open)));
    }
    if full || !info.copyright.is_empty() {
        inf.push(("copyright".into(), J::str(info.copyright.clone())));
    }
    if !inf.is_empty() {
        d.push(("info".into(), J::Obj(inf)));
    }
    if e.mod_name.is_empty() {
        w.add("the mod name is empty (written as the built-in kit)");
    } else if full || e.mod_name != "Standard ReBirth" {
        d.push(("mod".into(), J::str(e.mod_name.clone())));
    }
    if full || g.song_mode != 0 {
        d.push((
            "mode".into(),
            J::str(if g.song_mode != 0 { "song" } else { "pattern" }),
        ));
    }
    let tempo = g.tempo.clamp(20_000, 500_000);
    if tempo != g.tempo {
        w.add(format!(
            "the tempo {} is outside 20..500 (written as {})",
            g.tempo as f64 / 1e3,
            tempo / 1000
        ));
    }
    if full || tempo != 140_000 {
        let n = if tempo.is_multiple_of(1000) {
            (tempo / 1000).to_string()
        } else {
            (tempo as f64 / 1000.0).to_string()
        };
        d.push(("tempo".into(), J::Num(n)));
    }
    if full || g.shuffle != 64 {
        d.push((
            "shuffle".into(),
            value(Kind::Int(0, 127), g.shuffle, "shuffle", w),
        ));
    }
    if full || g.vintage != 0 {
        d.push(("vintage".into(), J::Bool(g.vintage != 0)));
    }
    let (start, end) = (g.loop_start, g.loop_end);
    if start % 768 != 0 || end % 768 != 0 || end <= start || end / 768 > 999 {
        w.add(format!(
            "the loop {start}..{end} ticks is not a whole number of bars (rounded)"
        ));
    }
    let lstart = (start / 768 + 1).min(999);
    let llen = end
        .div_ceil(768)
        .saturating_sub(start / 768)
        .clamp(1, 1000 - lstart);
    let mut lp = Vec::new();
    if full || g.loop_on != 0 {
        lp.push(("on".to_string(), J::Bool(g.loop_on != 0)));
    }
    if full || lstart != 1 {
        lp.push(("start".to_string(), J::int(lstart)));
    }
    if full || llen != 1 {
        lp.push(("length".to_string(), J::int(llen)));
    }
    if !lp.is_empty() {
        d.push(("loop".into(), J::Obj(lp)));
    }
    for (i, sec) in SECS.iter().enumerate().take(4) {
        let (params, pats): (&[u8], Option<J>) = match i {
            0 | 1 => {
                let t = &e.tb303[i];
                (
                    &t.params,
                    patterns_j(
                        sec.name,
                        32,
                        |p, what, w| pattern303(&t.patterns[p], full, what, w),
                        w,
                    ),
                )
            }
            2 => (
                &e.tr808.params,
                patterns_j(
                    sec.name,
                    32,
                    |p, what, w| pattern_drum(&e.tr808.patterns[p], false, full, what, w),
                    w,
                ),
            ),
            _ => (
                &e.tr909.params,
                patterns_j(
                    sec.name,
                    32,
                    |p, what, w| pattern_drum(&e.tr909.patterns[p], true, full, what, w),
                    w,
                ),
            ),
        };
        if let Some(j) = section(sec, params, pats, full, w) {
            d.push((sec.name.into(), j));
        }
    }
    if let Some(j) = mixer(e, full, w) {
        d.push(("mixer".into(), j));
    }
    for sec in &SECS[4..] {
        let params: &[u8] = match sec.name {
            "delay" => &e.delay.params,
            "dist" => &e.dist.params,
            "pcf" => &e.pcf.params,
            _ => &e.comp.params,
        };
        if let Some(j) = section(sec, params, None, full, w) {
            d.push((sec.name.into(), j));
        }
    }
    if let Some(j) = arrangement(e, w) {
        d.push(("arrangement".into(), j));
    }
    if let Some(j) = automation(e, w) {
        d.push(("automation".into(), j));
    }
    J::Obj(d)
}

// ---------------------------------------------------------------------------- preserve

/// The `preserve` object: every chunk of the file that the import of `doc` (without preserve)
/// would not write byte for byte, and the unknown chunks.
fn preserve(song: &rbs::Song, doc: &J) -> Result<J, String> {
    let rebuilt = import_text(&doc.to_text())
        .song
        .ok_or("the exported document does not import")?;
    let have = iff::split(&song.write().map_err(|e| e.to_string())?)?;
    let want = iff::split(&rebuilt.write().map_err(|e| e.to_string())?)?;
    // The chunks whose meaning depends on the file's version (GLOB, MIXR, the 808 chunk, the
    // mixer and 808 tracks) are kept whole in a file older than 4.2: a value of the document
    // is only known to be unchanged by comparing it with what these bytes decode to.
    let old = (song.head.major, song.head.minor) < (4, 2);
    let mut m = Vec::new();
    let mut add = |key: &str, a: &[u8], b: &[u8], always: bool| {
        if a != b || always {
            m.push((key.to_string(), J::str(base64_encode(a))));
        }
    };
    add("head", &have.head, &want.head, false);
    add("glob", &have.glob, &want.glob, old);
    add("usri", &have.usri, &want.usri, false);
    for (i, key) in DEVICE_KEYS.iter().enumerate() {
        add(
            key,
            &have.devices[i],
            &want.devices[i],
            old && matches!(i, 0 | 7),
        );
    }
    let tracks: Vec<(String, J)> = (0..9)
        .filter(|&i| have.tracks[i] != want.tracks[i] || (old && matches!(i, 0 | 3)))
        .map(|i| {
            (
                iff::track_key(i).to_string(),
                J::str(base64_encode(&have.tracks[i])),
            )
        })
        .collect();
    if !tracks.is_empty() {
        m.push(("tracks".to_string(), J::Obj(tracks)));
    }
    if !have.unknown.is_empty() {
        let list = have
            .unknown
            .iter()
            .map(|(index, tag, body)| {
                J::obj([
                    ("index", J::int(*index as i64)),
                    ("tag", J::Str(tag.iter().map(|&c| c as char).collect())),
                    ("body", J::str(base64_encode(body))),
                ])
            })
            .collect();
        m.push(("unknown".to_string(), J::Arr(list)));
    }
    Ok(J::Obj(m))
}

#[cfg(test)]
mod tests {
    use super::super::import::expand_points;
    use super::*;

    const NUM: Kind = Kind::Int(0, 127);

    fn events(pts: &[(u32, u8, bool)]) -> Vec<(u32, u8)> {
        expand_points(pts)
    }

    /// Folding gives `want`, and `want` expands back to the events.
    #[track_caller]
    fn folds(ev: &[(u32, u8)], kind: Kind, want: &[(u32, u8, bool)]) {
        let got = fold_ramps(ev.to_vec(), kind);
        assert_eq!(got, want);
        assert_eq!(events(&got), ev);
    }

    #[test]
    fn the_ramp_of_the_specification_folds_back() {
        let ev = events(&[(0, 40, true), (256, 120, false)]);
        assert_eq!(ev.len(), 82);
        folds(&ev, NUM, &[(0, 40, true), (256, 120, false)]);
    }

    #[test]
    fn a_falling_ramp_whose_end_repeats_the_value_folds_back() {
        let ev = [(0, 10), (2, 9), (4, 8), (7, 7), (8, 7)];
        folds(&ev, NUM, &[(0, 10, true), (8, 7, false)]);
    }

    #[test]
    fn chained_ramps_and_jumps_fold_back_as_written() {
        let pts = [
            (128, 30, true),
            (384, 110, false),
            (512, 60, true),
            (768, 95, false),
            (900, 95, false),
        ];
        folds(&events(&pts), NUM, &pts);
        // two ramps meeting at a point, the second one steeper
        let pts = [(0, 0, true), (64, 16, true), (96, 48, false)];
        folds(&events(&pts), NUM, &pts);
        // a ramp steeper than one step per 32nd note
        let pts = [(10, 0, true), (14, 127, false)];
        folds(&events(&pts), NUM, &pts);
    }

    #[test]
    fn a_run_that_is_not_exactly_a_ramp_stays_points() {
        // 10 -> 13 over 5 32nd notes gives 11 at 1, not 12
        let ev = [(0, 10), (1, 12), (5, 13)];
        folds(&ev, NUM, &[(0, 10, false), (1, 12, false), (5, 13, false)]);
        // one event too many: the ramp writes no 41 at 3 after the 41 at 2 (only the short ramp
        // 40 to 41 at 3, whose end point repeats the value, is exact)
        let mut ev = events(&[(0, 40, true), (256, 120, false)]);
        ev.insert(2, (3, 41));
        let got = fold_ramps(ev.clone(), NUM);
        assert_eq!(events(&got), ev);
        assert_eq!(got[0], (0, 40, true), "{got:?}");
        assert_eq!(got[1].0, 3, "{got:?}");
        // a missing step
        let mut ev = events(&[(0, 40, true), (256, 120, false)]);
        ev.remove(40);
        let got = fold_ramps(ev.clone(), NUM);
        assert_eq!(events(&got), ev);
        assert!(got.len() > 2);
    }

    #[test]
    fn switches_choices_and_values_out_of_range_do_not_fold() {
        let ev = [(0, 0), (1, 1), (2, 2)];
        let flat = [(0, 0, false), (1, 1, false), (2, 2, false)];
        folds(&ev, Kind::Enum(&COMP_ROUTES), &flat);
        folds(
            &[(0, 0), (1, 1)],
            Kind::Bool,
            &[(0, 0, false), (1, 1, false)],
        );
        // delay.steps is 1..32: a run through 0 is written clamped, so it stays points
        folds(&ev, Kind::Int(1, 32), &flat);
        folds(&ev, NUM, &[(0, 0, true), (2, 2, false)]);
    }
}
