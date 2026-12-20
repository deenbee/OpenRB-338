//! The AI song format's prompts (task-231): the default prompt a person gives to any AI so that
//! it writes a valid, musical ReBirth song as `.orb.json` (docs/ai_song_format.md), and the
//! correction prompt that sends the import's problems back to the AI.
//!
//! The prompt is generated, never written out: the schema (`schema/ai_song.schema.json`) gives
//! every knob's range, default and enum, the spec's tables (`docs/ai_song_format.md`) give each
//! knob's one-line effect and its order, and the spec's first example is the prompt's complete
//! example, so none of it can drift from the format. Only the notation and the advice are text
//! in `ai_prompt_text/`. Both files are compiled in (`include_str!`), so the function needs no file
//! access and is shared as it is by `orb song prompt` and by the UI's AI Song window (task-232),
//! the way `info.rs` is shared.
//!
//! The functions return a `String` and never fail: the two inputs are checked by the tests.

use std::collections::{BTreeMap, HashMap};

use serde_json::{Map, Value};

/// The schema, compiled in.
pub const SCHEMA: &str = include_str!("../../../schema/ai_song.schema.json");
/// The specification, compiled in.
pub const SPEC: &str = include_str!("../../../docs/ai_song_format.md");
/// What the idea's place holds when no idea is given: a person pastes the prompt into an AI and
/// replaces it.
pub const IDEA_PLACEHOLDER: &str = "[YOUR IDEA HERE: style, mood, tempo, machines, length]";
/// The marker lines around the idea (a UI can find and replace the text between them).
pub const IDEA_BEGIN: &str = "<<<IDEA";
pub const IDEA_END: &str = "IDEA>>>";
/// The marker lines around the current song of a "vary this" prompt.
pub const SONG_BEGIN: &str = "<<<SONG";
pub const SONG_END: &str = "SONG>>>";

/// An arrangement example (the value of `arrangement`); the tests validate it.
pub const ARRANGEMENT_EXAMPLE: &str = include_str!("ai_prompt_text/arrangement.json");
/// An automation example (the value of `automation`); the tests validate it.
pub const AUTOMATION_EXAMPLE: &str = include_str!("ai_prompt_text/automation.json");

/// What goes into the default prompt besides the format.
#[derive(Default, Clone, Copy)]
pub struct PromptOptions<'a> {
    /// The user's idea; `None` leaves [`IDEA_PLACEHOLDER`] in its place.
    pub idea: Option<&'a str>,
    /// The current song as `.orb.json` text, for "vary this" (task-229's export gives it); `None`
    /// asks for a new song.
    pub current: Option<&'a str>,
}

/// How serious an import problem is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

/// One problem of an import, as the correction prompt needs it. task-228's import problems
/// convert into it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// Where, as a JSON path: `tb303_1.patterns.A1.steps[3]`.
    pub path: String,
    /// What the document holds there (as text); may be empty.
    pub found: String,
    /// What the format wants there; may be empty.
    pub expected: String,
    pub severity: Severity,
}

impl Problem {
    /// Reads a list of problems from JSON: an array of `{"path", "found", "expected",
    /// "severity"}` objects (`severity` is `"error"` or `"warning"`, `"error"` when missing;
    /// `found` and `expected` may be missing).
    pub fn list_from_json(text: &str) -> Result<Vec<Problem>, String> {
        let v: Value = serde_json::from_str(text).map_err(|e| format!("problems: {e}"))?;
        // an array, or the object `orb song check --json` prints (its "problems" array)
        let arr = v
            .as_array()
            .or_else(|| v.get("problems").and_then(Value::as_array))
            .ok_or("problems: not a JSON array or a check report")?;
        let mut out = Vec::new();
        for (i, p) in arr.iter().enumerate() {
            let s = |k: &str| match p.get(k) {
                Some(Value::String(t)) => t.clone(),
                Some(Value::Null) | None => String::new(),
                Some(o) => o.to_string(),
            };
            let path = s("path");
            if path.is_empty() {
                return Err(format!("problems[{i}]: no \"path\""));
            }
            let severity = match s("severity").as_str() {
                "" | "error" => Severity::Error,
                "warning" => Severity::Warning,
                o => {
                    return Err(format!(
                        "problems[{i}]: severity {o:?}, want error or warning"
                    ));
                }
            };
            out.push(Problem {
                path,
                found: s("found"),
                expected: s("expected"),
                severity,
            });
        }
        Ok(out)
    }
}

