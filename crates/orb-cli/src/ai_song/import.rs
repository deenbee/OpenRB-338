//! Reads a parsed document of the AI song format into an `rbs::Song`, collecting every problem
//! (docs/ai_song_format.md sections 5 to 17). One pass both validates and builds; the song is
//! given back only when no problem is an error.

use std::collections::{BTreeMap, BTreeSet};

use rbs::{Event, Pattern303, PatternDrum, Song, Step303};
use serde_json::{Map, Value};

use super::iff::DEVICE_KEYS;
use super::preserve::{self, Parts};
use super::tables::*;
use super::{Problem, Report, Severity, base64_decode, base64_len};

type Obj = Map<String, Value>;

const MACHINES: [&str; 4] = ["tb303_1", "tb303_2", "tr808", "tr909"];
const ROOT_KEYS: [&str; 22] = [
    "$schema",
    "format",
    "version",
    "info",
    "mod",
    "mode",
    "tempo",
    "shuffle",
    "vintage",
    "loop",
    "tb303_1",
    "tb303_2",
    "tr808",
    "tr909",
    "mixer",
    "delay",
    "dist",
    "pcf",
    "comp",
    "arrangement",
    "automation",
    "preserve",
];
const STEP_EXPECTED: &str = concat!(
    "a note C2 to C3 with the words acc, slide, up, down (each at most once), ",
    "or \"-\" for a rest, ",
    "or \"tie\" or \"tie slide\""
);

pub(super) fn import(doc: &Value) -> Report {
    let mut im = Imp {
        p: Vec::new(),
        song: Song::empty(),
        ev: Default::default(),
        auto: BTreeSet::new(),
        parts: Parts::default(),
    };
    im.run(doc);
    let failed = im.p.iter().any(|p| p.severity == Severity::Error);
    let song = if failed { None } else { Some(im.finish()) };
    let song = match song {
        Some(s) if !im.parts.is_empty() => Some(im.with_preserve(s)),
        s => s,
    };
    Report {
        problems: im.p,
        song,
    }
}

struct Imp {
    p: Vec<Problem>,
    song: Song,
    /// The arrangement's and the automation's events, per track.
    ev: [Vec<Event>; 9],
    /// The automation targets of the document.
    auto: BTreeSet<String>,
    /// The decoded members of `preserve`.
    parts: Parts,
}

fn child(path: &str, key: &str) -> String {
    if path.is_empty() {
        key.to_string()
    } else {
        format!("{path}.{key}")
    }
}

fn show(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(b) => format!("{b} (boolean)"),
        Value::Number(n) => format!("{n} (number)"),
        Value::String(s) => format!("{} (string)", quote(s)),
        Value::Array(a) => format!("an array of {}", a.len()),
        Value::Object(_) => "an object".into(),
    }
}

fn quote(s: &str) -> String {
    let t: String = s.chars().take(60).collect();
    if t.len() < s.len() {
        format!("{t:?}...")
    } else {
        format!("{t:?}")
    }
}

fn list(names: &[&str]) -> String {
    names
        .iter()
        .map(|n| format!("{n:?}"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn pat_index(name: &str) -> Option<u8> {
    let b = name.as_bytes();
    if b.len() == 2 && (b'A'..=b'D').contains(&b[0]) && (b'1'..=b'8').contains(&b[1]) {
        Some((b[0] - b'A') * 8 + b[1] - b'1')
    } else {
        None
    }
}

/// A position `bar.beat.16th.32nd` (trailing fields optional): the 32nd notes from the start
/// and whether it is the start of a bar.
fn parse_pos(s: &str) -> Option<(u32, bool)> {
    let parts: Vec<&str> = s.split('.').collect();
    if parts.len() > 4 {
        return None;
    }
    let mut f = [1u32; 4];
    for (i, p) in parts.iter().enumerate() {
        if p.is_empty() || p.len() > 3 || p.starts_with('0') {
            return None;
        }
        if !p.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        f[i] = p.parse().ok()?;
    }
    let max = [999, 4, 4, 2];
    if f.iter().zip(max).any(|(&v, m)| v < 1 || v > m) {
        return None;
    }
    let pos = (f[0] - 1) * 32 + (f[1] - 1) * 8 + (f[2] - 1) * 2 + (f[3] - 1);
    Some((pos, f[1] == 1 && f[2] == 1 && f[3] == 1))
}

/// A note name `C2`, `F#2`, `Db3`...: the semitones above C2 and whether it is written flat.
fn parse_note(w: &str) -> Option<(i32, bool)> {
    let b = w.as_bytes();
    if b.len() < 2 || b.len() > 3 {
        return None;
    }
    let semi = match b[0] {
        b'C' => 0,
        b'D' => 2,
        b'E' => 4,
        b'F' => 5,
        b'G' => 7,
        b'A' => 9,
        b'B' => 11,
        _ => return None,
    };
    let (acc, oct) = match b[1] {
        b'#' => (1, &b[2..]),
        b'b' => (-1, &b[2..]),
        _ => (0, &b[1..]),
    };
    if oct.len() != 1 || !oct[0].is_ascii_digit() {
        return None;
    }
    if (acc == 1 && matches!(b[0], b'E' | b'B')) || (acc == -1 && matches!(b[0], b'C' | b'F')) {
        return None;
    }
    Some((((oct[0] - b'0') as i32 - 2) * 12 + semi + acc, acc == -1))
}

const KEYS: [&str; 13] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B", "C",
];

enum Parsed {
    Tie {
        slide: bool,
    },
    Step {
        note: u8,
        slide: bool,
        acc: bool,
        up: bool,
        down: bool,
        rest: bool,
        /// The form the step was normalized to, when it was written in another.
        norm: Option<String>,
    },
}

fn err2(found: String, expected: &str) -> (String, String) {
    (found, expected.to_string())
}

fn parse_step(s: &str) -> Result<Parsed, (String, String)> {
    let words: Vec<&str> = s.split_whitespace().collect();
    if words.is_empty() {
        return Err(err2(format!("{s:?} (no word)"), STEP_EXPECTED));
    }
    if words[0] == "tie" {
        return match &words[1..] {
            [] => Ok(Parsed::Tie { slide: false }),
            ["slide"] => Ok(Parsed::Tie { slide: true }),
            rest => Err(err2(
                format!("{s:?}: tie followed by {}", rest.join(" ")),
                "\"tie\" or \"tie slide\"",
            )),
        };
    }
    let rest = words[0] == "-";
    let mut i = usize::from(rest);
    let (mut note, mut su, mut sd, mut norm) = (0u8, false, false, false);
    if let Some(n) = words.get(i).and_then(|w| parse_note(w)) {
        let (n, flat) = n;
        match n {
            0..=12 => {
                note = n as u8;
                norm = flat;
            }
            -12..=-1 => {
                note = (n + 12) as u8;
                (sd, norm) = (true, true);
            }
            13..=24 => {
                note = (n - 12) as u8;
                (su, norm) = (true, true);
            }
            _ => {
                return Err(err2(
                    format!("the pitch {:?} in {s:?}", words[i]),
                    "a note from C1 to C4 (the keys C2 to C3 with up or down)",
                ));
            }
        }
        i += 1;
    } else if !rest {
        return Err(err2(
            format!("the word {:?} in {s:?}", words[0]),
            "a note first (C2 to C3), \"-\" or \"tie\"",
        ));
    }
    let (mut acc, mut slide, mut up, mut down) = (false, false, false, false);
    for w in &words[i..] {
        let flag = match *w {
            "acc" => &mut acc,
            "slide" => &mut slide,
            "up" => &mut up,
            "down" => &mut down,
            _ => {
                let what = if parse_note(w).is_some() {
                    "a note after the first word"
                } else {
                    "an unknown word"
                };
                return Err(err2(
                    format!("{what} {w:?} in {s:?}"),
                    "the words acc, slide, up, down after the note",
                ));
            }
        };
        if *flag {
            return Err(err2(
                format!("the word {w:?} twice in {s:?}"),
                "each word at most once",
            ));
        }
        *flag = true;
    }
    if (su || sd) && (up || down) {
        return Err(err2(
            format!("{s:?}: a pitch outside C2..C3 with up or down"),
            "a pitch shortcut (C1..B1, C#3..B3, C4) alone, or a key C2..C3 with up or down",
        ));
    }
    let (up, down) = (up || su, down || sd);
    let norm = norm.then(|| {
        let mut t = String::new();
        if rest {
            t.push_str("- ");
        }
        t.push_str(KEYS[note as usize]);
        t.push('2');
        if note == 12 {
            t.pop();
            t.push('3');
        }
        for (on, w) in [(acc, "acc"), (slide, "slide"), (up, "up"), (down, "down")] {
            if on {
                t.push(' ');
                t.push_str(w);
            }
        }
        t
    });
    Ok(Parsed::Step {
        note,
        slide,
        acc,
        up,
        down,
        rest,
        norm,
    })
}

/// The target of an automation key: its track, controller and kind.
struct Target {
    track: usize,
    ctrl: u8,
    kind: Kind,
}

fn target(name: &str) -> Option<Target> {
    let parts: Vec<&str> = name.split('.').collect();
    match parts[..] {
        ["mixer", "comp"] => Some(Target {
            track: 0,
            ctrl: 1,
            kind: Kind::Enum(&COMP_ROUTES),
        }),
        ["mixer", "pcf"] => Some(Target {
            track: 0,
            ctrl: 2,
            kind: Kind::Enum(&PCF_ROUTES),
        }),
        ["mixer", ch, key] => {
            let c = MACHINES.iter().position(|m| *m == ch)? as u8;
            let k = ["level", "pan", "delay_send", "dist"]
                .iter()
                .position(|n| *n == key)? as u8;
            Some(Target {
                track: 0,
                ctrl: 6 + 6 * c + k,
                kind: if k == 3 {
                    Kind::Bool
                } else {
                    Kind::Int(0, 127)
                },
            })
        }
        [sec, key] => {
            let s = SECS.iter().find(|s| s.name == sec)?;
            let f = s.fields.iter().skip(s.auto_from).find(|f| f.key == key)?;
            Some(Target {
                track: s.track,
                ctrl: f.ctrl,
                kind: f.kind,
            })
        }
        _ => None,
    }
}

impl Imp {
    fn push(&mut self, severity: Severity, path: &str, found: String, expected: String) {
        let path = if path.is_empty() { "$" } else { path };
        self.p.push(Problem {
            severity,
            path: path.to_string(),
            found,
            expected,
        });
    }

    fn err(&mut self, path: &str, found: impl Into<String>, expected: impl Into<String>) {
        self.push(Severity::Error, path, found.into(), expected.into());
    }

    fn warn(&mut self, path: &str, found: impl Into<String>, expected: impl Into<String>) {
        self.push(Severity::Warning, path, found.into(), expected.into());
    }

    fn object<'a>(&mut self, v: &'a Value, path: &str) -> Option<&'a Obj> {
        match v {
            Value::Object(m) => Some(m),
            _ => {
                self.err(path, show(v), "an object");
                None
            }
        }
    }

    fn check_keys(&mut self, m: &Obj, allowed: &[&str], path: &str) {
        for k in m.keys() {
            if !allowed.contains(&k.as_str()) {
                let allowed: Vec<&str> = allowed
                    .iter()
                    .copied()
                    .filter(|k| *k != "$schema")
                    .collect();
                self.warn(
                    &child(path, k),
                    format!("the unknown key {k:?} (ignored)"),
                    format!("one of {}", list(&allowed)),
                );
            }
        }
    }

    fn int(&mut self, v: &Value, path: &str, lo: i64, hi: i64) -> Option<i64> {
        let n = match v {
            Value::Number(n) => match n.as_i64() {
                Some(i) => i,
                None => match n.as_f64() {
                    Some(f) if f.fract() == 0.0 && f.abs() < 1e15 => f as i64,
                    _ => {
                        self.err(path, show(v), format!("an integer {lo} to {hi}"));
                        return None;
                    }
                },
            },
            _ => {
                self.err(path, show(v), format!("an integer {lo} to {hi}"));
                return None;
            }
        };
        if n < lo || n > hi {
            self.err(path, show(v), format!("an integer {lo} to {hi}"));
            return None;
        }
        Some(n)
    }

    fn boolean(&mut self, v: &Value, path: &str) -> Option<bool> {
        match v {
            Value::Bool(b) => Some(*b),
            _ => {
                self.err(path, show(v), "true or false");
                None
            }
        }
    }

    fn read_kind(&mut self, kind: Kind, v: &Value, path: &str) -> Option<u8> {
        match kind {
            Kind::Int(lo, hi) => self.int(v, path, lo.into(), hi.into()).map(|n| n as u8),
            Kind::Bool => self.boolean(v, path).map(u8::from),
            Kind::Enum(names) => {
                let found = v.as_str().and_then(|s| names.iter().position(|n| *n == s));
                if found.is_none() {
                    self.err(path, show(v), format!("one of {}", list(names)));
                }
                found.map(|i| i as u8)
            }
            Kind::Pattern => {
                let found = v.as_str().and_then(pat_index);
                if found.is_none() {
                    self.err(path, show(v), "a pattern name \"A1\" to \"D8\"");
                }
                found
            }
        }
    }

    /// A text field: a string of Latin-1 characters; with `breaks` a line break counts 2 bytes
    /// and is stored as 0x0D.
    fn text(&mut self, v: &Value, path: &str, max: usize, breaks: bool) -> Option<String> {
        let Value::String(s) = v else {
            self.err(path, show(v), format!("a text of up to {max} characters"));
            return None;
        };
        let norm;
        let s = if breaks {
            norm = s.replace("\r\n", "\n").replace('\r', "\n");
            &norm
        } else {
            s
        };
        let bad: Vec<(usize, char)> = s
            .chars()
            .enumerate()
            .filter(|(_, c)| *c as u32 > 0xFF)
            .collect();
        if let Some((i, c)) = bad.first() {
            self.err(
                path,
                format!(
                    "the character {c:?} (U+{:04X}) at position {}{}",
                    *c as u32,
                    i + 1,
                    if bad.len() > 1 {
                        format!(" and {} more", bad.len() - 1)
                    } else {
                        String::new()
                    }
                ),
                "characters up to U+00FF only (Latin-1)",
            );
            return None;
        }
        let size = if breaks {
            s.chars().map(|c| if c == '\n' { 2 } else { 1 }).sum()
        } else {
            s.chars().count()
        };
        if size > max {
            let unit = if breaks {
                "bytes, a line break counting 2"
            } else {
                "characters"
            };
            self.err(path, format!("{size} {unit}"), format!("at most {max}"));
            return None;
        }
        Some(if breaks {
            s.replace('\n', "\r")
        } else {
            s.clone()
        })
    }

    fn run(&mut self, doc: &Value) {
        let Some(root) = self.object(doc, "") else {
            return;
        };
        self.check_keys(root, &ROOT_KEYS, "");
        match root.get("format") {
            Some(Value::String(s)) if s == "orb-song" => {}
            Some(v) => self.err("format", show(v), "\"orb-song\""),
            None => self.err("format", "missing", "\"orb-song\""),
        }
        match root.get("version") {
            Some(v) if v.as_i64() == Some(1) || v.as_f64() == Some(1.0) => {}
            Some(v) => self.err("version", show(v), "1"),
            None => self.err("version", "missing", "1"),
        }
        if let Some(v) = root.get("info") {
            self.info(v);
        }
        if let Some(v) = root.get("mod") {
            if let Value::String(s) = v
                && s.is_empty()
            {
                self.err("mod", "an empty text", "1 to 64 characters");
            }
            if let Some(s) = self.text(v, "mod", 64, false) {
                self.song.glob.mod_name = s;
            }
        }
        if let Some(v) = root.get("mode")
            && let Some(b) = self.read_kind(Kind::Enum(&["pattern", "song"]), v, "mode")
        {
            self.song.glob.song_mode = b;
        }
        if let Some(v) = root.get("tempo") {
            self.tempo(v);
        }
        if let Some(v) = root.get("shuffle") {
            if let Some(n) = self.int(v, "shuffle", 0, 127) {
                self.song.glob.shuffle = n as u8;
            }
        } else {
            self.song.glob.shuffle = 64;
        }
        if let Some(v) = root.get("vintage")
            && let Some(b) = self.boolean(v, "vintage")
        {
            self.song.glob.vintage = u8::from(b);
        }
        self.song.glob.loop_end = 768;
        if let Some(v) = root.get("loop") {
            self.loop_(v);
        }
        if let Some(v) = root.get("mixer") {
            self.mixer(v);
        } else {
            self.defaults_mixer();
        }
        for sec in &SECS {
            self.section(root, sec);
        }
        let song_mode = self.song.glob.song_mode == 1;
        if let Some(v) = root.get("arrangement") {
            self.arrangement(v, song_mode);
        }
        if let Some(v) = root.get("automation") {
            self.automation(v, song_mode);
        }
        self.warn_static_patterns(root);
        self.warn_effects(root);
        if let Some(v) = root.get("preserve") {
            self.preserve(v);
        }
    }

    fn tempo(&mut self, v: &Value) {
        let Some(x) = v.as_f64().filter(|_| v.is_number()) else {
            self.err("tempo", show(v), "a number 20 to 500");
            return;
        };
        if !(20.0..=500.0).contains(&x) {
            self.err("tempo", show(v), "a number 20 to 500");
            return;
        }
        let milli = (x * 1000.0).round();
        if (x * 1000.0 - milli).abs() > 1e-6 {
            self.err("tempo", show(v), "a multiple of 0.001 between 20 and 500");
            return;
        }
        self.song.glob.tempo = milli as u32;
    }

    fn info(&mut self, v: &Value) {
        let Some(m) = self.object(v, "info") else {
            return;
        };
        let keys = ["title", "text", "web_page", "show_on_open", "copyright"];
        self.check_keys(m, &keys, "info");
        if let Some(v) = m.get("title")
            && let Some(s) = self.text(v, "info.title", 40, false)
        {
            self.song.usri.window_title = s;
        }
        if let Some(v) = m.get("text")
            && let Some(s) = self.text(v, "info.text", 400, true)
        {
            self.song.usri.text = s;
        }
        if let Some(v) = m.get("web_page")
            && let Some(s) = self.text(v, "info.web_page", 100, false)
        {
            self.song.usri.web_page = s;
        }
        if let Some(v) = m.get("show_on_open")
            && let Some(b) = self.boolean(v, "info.show_on_open")
        {
            self.song.usri.show_on_open = u8::from(b);
        }
        if let Some(v) = m.get("copyright")
            && let Some(s) = self.text(v, "info.copyright", 128, false)
        {
            self.song.head.copyright = s;
        }
    }

    fn loop_(&mut self, v: &Value) {
        let Some(m) = self.object(v, "loop") else {
            return;
        };
        self.check_keys(m, &["on", "start", "length"], "loop");
        if let Some(v) = m.get("on")
            && let Some(b) = self.boolean(v, "loop.on")
        {
            self.song.glob.loop_on = u8::from(b);
        }
        let start = m
            .get("start")
            .map_or(Some(1), |v| self.int(v, "loop.start", 1, 999));
        let length = m
            .get("length")
            .map_or(Some(1), |v| self.int(v, "loop.length", 1, 999));
        if let (Some(s), Some(l)) = (start, length) {
            if s + l - 1 > 999 {
                self.err(
                    "loop",
                    format!("start {s} and length {l} end at bar {}", s + l - 1),
                    "start + length - 1 at most 999",
                );
            } else {
                self.song.glob.loop_start = ((s - 1) * 768) as u32;
                self.song.glob.loop_end = ((s - 1 + l) * 768) as u32;
            }
        }
    }

    fn defaults_mixer(&mut self) {
        let mx = &mut self.song.mixer;
        mx.master = 100;
        for c in &mut mx.channels {
            c.enabled = 1;
            c.level = 100;
            c.pan = 64;
        }
    }

    fn mixer(&mut self, v: &Value) {
        self.defaults_mixer();
        let Some(m) = self.object(v, "mixer") else {
            return;
        };
        let mut allowed = vec!["master", "comp", "pcf"];
        allowed.extend(MACHINES);
        self.check_keys(m, &allowed, "mixer");
        if let Some(v) = m.get("master")
            && let Some(n) = self.int(v, "mixer.master", 0, 127)
        {
            self.song.mixer.master = n as u8;
        }
        if let Some(v) = m.get("comp")
            && let Some(b) = self.read_kind(Kind::Enum(&COMP_ROUTES), v, "mixer.comp")
        {
            self.song.mixer.comp_id = b;
        }
        if let Some(v) = m.get("pcf")
            && let Some(b) = self.read_kind(Kind::Enum(&PCF_ROUTES), v, "mixer.pcf")
        {
            self.song.mixer.pcf_id = b;
        }
        for (c, name) in MACHINES.iter().enumerate() {
            let Some(v) = m.get(*name) else {
                continue;
            };
            let path = child("mixer", name);
            let Some(ch) = self.object(v, &path) else {
                continue;
            };
            self.check_keys(ch, &CHANNEL_KEYS, &path);
            for key in CHANNEL_KEYS {
                let Some(v) = ch.get(key) else {
                    continue;
                };
                let p = child(&path, key);
                let kind = if matches!(key, "on" | "dist") {
                    Kind::Bool
                } else {
                    Kind::Int(0, 127)
                };
                let Some(b) = self.read_kind(kind, v, &p) else {
                    continue;
                };
                let slot = &mut self.song.mixer.channels[c];
                match key {
                    "on" => slot.enabled = b,
                    "level" => slot.level = b,
                    "pan" => slot.pan = b,
                    "delay_send" => slot.delay_send = b,
                    _ => slot.dist = b,
                }
            }
        }
    }

    fn section(&mut self, root: &Obj, sec: &Sec) {
        let mut vals: Vec<u8> = sec.fields.iter().map(|f| f.def).collect();
        if let Some(v) = root.get(sec.name)
            && let Some(m) = self.object(v, sec.name)
        {
            let mut allowed: Vec<&str> = sec.fields.iter().map(|f| f.key).collect();
            if sec.patterns {
                allowed.push("patterns");
            }
            self.check_keys(m, &allowed, sec.name);
            for f in sec.fields {
                let Some(x) = m.get(f.key) else {
                    continue;
                };
                let path = child(sec.name, f.key);
                if let Some(b) = self.read_kind(f.kind, x, &path) {
                    vals[f.ctrl as usize] = b;
                    if sec.name == "pcf" && f.key == "wave" && b > 54 {
                        self.warn_wave(&path, b);
                    }
                }
            }
            if let Some(pats) = m.get("patterns").filter(|_| sec.patterns) {
                self.patterns(pats, sec);
            }
        }
        match sec.track {
            1 | 2 => self.song.tb303[sec.track - 1].params = vals.try_into().unwrap(),
            3 => self.song.tr808.params = vals,
            4 => self.song.tr909.params = vals,
            5 => self.song.delay.values = vals,
            6 => self.song.dist.values = vals,
            7 => self.song.pcf.values = vals,
            _ => self.song.comp.values = vals,
        }
    }

    fn warn_wave(&mut self, path: &str, wave: u8) {
        self.warn(
            path,
            format!("{wave}"),
            "0 to 54: the PCF has 55 trigger patterns, a higher wave reads past them",
        );
    }

    fn patterns(&mut self, v: &Value, sec: &Sec) {
        let path = child(sec.name, "patterns");
        let Some(m) = self.object(v, &path) else {
            return;
        };
        for (name, pv) in m {
            let p = child(&path, name);
            let Some(idx) = pat_index(name) else {
                self.err(
                    &p,
                    format!("the pattern name {}", quote(name)),
                    "a pattern name A1 to D8",
                );
                continue;
            };
            let idx = idx as usize;
            match sec.track {
                1 | 2 => {
                    if let Some(pat) = self.pattern303(pv, &p) {
                        self.song.tb303[sec.track - 1].patterns[idx] = pat;
                    }
                }
                _ => {
                    let is909 = sec.track == 4;
                    if let Some(pat) = self.pattern_drum(pv, &p, is909) {
                        let d = if is909 {
                            &mut self.song.tr909
                        } else {
                            &mut self.song.tr808
                        };
                        d.patterns[idx] = pat;
                    }
                }
            }
        }
    }

    /// The pattern's `length` and `shuffle`; the length range is checked here.
    fn pattern_head(&mut self, m: &Obj, path: &str) -> (Option<u8>, u8) {
        let length = m
            .get("length")
            .and_then(|v| self.int(v, &child(path, "length"), 1, 16))
            .map(|n| n as u8);
        let shuffle = m
            .get("shuffle")
            .and_then(|v| self.boolean(v, &child(path, "shuffle")))
            .map_or(0, u8::from);
        (length, shuffle)
    }

    fn pattern303(&mut self, v: &Value, path: &str) -> Option<Pattern303> {
        let m = self.object(v, path)?;
        self.check_keys(m, &["length", "shuffle", "steps"], path);
        let (length, shuffle) = self.pattern_head(m, path);
        let rest = Step303 {
            note: 0,
            slide: 0,
            accent: 0,
            up: 0,
            down: 0,
            rest: 1,
            flags_hi: 0,
        };
        let mut steps = [rest; 16];
        let mut count = None;
        if let Some(sv) = m.get("steps") {
            let sp = child(path, "steps");
            match sv {
                Value::Array(a) if (1..=16).contains(&a.len()) => {
                    count = Some(a.len());
                    self.steps303(a, &sp, &mut steps);
                }
                Value::Array(a) => {
                    self.err(&sp, format!("{} steps", a.len()), "1 to 16 steps");
                }
                _ => self.err(&sp, show(sv), "an array of 1 to 16 step texts"),
            }
        }
        let n = self.counted(count, length, path, "steps");
        Some(Pattern303 {
            shuffle,
            length: n,
            steps,
        })
    }

    /// The pattern's length from its `length` and the number of its steps or row characters,
    /// with the error when the count is neither the length nor 16.
    fn counted(&mut self, count: Option<usize>, length: Option<u8>, path: &str, what: &str) -> u8 {
        match (count, length) {
            (Some(n), Some(l)) => {
                if n != l as usize && n != 16 {
                    self.err(
                        path,
                        format!("{n} {what} with length {l}"),
                        format!("{l} or 16 {what}"),
                    );
                }
                l
            }
            (Some(n), None) => n as u8,
            (None, l) => l.unwrap_or(16),
        }
    }

    fn steps303(&mut self, a: &[Value], sp: &str, out: &mut [Step303; 16]) {
        for (i, sv) in a.iter().enumerate() {
            let p = format!("{sp}[{i}]");
            let Value::String(s) = sv else {
                self.err(&p, show(sv), format!("a step text ({})", STEP_EXPECTED));
                continue;
            };
            let parsed = match parse_step(s) {
                Ok(x) => x,
                Err((found, expected)) => {
                    self.err(&p, format!("{found} (step {})", i + 1), expected);
                    continue;
                }
            };
            match parsed {
                Parsed::Tie { slide } => {
                    if i == 0 {
                        self.err(
                            &p,
                            "\"tie\" on step 1",
                            "a note first: a tie holds the step before",
                        );
                        continue;
                    }
                    let prev = out[i - 1];
                    if prev.rest == 1 {
                        self.err(
                            &p,
                            format!("\"tie\" on step {} after a rest", i + 1),
                            "a tie after a note, not after a rest or an unreadable step",
                        );
                        continue;
                    }
                    out[i - 1].slide = 1;
                    out[i] = Step303 {
                        slide: u8::from(slide),
                        ..prev
                    };
                }
                Parsed::Step {
                    note,
                    slide,
                    acc,
                    up,
                    down,
                    rest,
                    norm,
                } => {
                    if let Some(n) = norm {
                        self.warn(
                            &p,
                            format!("{s:?}"),
                            format!("the key form {n:?} (what orb imported)"),
                        );
                    }
                    out[i] = Step303 {
                        note,
                        slide: u8::from(slide),
                        accent: u8::from(acc),
                        up: u8::from(up),
                        down: u8::from(down),
                        rest: u8::from(rest),
                        flags_hi: 0,
                    };
                }
            }
        }
    }

    fn pattern_drum(&mut self, v: &Value, path: &str, is909: bool) -> Option<PatternDrum> {
        let m = self.object(v, path)?;
        self.check_keys(m, &["length", "shuffle", "rows"], path);
        let (length, shuffle) = self.pattern_head(m, path);
        let names = if is909 { &ROWS_909 } else { &ROWS_808 };
        let mut steps = [[0u8; 12]; 16];
        let mut lens: Vec<(String, usize)> = Vec::new();
        if let Some(rv) = m.get("rows") {
            let rp = child(path, "rows");
            if let Some(rows) = self.object(rv, &rp) {
                self.check_keys(rows, names, &rp);
                for (col, name) in names.iter().enumerate() {
                    let Some(row) = rows.get(*name) else {
                        continue;
                    };
                    let p = child(&rp, name);
                    if let Some(n) = self.row(row, &p, is909, col == 0, &mut steps, col) {
                        lens.push((name.to_string(), n));
                    }
                }
            }
        }
        let rp = child(path, "rows");
        let count = match length {
            Some(l) => {
                // each row is checked against the length (or 16)
                for (name, n) in &lens {
                    if *n != l as usize && *n != 16 {
                        self.err(
                            &child(&rp, name),
                            format!("{n} characters with length {l}"),
                            format!("{l} or 16 characters"),
                        );
                    }
                }
                self.rows_differ(&lens, &rp);
                None
            }
            None => {
                self.rows_differ(&lens, &rp);
                lens.first().map(|(_, n)| *n)
            }
        };
        let n = match length {
            Some(l) => l,
            None => count.map_or(16, |n| n as u8),
        };
        Some(PatternDrum {
            shuffle,
            length: n,
            steps,
        })
    }

    /// Rows of one pattern must all have the same number of characters.
    fn rows_differ(&mut self, lens: &[(String, usize)], rp: &str) {
        let first = lens.first().map(|(_, n)| *n);
        if lens.iter().any(|(_, n)| Some(*n) != first) {
            let all: Vec<String> = lens.iter().map(|(r, n)| format!("{r}={n}")).collect();
            self.err(
                rp,
                format!("rows of different lengths ({})", all.join(", ")),
                "every row of a pattern with the same number of characters",
            );
        }
    }

    /// One row string into the columns of `steps`; the number of characters when valid.
    fn row(
        &mut self,
        v: &Value,
        path: &str,
        is909: bool,
        acc_row: bool,
        steps: &mut [[u8; 12]; 16],
        col: usize,
    ) -> Option<usize> {
        let Value::String(s) = v else {
            self.err(path, show(v), "a row text of 1 to 16 characters");
            return None;
        };
        let chars: Vec<char> = s.chars().collect();
        if chars.is_empty() || chars.len() > 16 {
            self.err(
                path,
                format!("{} characters", chars.len()),
                "1 to 16 characters",
            );
            return None;
        }
        let allowed = match (is909, acc_row) {
            (false, _) => ".x",
            (true, true) => ".xX",
            (true, false) => ".xXfF",
        };
        let bad: Vec<String> = chars
            .iter()
            .enumerate()
            .filter(|(_, c)| !allowed.contains(**c))
            .map(|(i, c)| format!("{c:?} at step {}", i + 1))
            .collect();
        if !bad.is_empty() {
            let shown: Vec<&str> = bad.iter().take(4).map(|s| s.as_str()).collect();
            self.err(
                path,
                format!(
                    "{}{}",
                    shown.join(", "),
                    if bad.len() > 4 { ", ..." } else { "" }
                ),
                format!("only the characters {allowed:?} in this row"),
            );
            return None;
        }
        for (i, c) in chars.iter().enumerate() {
            steps[i][col] = match (*c, is909, acc_row) {
                ('.', ..) => 0,
                ('x', true, true) | ('X', true, true) => 2,
                ('x', ..) => 1,
                ('X', ..) => 2,
                ('f', ..) => 3,
                _ => 4,
            };
        }
        Some(chars.len())
    }

    // ------------------------------------------------------------------ arrangement

    fn arrangement(&mut self, v: &Value, song_mode: bool) {
        let Some(m) = self.object(v, "arrangement") else {
            return;
        };
        self.check_keys(m, &MACHINES, "arrangement");
        if !song_mode {
            self.warn(
                "arrangement",
                "an arrangement in a pattern-mode song",
                "mode \"song\": the arrangement is stored but not played in pattern mode",
            );
        }
        for (mi, name) in MACHINES.iter().enumerate() {
            let Some(lv) = m.get(*name) else {
                continue;
            };
            let path = child("arrangement", name);
            let Value::Array(list) = lv else {
                self.err(
                    &path,
                    show(lv),
                    "an array of entries {at, pattern and/or on}",
                );
                continue;
            };
            if list.is_empty() {
                self.err(&path, "an empty list", "at least 1 entry");
            }
            self.entries(list, &path, mi);
        }
    }

    fn entries(&mut self, list: &[Value], path: &str, mi: usize) {
        let track = mi + 1;
        let mut last: Option<u32> = None;
        // (pos, pattern, on, path) of the valid entries
        let mut valid: Vec<(u32, Option<u8>, Option<bool>, String)> = Vec::new();
        for (i, ev) in list.iter().enumerate() {
            let p = format!("{path}[{i}]");
            let Some(e) = self.object(ev, &p) else {
                continue;
            };
            self.check_keys(e, &["at", "pattern", "on"], &p);
            let pos = match e.get("at") {
                None => {
                    self.err(
                        &child(&p, "at"),
                        "missing",
                        "a bar start such as \"5\" or \"5.1.1\"",
                    );
                    None
                }
                Some(Value::String(s)) => match parse_pos(s) {
                    None => {
                        self.err(
                            &child(&p, "at"),
                            quote(s),
                            "a position \"bar.beat.16th\" (bar 1..999, beat 1..4, 16th 1..4)",
                        );
                        None
                    }
                    Some((_, false)) => {
                        self.err(
                            &child(&p, "at"),
                            format!("{} (not the start of a bar)", quote(s)),
                            "a bar start: \"N\", \"N.1\", \"N.1.1\" or \"N.1.1.1\"",
                        );
                        None
                    }
                    Some((pos, true)) => Some(pos),
                },
                Some(other) => {
                    self.err(
                        &child(&p, "at"),
                        show(other),
                        "a position text such as \"5\"",
                    );
                    None
                }
            };
            let pattern = e
                .get("pattern")
                .and_then(|v| self.read_kind(Kind::Pattern, v, &child(&p, "pattern")));
            let on = e.get("on").and_then(|v| self.boolean(v, &child(&p, "on")));
            if !e.contains_key("pattern") && !e.contains_key("on") {
                self.err(
                    &p,
                    "an entry with neither pattern nor on",
                    "pattern, on, or both",
                );
            }
            let Some(pos) = pos else {
                continue;
            };
            if let Some(l) = last {
                if pos == l {
                    self.err(
                        &child(&p, "at"),
                        "a second entry at the same position",
                        "one entry per position (two events of one controller cannot share one)",
                    );
                    continue;
                } else if pos < l {
                    self.err(
                        &child(&p, "at"),
                        "an entry before the one above it",
                        "entries in time order",
                    );
                    continue;
                }
            }
            last = Some(pos);
            valid.push((pos, pattern, on, p));
        }
        let mut on_now = self.song.tb303.get(mi).is_none_or(|t| t.params[0] == 1);
        if mi == 2 {
            on_now = self.song.tr808.params[0] == 1;
        } else if mi == 3 {
            on_now = self.song.tr909.params[0] == 1;
        }
        for (k, (pos, pattern, on, p)) in valid.iter().enumerate() {
            if let Some(b) = on {
                on_now = *b;
                self.ev[track].push(Event {
                    pos: *pos,
                    ctrl: 0,
                    value: u8::from(*b),
                });
            }
            if let Some(pat) = pattern {
                self.ev[track].push(Event {
                    pos: *pos,
                    ctrl: 1,
                    value: *pat,
                });
                if self.pattern_empty(mi, *pat) {
                    self.warn(
                        &child(p, "pattern"),
                        format!("the pattern {} is empty", pat_name(*pat)),
                        "a pattern with notes or hits (an empty one plays silence)",
                    );
                }
                let later_on = valid[k + 1..].iter().any(|(_, _, o, _)| *o == Some(true));
                if !on_now && on.is_none() && !later_on {
                    self.warn(
                        &child(p, "pattern"),
                        "a pattern change while the machine is off, and nothing switches it on",
                        "an entry with \"on\": true at or after this one",
                    );
                }
            }
        }
    }

    fn pattern_empty(&self, mi: usize, pat: u8) -> bool {
        let i = pat as usize;
        match mi {
            0 | 1 => self.song.tb303[mi].patterns[i]
                .steps
                .iter()
                .all(|s| s.rest == 1),
            2 => self.song.tr808.patterns[i]
                .steps
                .iter()
                .all(|s| s.iter().all(|b| *b == 0)),
            _ => self.song.tr909.patterns[i]
                .steps
                .iter()
                .all(|s| s.iter().all(|b| *b == 0)),
        }
    }

    /// A machine of the document that is on and selects an empty pattern.
    fn warn_static_patterns(&mut self, root: &Obj) {
        for (mi, name) in MACHINES.iter().enumerate() {
            let params = match mi {
                0 | 1 => &self.song.tb303[mi].params[..],
                2 => &self.song.tr808.params[..],
                _ => &self.song.tr909.params[..],
            };
            let (on, pat) = (params[0] == 1, params[1]);
            if root.contains_key(*name) && on && self.pattern_empty(mi, pat) {
                self.warn(
                    &child(name, "pattern"),
                    format!("the pattern {} is empty", pat_name(pat)),
                    "a pattern with notes or hits (an empty one plays silence)",
                );
            }
        }
    }

    // ------------------------------------------------------------------ automation

    fn automation(&mut self, v: &Value, song_mode: bool) {
        let Some(m) = self.object(v, "automation") else {
            return;
        };
        if !song_mode {
            self.warn(
                "automation",
                "automation in a pattern-mode song",
                "mode \"song\": the automation is stored but not played in pattern mode",
            );
        }
        for (name, pv) in m {
            let path = format!("automation[{name:?}]");
            let Some(t) = target(name) else {
                let hint = if name.ends_with(".on") || name.ends_with(".pattern") {
                    "the machines' on and pattern belong to the arrangement"
                } else if name.contains("master") {
                    "the master level is not automatable"
                } else {
                    concat!(
                        "a target section.key such as tb303_1.cutoff, tr808.bd_level, ",
                        "mixer.tr909.level, delay.feedback or pcf.wave"
                    )
                };
                self.err(&path, format!("the unknown target {}", quote(name)), hint);
                continue;
            };
            self.auto.insert(name.clone());
            self.points(pv, &path, &t);
        }
    }

    fn points(&mut self, v: &Value, path: &str, t: &Target) {
        let Value::Array(list) = v else {
            self.err(path, show(v), "an array of points {at, value, ramp?}");
            return;
        };
        if list.is_empty() {
            self.err(path, "an empty list", "at least 1 point");
            return;
        }
        let numeric = matches!(t.kind, Kind::Int(..));
        // (pos, value, ramp) of the valid points
        let mut pts: Vec<(u32, u8, bool)> = Vec::new();
        let mut last: Option<u32> = None;
        for (i, pv) in list.iter().enumerate() {
            let p = format!("{path}[{i}]");
            let Some(o) = self.object(pv, &p) else {
                continue;
            };
            self.check_keys(o, &["at", "value", "ramp"], &p);
            let pos = match o.get("at") {
                None => {
                    self.err(&child(&p, "at"), "missing", "a position such as \"5.1.1\"");
                    None
                }
                Some(Value::String(s)) => match parse_pos(s) {
                    Some((pos, _)) => Some(pos),
                    None => {
                        self.err(
                            &child(&p, "at"),
                            quote(s),
                            concat!(
                                "a position \"bar.beat.16th\" ",
                                "(bar 1..999, beat 1..4, 16th 1..4, 32nd 1..2)"
                            ),
                        );
                        None
                    }
                },
                Some(other) => {
                    self.err(
                        &child(&p, "at"),
                        show(other),
                        "a position text such as \"5.1.1\"",
                    );
                    None
                }
            };
            let value = match o.get("value") {
                None => {
                    self.err(&child(&p, "value"), "missing", "the control's value");
                    None
                }
                Some(x) => {
                    let vp = child(&p, "value");
                    let b = self.read_kind(t.kind, x, &vp);
                    if let (Some(b), 7, 4) = (b, t.track, t.ctrl)
                        && b > 54
                    {
                        self.warn_wave(&vp, b);
                    }
                    b
                }
            };
            let ramp = match o.get("ramp") {
                None => false,
                Some(x) => match self.boolean(x, &child(&p, "ramp")) {
                    Some(true) if !numeric => {
                        self.err(
                            &child(&p, "ramp"),
                            "true on a switch or a choice",
                            "ramp only on numeric targets",
                        );
                        false
                    }
                    Some(true) if i + 1 == list.len() => {
                        self.err(
                            &child(&p, "ramp"),
                            "true on the last point",
                            "no ramp on the last point: it has no next point to reach",
                        );
                        false
                    }
                    Some(b) => b,
                    None => false,
                },
            };
            let Some(pos) = pos else {
                continue;
            };
            if let Some(l) = last {
                if pos == l {
                    self.err(
                        &child(&p, "at"),
                        "a second point at the same position",
                        "one point per position (two events of one controller cannot share one)",
                    );
                    continue;
                } else if pos < l {
                    self.err(
                        &child(&p, "at"),
                        "a point before the one above it",
                        "points in time order",
                    );
                    continue;
                }
            }
            last = Some(pos);
            if let Some(value) = value {
                pts.push((pos, value, ramp));
            }
        }
        self.expand(&pts, t);
    }

    /// The events of the points, the ramps expanded as docs/ai_song_format.md section 12 says.
    fn expand(&mut self, pts: &[(u32, u8, bool)], t: &Target) {
        for (pos, value) in expand_points(pts) {
            self.ev[t.track].push(Event {
                pos,
                ctrl: t.ctrl,
                value,
            });
        }
    }

    // ------------------------------------------------------------------ warnings, preserve

    fn warn_effects(&mut self, root: &Obj) {
        let song = &self.song;
        let any_send = song.mixer.channels.iter().any(|c| c.delay_send > 0);
        let any_dist = song.mixer.channels.iter().any(|c| c.dist > 0);
        let auto = |suffix: &str| self.auto.iter().any(|a| a.ends_with(suffix));
        let checks = [
            (
                "delay",
                any_send || auto(".delay_send"),
                "a channel's delay_send above 0",
            ),
            ("dist", any_dist || auto(".dist"), "a channel with dist on"),
            (
                "pcf",
                song.mixer.pcf_id != 0 || self.auto.contains("mixer.pcf"),
                "mixer.pcf naming a channel",
            ),
            (
                "comp",
                song.mixer.comp_id != 0 || self.auto.contains("mixer.comp"),
                "mixer.comp naming a place",
            ),
        ];
        let mut found = Vec::new();
        for (name, reached, how) in checks {
            let on = match name {
                "delay" => song.delay.values[0],
                "dist" => song.dist.values[0],
                "pcf" => song.pcf.values[0],
                _ => song.comp.values[0],
            };
            if root.contains_key(name) && on == 1 && !reached {
                found.push((name, how));
            }
        }
        for (name, how) in found {
            self.warn(
                name,
                format!("the {name} is on and set, but nothing reaches it"),
                format!("{how} (an effect is heard only through a send or the routing)"),
            );
        }
    }

    fn preserve(&mut self, v: &Value) {
        let Some(m) = self.object(v, "preserve") else {
            return;
        };
        let mut allowed: Vec<&str> = PRESERVE_SIZES.iter().map(|(k, _)| *k).collect();
        allowed.extend(["tracks", "unknown"]);
        self.check_keys(m, &allowed, "preserve");
        for (key, size) in PRESERVE_SIZES {
            if let Some(v) = m.get(key)
                && let Some(bytes) = self.b64(v, &child("preserve", key), Some(size))
            {
                match key {
                    "head" => self.parts.head = Some(bytes),
                    "glob" => self.parts.glob = Some(bytes),
                    "usri" => self.parts.usri = Some(bytes),
                    _ => {
                        if let Some(i) = DEVICE_KEYS.iter().position(|k| *k == key) {
                            self.parts.devices[i] = Some(bytes);
                        }
                    }
                }
            }
        }
        if let Some(tv) = m.get("tracks")
            && let Some(t) = self.object(tv, "preserve.tracks")
        {
            self.check_keys(t, &PRESERVE_TRACKS, "preserve.tracks");
            for (k, v) in t {
                if let Some(i) = PRESERVE_TRACKS.iter().position(|n| *n == k)
                    && let Some(bytes) = self.b64(v, &child("preserve.tracks", k), None)
                {
                    if bytes.len() < 4 {
                        self.err(
                            &child("preserve.tracks", k),
                            format!("{} bytes", bytes.len()),
                            "a track body of at least 4 bytes (the event count)",
                        );
                    } else {
                        self.parts.tracks[i] = Some(bytes);
                    }
                }
            }
        }
        if let Some(uv) = m.get("unknown") {
            match uv {
                Value::Array(a) => {
                    for (i, e) in a.iter().enumerate() {
                        let p = format!("preserve.unknown[{i}]");
                        let Some(o) = self.object(e, &p) else {
                            continue;
                        };
                        self.check_keys(o, &["index", "tag", "body"], &p);
                        let index = match o.get("index") {
                            Some(x) => self.int(x, &child(&p, "index"), 0, 1_000_000),
                            None => {
                                self.err(&child(&p, "index"), "missing", "an integer 0 or more");
                                None
                            }
                        };
                        let tag = match o.get("tag") {
                            Some(Value::String(s))
                                if s.chars().count() == 4
                                    && s.chars().all(|c| (c as u32) < 256) =>
                            {
                                let t: Vec<u8> = s.chars().map(|c| c as u8).collect();
                                t.try_into().ok()
                            }
                            Some(x) => {
                                self.err(
                                    &child(&p, "tag"),
                                    show(x),
                                    "a tag of exactly 4 Latin-1 characters",
                                );
                                None
                            }
                            None => {
                                self.err(&child(&p, "tag"), "missing", "a 4-character tag");
                                None
                            }
                        };
                        let body = match o.get("body") {
                            Some(x) => self.b64(x, &child(&p, "body"), None),
                            None => {
                                self.err(&child(&p, "body"), "missing", "base64 text");
                                None
                            }
                        };
                        if let (Some(i), Some(t), Some(b)) = (index, tag, body) {
                            self.parts.unknown.push((i as usize, t, b));
                        }
                    }
                }
                _ => self.err(
                    "preserve.unknown",
                    show(uv),
                    "an array of {index, tag, body}",
                ),
            }
        }
    }

    /// The song with the preserved bytes under it (docs/ai_song_format.md section 15). A
    /// `preserve` that cannot be applied is a warning, and the song stays what the values build.
    fn with_preserve(&mut self, song: Song) -> Song {
        match preserve::apply(song.clone(), &self.parts) {
            Ok((s, notes)) => {
                for (path, found, expected) in notes {
                    self.warn(&path, found, expected);
                }
                s
            }
            Err(why) => {
                self.warn(
                    "preserve",
                    why,
                    "the bytes an export of this song wrote (the song is built from the values)",
                );
                song
            }
        }
    }

    /// A base64 member: valid base64 and, when `size` is given, that many bytes.
    fn b64(&mut self, v: &Value, path: &str, size: Option<usize>) -> Option<Vec<u8>> {
        let Value::String(s) = v else {
            self.err(path, show(v), "base64 text");
            return None;
        };
        match base64_len(s) {
            Err(why) => {
                self.err(
                    path,
                    format!("not valid base64: {why}"),
                    "base64 (RFC 4648, with padding)",
                );
                None
            }
            Ok(n) => {
                if let Some(want) = size.filter(|w| *w != n) {
                    self.err(path, format!("{n} bytes"), format!("{want} bytes"));
                    return None;
                }
                base64_decode(s).ok()
            }
        }
    }

    // ------------------------------------------------------------------ tracks

    /// The static value of every automatable controller of a track.
    fn static_values(&self, t: usize) -> Vec<(u8, u8)> {
        let s = &self.song;
        let enumerate = |v: &[u8]| v.iter().enumerate().map(|(i, &x)| (i as u8, x)).collect();
        match t {
            0 => {
                let mut v = vec![(1, s.mixer.comp_id), (2, s.mixer.pcf_id)];
                for (c, ch) in s.mixer.channels.iter().enumerate() {
                    let b = 6 + 6 * c as u8;
                    v.extend([
                        (b, ch.level),
                        (b + 1, ch.pan),
                        (b + 2, ch.delay_send),
                        (b + 3, ch.dist),
                    ]);
                }
                v
            }
            1 | 2 => enumerate(&s.tb303[t - 1].params),
            3 => enumerate(&s.tr808.params),
            4 => enumerate(&s.tr909.params),
            5 => enumerate(&s.delay.values),
            6 => enumerate(&s.dist.values),
            7 => enumerate(&s.pcf.values),
            _ => enumerate(&s.comp.values),
        }
    }

    /// The tracks: at position 0 every automatable controller (the point or entry at 1.1.1 if
    /// there is one, else the static value) in descending controller order, the order every save
    /// of the original writes there; then the other events in position order, the controllers of
    /// one position in descending order too. The original saves either order at other positions,
    /// and the order is render-neutral (docs/ai_song_format.md section 14, docs/song_load.md
    /// section 11; the slot-8 direction and the render neutrality are [G] there, task-240).
    fn finish(&mut self) -> Song {
        for t in 0..9 {
            let mut at0: BTreeMap<u8, u8> = self.static_values(t).into_iter().collect();
            let mut rest = Vec::new();
            for e in std::mem::take(&mut self.ev[t]) {
                if e.pos == 0 {
                    at0.insert(e.ctrl, e.value);
                } else {
                    rest.push(e);
                }
            }
            rest.sort_by_key(|e| (e.pos, std::cmp::Reverse(e.ctrl)));
            let mut events: Vec<Event> = at0
                .into_iter()
                .rev()
                .map(|(ctrl, value)| Event {
                    pos: 0,
                    ctrl,
                    value,
                })
                .collect();
            events.extend(rest);
            self.song.tracks[t].events = events;
        }
        std::mem::replace(&mut self.song, Song::empty())
    }
}