impl From<crate::ai_song::Severity> for Severity {
    fn from(s: crate::ai_song::Severity) -> Severity {
        match s {
            crate::ai_song::Severity::Error => Severity::Error,
            crate::ai_song::Severity::Warning => Severity::Warning,
        }
    }
}

impl From<&crate::ai_song::Problem> for Problem {
    fn from(p: &crate::ai_song::Problem) -> Problem {
        Problem {
            path: p.path.clone(),
            found: p.found.clone(),
            expected: p.expected.clone(),
            severity: p.severity.into(),
        }
    }
}

impl From<crate::ai_song::Problem> for Problem {
    fn from(p: crate::ai_song::Problem) -> Problem {
        Problem::from(&p)
    }
}

// ------------------------------------------------------------------------- the spec's tables

/// The spec's knob tables: per section, the rows in the spec's order as (key, effect).
type Effects = HashMap<String, Vec<(String, String)>>;

fn effects(spec: &str) -> Effects {
    let mut out: Effects = HashMap::new();
    let mut section = String::new();
    let mut col: Option<usize> = None;
    for line in spec.lines() {
        if let Some(h) = line.strip_prefix("## ") {
            section = match h.split('.').next().unwrap_or("") {
                "5" => "globals",
                "6" => "tb303",
                "7" => "tr808",
                "8" => "tr909",
                "9" => "mixer",
                _ => "",
            }
            .into();
            col = None;
        } else if line.starts_with("### ") {
            section.clear();
            col = None;
        } else if line.starts_with("**") {
            // section 10's tables follow a bold label: **Delay** (`delay`, ...
            if let Some((_, rest)) = line.split_once("** (`") {
                section = rest.split('`').next().unwrap_or("").into();
                col = None;
            }
        } else if line.starts_with('|') && !section.is_empty() {
            let cells: Vec<&str> = line
                .trim()
                .trim_matches('|')
                .split('|')
                .map(str::trim)
                .collect();
            if let Some(i) = cells.iter().position(|c| *c == "What it does") {
                col = Some(i);
            } else if let Some(c) = col {
                let key = cells[0].trim_matches('`');
                if cells[0].starts_with('`') && !key.contains('`') && cells.len() > c {
                    let key = key.strip_prefix("<channel>.").unwrap_or(key);
                    out.entry(section.clone())
                        .or_default()
                        .push((key.to_string(), clean(cells[c])));
                }
            }
        }
    }
    out
}

/// An effect text without its internal references: a parenthesis that mentions a section, a
/// quirk or an address is dropped.
fn clean(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(open) = rest.find('(') {
        let Some(len) = rest[open..].find(')') else {
            break;
        };
        let inner = &rest[open + 1..open + len];
        out.push_str(&rest[..open]);
        if !(inner.contains("section") || inner.contains("quirk") || inner.contains("sub_")) {
            out.push_str(&rest[open..open + len + 1]);
        }
        rest = &rest[open + len + 1..];
    }
    out.push_str(rest);
    out.replace(" .", ".")
        .replace(" ,", ",")
        .replace("  ", " ")
        .replace('\u{a0}', " ")
        .trim()
        .to_string()
}

// ------------------------------------------------------------------------- the schema

struct Schema {
    root: Value,
}

impl Schema {
    fn new() -> Schema {
        Schema {
            root: serde_json::from_str(SCHEMA).expect("schema/ai_song.schema.json is JSON"),
        }
    }

    fn def(&self, name: &str) -> &Value {
        &self.root["$defs"][name]
    }

    /// The node `n` with its `$ref` target (one level) as the second value.
    fn target<'a>(&'a self, n: &'a Value) -> (Option<&'a str>, &'a Value) {
        match n.get("$ref").and_then(Value::as_str) {
            Some(r) => {
                let name = r.rsplit('/').next().unwrap_or("");
                (Some(name), self.def(name))
            }
            None => (None, n),
        }
    }

    /// The properties of an object node (through a `$ref`).
    fn props<'a>(&'a self, n: &'a Value) -> &'a Map<String, Value> {
        static EMPTY: std::sync::OnceLock<Map<String, Value>> = std::sync::OnceLock::new();
        let (_, t) = self.target(n);
        t.get("properties")
            .and_then(Value::as_object)
            .unwrap_or_else(|| EMPTY.get_or_init(Map::new))
    }

    /// A knob's range as the prompt writes it: `0..127`, `true|false`, `"saw"|"square"`.
    fn range(&self, n: &Value) -> String {
        let (name, t) = self.target(n);
        if name == Some("patternName") {
            return "A1..D8".into();
        }
        if let Some(e) = t.get("enum").and_then(Value::as_array) {
            return e.iter().map(Value::to_string).collect::<Vec<_>>().join("|");
        }
        match t.get("type").and_then(Value::as_str) {
            Some("boolean") => "true|false".into(),
            Some("integer" | "number") => format!("{}..{}", t["minimum"], t["maximum"]),
            Some("string") => match t.get("maxLength") {
                Some(m) => format!("text up to {m} characters"),
                None => "text".into(),
            },
            _ => "any".into(),
        }
    }

    /// The knob lines of the object node `n`, the spec's rows first, in the spec's order, then
    /// any schema property the spec table does not list. `patterns` is not a knob.
    fn knobs(&self, n: &Value, rows: &[(String, String)], prefix: &str, out: &mut String) {
        let props = self.props(n);
        let mut keys: Vec<&str> = Vec::new();
        for (k, _) in rows {
            if props.contains_key(k) && !keys.contains(&k.as_str()) {
                keys.push(k);
            }
        }
        for k in props.keys() {
            if !keys.contains(&k.as_str()) {
                keys.push(k);
            }
        }
        for k in keys {
            let p = &props[k];
            // `patterns` and the mixer's channel objects are not knobs
            if k == "patterns" || self.target(p).1.get("type") == Some(&Value::from("object")) {
                continue;
            }
            let effect = rows
                .iter()
                .find(|(rk, _)| rk == k)
                .map(|(_, e)| e.clone())
                .unwrap_or_else(|| p["description"].as_str().unwrap_or("").to_string());
            let dflt = p
                .get("default")
                .map(|d| format!(", default {d}"))
                .unwrap_or_default();
            out.push_str(&format!(
                "- {prefix}{k} ({}{dflt}): {effect}\n",
                self.range(p)
            ));
        }
    }
}

fn rows<'a>(fx: &'a Effects, section: &str) -> &'a [(String, String)] {
    fx.get(section).map(Vec::as_slice).unwrap_or(&[])
}

/// The knob lines of the whole format.
fn knob_sections(schema: &Schema, fx: &Effects) -> String {
    let props = schema.props(&schema.root);
    let mut out = String::new();

    out.push_str("### Song (top level keys)\n");
    // the top level scalars, then the two small objects with dotted names in the spec
    let mut scalars = Map::new();
    for k in ["mode", "tempo", "shuffle", "vintage", "mod"] {
        scalars.insert(k.into(), props[k].clone());
    }
    let globals = rows(fx, "globals");
    schema.knobs(
        &Value::Object(
            [("properties".to_string(), Value::Object(scalars))]
                .into_iter()
                .collect(),
        ),
        globals,
        "",
        &mut out,
    );
    for obj in ["loop", "info"] {
        let sub: Vec<(String, String)> = globals
            .iter()
            .filter_map(|(k, e)| {
                k.strip_prefix(&format!("{obj}."))
                    .map(|k| (k.into(), e.clone()))
            })
            .collect();
        schema.knobs(&props[obj], &sub, &format!("{obj}."), &mut out);
    }

    let sections: [(&str, &str, &str); 3] = [
        (
            "### tb303_1 and tb303_2 (identical sections; each has its own `patterns`)",
            "tb303_1",
            "tb303",
        ),
        ("### tr808", "tr808", "tr808"),
        ("### tr909", "tr909", "tr909"),
    ];
    for (title, key, spec) in sections {
        out.push('\n');
        out.push_str(title);
        out.push('\n');
        schema.knobs(&props[key], rows(fx, spec), "", &mut out);
    }

    out.push_str("\n### mixer\n");
    schema.knobs(&props["mixer"], rows(fx, "mixer"), "", &mut out);
    out.push_str("\n### mixer.<channel> (channel is tb303_1, tb303_2, tr808 or tr909)\n");
    schema.knobs(schema.def("channel"), rows(fx, "mixer"), "", &mut out);

    for key in ["delay", "dist", "pcf", "comp"] {
        out.push_str(&format!("\n### {key}\n"));
        schema.knobs(&props[key], rows(fx, key), "", &mut out);
    }
    out
}