/// The value of a ramp from `va` at `a` to `vb` at `b` (`a < b`) at the 32nd note `p`
/// (docs/ai_song_format.md section 12): `va + R((vb - va) * (p - a), b - a)`, where
/// `R(n, d) = sign(n) * floor((2*|n| + d) / (2*d))` rounds halves away from zero. Integer
/// arithmetic only; it is monotone in `p`.
pub(super) fn ramp_value(a: u32, va: u8, b: u32, vb: u8, p: u32) -> i64 {
    let (va, vb) = (i64::from(va), i64::from(vb));
    let n = (vb - va) * (i64::from(p) - i64::from(a));
    let d = i64::from(b - a);
    va + n.signum() * ((2 * n.abs() + d) / (2 * d))
}

/// The events (position, value) of the points of one target, each ramp expanded as
/// docs/ai_song_format.md section 12 says: the point, then each 32nd note before the next point
/// whose rounded value differs from the event before it, then the next point (always written).
/// The export's ramp folding checks its result with it (`export::fold_ramps`).
pub(super) fn expand_points(pts: &[(u32, u8, bool)]) -> Vec<(u32, u8)> {
    let mut out = Vec::with_capacity(pts.len());
    for (k, &(a, va, ramp)) in pts.iter().enumerate() {
        out.push((a, va));
        let Some(&(b, vb, _)) = pts.get(k + 1).filter(|_| ramp) else {
            continue;
        };
        let mut prev = i64::from(va);
        for p in a + 1..b {
            let v = ramp_value(a, va, b, vb, p);
            if v != prev {
                prev = v;
                out.push((p, v as u8));
            }
        }
    }
    out
}

fn pat_name(i: u8) -> String {
    format!("{}{}", (b'A' + i / 8) as char, i % 8 + 1)
}