/// The automation targets, grouped by section: `tb303_1.{tune,cutoff,...}`.
fn automation_targets(schema: &Schema, fx: &Effects) -> String {
    let auto = schema.props(&schema.root["properties"]["automation"]);
    let mut groups: BTreeMap<(usize, String), Vec<&str>> = BTreeMap::new();
    const ORDER: [&str; 11] = [
        "tb303_1",
        "tb303_2",
        "tr808",
        "tr909",
        "mixer",
        "mixer.tb303_1",
        "mixer.tb303_2",
        "mixer.tr808",
        "mixer.tr909",
        "delay",
        "dist",
    ];
    for name in auto.keys() {
        let (prefix, key) = name.rsplit_once('.').unwrap_or(("", name));
        let rank = ORDER
            .iter()
            .position(|o| *o == prefix)
            .unwrap_or(ORDER.len());
        groups
            .entry((rank, prefix.to_string()))
            .or_default()
            .push(key);
    }
    let mut out = String::new();
    for ((_, prefix), mut keys) in groups {
        let spec = if prefix.starts_with("tb303") {
            "tb303"
        } else if prefix.starts_with("mixer") {
            "mixer"
        } else {
            prefix.as_str()
        };
        let order = |k: &&str| {
            rows(fx, spec)
                .iter()
                .position(|(rk, _)| rk == k)
                .unwrap_or(999)
        };
        keys.sort_by_key(order);
        out.push_str(&format!("- {prefix}.{{{}}}\n", keys.join(",")));
    }
    out
}

/// The spec's first complete example (section 1).
fn first_example() -> &'static str {
    let from = SPEC.find("```json\n").expect("the spec's first example") + 8;
    let len = SPEC[from..].find("\n```").expect("the example's end");
    &SPEC[from..from + len]
}

// ------------------------------------------------------------------------- the prompts

// The long texts are files, so that no Rust line passes 100 columns and the prompt reads as it is.
const INTRO: &str = include_str!("ai_prompt_text/intro.txt");
const NOTATION: &str = include_str!("ai_prompt_text/notation.txt");
const AUTOMATION: &str = include_str!("ai_prompt_text/automation.txt");
const MISTAKES: &str = include_str!("ai_prompt_text/mistakes.txt");
const VALUES: &str = concat!(
    "Values: the key's own range or names; booleans true/false; the routing `mixer.comp` and ",
    "`mixer.pcf` take their names (\"off\", \"master\" for the compressor, a channel name). ",
    "Example:\n```json\n",
);
const IDEA_HEAD: &str = concat!(
    "## The user's idea\nWrite the song for this idea. Answer with the JSON only, in one ",
    "```json block, \"version\": 1.\n",
);
const SONG_HEAD: &str = concat!(
    "\n## The current song\nVary this song as the idea says (keep what the idea does not touch) ",
    "and return the whole new song:\n",
);

/// Text of the user or of an AI put into a prompt: the marker lines and the code fences are
/// neutralized (`<<<` becomes `< < <`, `>>>` becomes `> > >`, three backticks become three
/// apostrophes), so that no text can end its own place or open a block. A song is JSON, which
/// never holds these outside a string, and a person's idea does not need them.
pub fn neutralize(text: &str) -> String {
    text.replace("<<<", "< < <")
        .replace(">>>", "> > >")
        .replace("```", "'''")
}

/// A song put into a prompt, unchanged except that a line which is exactly a marker (a valid
/// song has none: a JSON string cannot hold a raw line break) is neutralized, so the song cannot
/// end its own place. A fence or `<<<` inside a string stays as it is.
fn guard_song(song: &str) -> String {
    let markers = [IDEA_BEGIN, IDEA_END, SONG_BEGIN, SONG_END];
    song.split('\n')
        .map(|l| {
            if markers.contains(&l.trim()) {
                neutralize(l)
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The format part of every prompt: the role, the rules, every knob, the notation, the
/// arrangement, the automation, the mistakes and the complete example. It has no idea and no
/// song.
pub fn format_text() -> String {
    let schema = Schema::new();
    let fx = effects(SPEC);
    let mut out = String::with_capacity(32 * 1024);
    out.push_str(INTRO);
    out.push_str(&knob_sections(&schema, &fx));
    out.push_str(NOTATION);
    out.push_str("```json\n");
    out.push_str(&format!(
        "{{\"arrangement\": {ARRANGEMENT_EXAMPLE}}}\n```\n"
    ));
    out.push_str(AUTOMATION);
    out.push_str(&automation_targets(&schema, &fx));
    out.push_str(VALUES);
    out.push_str(&format!("{{\"automation\": {AUTOMATION_EXAMPLE}}}\n```\n"));
    out.push_str(MISTAKES);
    out.push_str(first_example());
    out.push_str("\n```\n\n");
    out
}

/// The default prompt: the format, the idea's place and optionally the current song.
pub fn default_prompt(opts: &PromptOptions) -> String {
    let mut out = format_text();
    out.push_str(IDEA_HEAD);
    let idea = opts.idea.map(str::trim).filter(|s| !s.is_empty());
    let idea = idea.map(neutralize);
    out.push_str(&format!(
        "{IDEA_BEGIN}\n{}\n{IDEA_END}\n",
        idea.as_deref().unwrap_or(IDEA_PLACEHOLDER)
    ));
    if let Some(song) = opts.current {
        out.push_str(SONG_HEAD);
        out.push_str(&format!(
            "{SONG_BEGIN}\n{}\n{SONG_END}\n",
            guard_song(song.trim())
        ));
    }
    out
}

/// The correction prompt: the AI's JSON and the problems the import found, "fix only these and
/// return the whole JSON". It assumes the AI still has the format (the same conversation); the
/// `with_format` flag puts the format part first for a fresh conversation (not the idea's
/// place: the task is the correction).
pub fn correction_prompt(song: &str, problems: &[Problem], with_format: bool) -> String {
    let mut out = String::new();
    if with_format {
        out.push_str(&format_text());
    }
    out.push_str(concat!(
        "The JSON song below was imported and the import found the problems listed. Fix only ",
        "these problems and change nothing else. Answer with ONLY the whole corrected JSON, in ",
        "exactly one ```json block, \"format\": \"orb-song\", \"version\": 1.\n\n## Problems\n",
    ));
    for p in problems {
        let sev = match p.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
        };
        out.push_str(&format!("- [{sev}] {}", neutralize(&p.path)));
        if !p.found.is_empty() {
            out.push_str(&format!(": found {}", neutralize(&p.found)));
        }
        if !p.expected.is_empty() {
            out.push_str(&format!(
                "{} expected {}",
                if p.found.is_empty() { ":" } else { ";" },
                neutralize(&p.expected)
            ));
        }
        out.push('\n');
    }
    out.push_str(&format!(
        "\n## The JSON to fix\n{SONG_BEGIN}\n{}\n{SONG_END}\n",
        guard_song(song.trim())
    ));
    out
}

/// `orb song prompt`: the arguments.
#[derive(Default)]
pub struct CliArgs {
    pub idea: Option<String>,
    /// A file with the idea's text (when `idea` is not given).
    pub idea_file: Option<std::path::PathBuf>,
    /// The current song (`.orb.json`): "vary this", or with `correction` the JSON to fix.
    pub current: Option<std::path::PathBuf>,
    /// A JSON file of problems: builds the correction prompt.
    pub correction: Option<std::path::PathBuf>,
    /// The correction prompt carries the whole format too.
    pub with_format: bool,
}

/// `orb song prompt`: the prompt text to print or write.
pub fn run(a: &CliArgs) -> Result<String, crate::Fail> {
    let read = |p: &std::path::Path| {
        std::fs::read_to_string(p).map_err(|e| crate::fail(1, format!("{}: {e}", p.display())))
    };
    // an .rbs song (RBS 4.x or ReBirth 1.x) is exported first, without `preserve`
    let current = a
        .current
        .as_deref()
        .map(crate::ai_song::export::song_text)
        .transpose()?;
    if let Some(p) = &a.correction {
        let problems = Problem::list_from_json(&read(p)?)
            .map_err(|e| crate::fail(1, format!("{}: {e}", p.display())))?;
        let song = current
            .ok_or_else(|| crate::fail(2, "--correction needs the song to fix: --current SONG"))?;
        return Ok(correction_prompt(&song, &problems, a.with_format));
    }
    let idea = match (&a.idea, &a.idea_file) {
        (Some(t), _) => Some(t.clone()),
        (None, Some(p)) => Some(read(p)?),
        _ => None,
    };
    Ok(default_prompt(&PromptOptions {
        idea: idea.as_deref(),
        current: current.as_deref(),
    }))
}
