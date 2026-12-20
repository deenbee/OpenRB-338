//! The AI song format's import (`orb song import`, `orb song check`): an AI's JSON song
//! (docs/ai_song_format.md, schema/ai_song.schema.json) becomes an `rbs::Song`, and every
//! problem of a wrong one is reported at once, each with its JSON path, what was found and what
//! was expected (docs/ai_song_format.md section 17).
//!
//! The answer of an AI is taken as it comes: the JSON inside a fenced block, or in the middle
//! of text, imports. The import has no second reader: the static parts (globals, the four
//! machines with their patterns, the mixer, the effects), the arrangement and the automation
//! with the ramp expansion are all built by `import.rs`.
//!
//! `Problem` is public and plain (strings and an enum) so that a prompt that asks an AI to
//! correct its answer can format it.

pub mod export;
mod iff;
mod import;
mod json;
mod preserve;
pub mod tables;

pub use export::{Exported, Options as ExportOptions, export_file, export_rbs, run_export};

use std::io::Read;
use std::path::Path;

use serde_json::{Value, json};

use crate::Fail;

/// How bad a problem is: an error stops the import, a warning does not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
        }
    }
}

/// One problem of a document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub severity: Severity,
    /// The JSON path, for example `tr808.patterns.A1.rows.BD` or `tb303_1.patterns.A1.steps[3]`;
    /// `$` for the document itself.
    pub path: String,
    /// What the document holds there.
    pub found: String,
    /// What the format allows there.
    pub expected: String,
}

impl Problem {
    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }

    pub fn to_json(&self) -> Value {
        json!({
            "severity": self.severity.as_str(),
            "path": self.path,
            "found": self.found,
            "expected": self.expected,
        })
    }
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}: {}: found {}; expected {}",
            self.severity.as_str(),
            self.path,
            self.found,
            self.expected
        )
    }
}

/// The result of reading a document: every problem found, and the song when there is no error.
#[derive(Debug)]
pub struct Report {
    pub problems: Vec<Problem>,
    pub song: Option<rbs::Song>,
}

impl Report {
    pub fn errors(&self) -> usize {
        self.problems.iter().filter(|p| p.is_error()).count()
    }

    pub fn warnings(&self) -> usize {
        self.problems.len() - self.errors()
    }

    pub fn has_errors(&self) -> bool {
        self.errors() > 0
    }

    /// `{"ok", "errors", "warnings", "problems": [{"severity", "path", "found", "expected"}]}`.
    pub fn to_json(&self) -> Value {
        json!({
            "ok": !self.has_errors(),
            "errors": self.errors(),
            "warnings": self.warnings(),
            "problems": self.problems.iter().map(Problem::to_json).collect::<Vec<_>>(),
        })
    }

    /// The problems one per line, then a summary line.
    pub fn to_text(&self) -> String {
        let mut s = String::new();
        for p in &self.problems {
            s.push_str(&format!("{p}\n"));
        }
        s.push_str(&format!(
            "{} error(s), {} warning(s)\n",
            self.errors(),
            self.warnings()
        ));
        s
    }
}

/// Reads the text of an answer: the JSON of a fenced block or the first object in the text, then
/// the document. Malformed JSON is one error with the line and column in the original text.
pub fn import_text(text: &str) -> Report {
    match parse_text(text) {
        Ok(doc) => import_value(&doc),
        Err(p) => Report {
            problems: vec![p],
            song: None,
        },
    }
}

/// Reads a parsed document.
pub fn import_value(doc: &Value) -> Report {
    import::import(doc)
}

fn bad(found: impl Into<String>, expected: &str) -> Problem {
    Problem {
        severity: Severity::Error,
        path: "$".into(),
        found: found.into(),
        expected: expected.into(),
    }
}

const JSON_EXPECTED: &str = "valid JSON (UTF-8, no comments, no trailing commas)";

/// The JSON value of an answer. The JSON may sit in a fenced block (three backticks, with or
/// without `json`) or between other text; what follows the value is ignored.
pub fn parse_text(text: &str) -> Result<Value, Problem> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let start = json_start(text);
    let Some(start) = start else {
        return Err(bad(
            "no JSON object in the text",
            "a JSON object, alone or inside a ```json block",
        ));
    };
    let mut it = serde_json::Deserializer::from_str(&text[start..]).into_iter::<Value>();
    match it.next() {
        Some(Ok(v)) => Ok(v),
        Some(Err(e)) => {
            let (mut line, mut col) = (e.line(), e.column());
            let before = &text[..start];
            if line == 1 {
                col += before.rsplit('\n').next().map_or(0, |l| l.chars().count());
            }
            line += before.matches('\n').count();
            let msg = e.to_string();
            let msg = msg.split(" at line ").next().unwrap_or(&msg);
            Err(bad(
                format!("{msg} at line {line}, column {col}"),
                JSON_EXPECTED,
            ))
        }
        None => Err(bad("no JSON object in the text", "a JSON object")),
    }
}

/// The byte where the JSON starts: after the line of the first fence whose content begins with
/// `{`, else the first non-blank character when it opens an object or array, else the first `{`.
fn json_start(text: &str) -> Option<usize> {
    let mut from = 0;
    while let Some(i) = text[from..].find("```") {
        let after = from + i + 3;
        if let Some(nl) = text[after..].find('\n') {
            let content = after + nl + 1;
            let rest = &text[content..];
            let t = rest.trim_start();
            if t.starts_with('{') {
                return Some(content + (rest.len() - t.len()));
            }
        }
        from = after;
    }
    let t = text.trim_start();
    if t.starts_with('{') || t.starts_with('[') {
        return Some(text.len() - t.len());
    }
    text.find('{')
}

/// The number of bytes a base64 string (RFC 4648, with padding) decodes to, or what is wrong
/// with it.
pub fn base64_len(s: &str) -> Result<usize, String> {
    let b = s.as_bytes();
    if !b.len().is_multiple_of(4) {
        return Err(format!("{} characters, not a multiple of 4", b.len()));
    }
    let pad = b.iter().rev().take_while(|&&c| c == b'=').count();
    if pad > 2 {
        return Err("more than two '=' padding characters".into());
    }
    let body = &b[..b.len() - pad];
    if let Some(i) = body
        .iter()
        .position(|&c| !(c.is_ascii_alphanumeric() || c == b'+' || c == b'/'))
    {
        return Err(format!("the character {:?} at {i}", char::from(body[i])));
    }
    Ok(b.len() / 4 * 3 - pad)
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// RFC 4648 base64 with padding.
pub fn base64_encode(data: &[u8]) -> String {
    let mut s = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = u32::from(c[0]) << 16
            | u32::from(c.get(1).copied().unwrap_or(0)) << 8
            | u32::from(c.get(2).copied().unwrap_or(0));
        for i in 0..4 {
            if i <= c.len() {
                s.push(B64[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

/// The bytes of a base64 string; `base64_len` says what is wrong with an invalid one.
pub fn base64_decode(s: &str) -> Result<Vec<u8>, String> {
    base64_len(s)?;
    let b = s.as_bytes();
    let val = |c: u8| B64.iter().position(|&x| x == c).unwrap_or(0) as u32;
    let mut out = Vec::with_capacity(b.len() / 4 * 3);
    for q in b.chunks(4) {
        let pad = q.iter().filter(|&&c| c == b'=').count();
        let n = q
            .iter()
            .fold(0u32, |a, &c| a << 6 | if c == b'=' { 0 } else { val(c) });
        out.extend(&n.to_be_bytes()[1..4 - pad]);
    }
    Ok(out)
}

/// The text of an input: a file, or the standard input for `-`.
pub fn read_input(input: &Path) -> Result<String, Fail> {
    let bytes = if input == Path::new("-") {
        let mut v = Vec::new();
        std::io::stdin()
            .read_to_end(&mut v)
            .map_err(|e| crate::fail(1, format!("standard input: {e}")))?;
        v
    } else {
        std::fs::read(input).map_err(|e| crate::fail(1, format!("{}: {e}", input.display())))?
    };
    String::from_utf8(bytes)
        .map_err(|e| crate::fail(1, format!("{}: not UTF-8 ({e})", input.display())))
}

fn print_report(r: &Report, json: bool, to_stderr: bool) {
    let out = if json {
        format!(
            "{}\n",
            serde_json::to_string_pretty(&r.to_json()).unwrap_or_default()
        )
    } else {
        r.to_text()
    };
    if to_stderr {
        eprint!("{out}");
    } else {
        print!("{out}");
    }
}

/// `orb song check`: prints the problems (stdout), fails (exit 1) when there is an error.
pub fn run_check(input: &Path, json: bool) -> Result<(), Fail> {
    let report = import_text(&read_input(input)?);
    print_report(&report, json, false);
    if report.has_errors() {
        return Err(crate::fail(
            1,
            format!("{}: {} error(s)", input.display(), report.errors()),
        ));
    }
    Ok(())
}

/// `orb song import`: writes the `.rbs` when there is no error. The problems go to stderr (as
/// JSON with `--json`); an error writes nothing and exits 1.
pub fn run_import(input: &Path, output: &Path, json: bool) -> Result<(), Fail> {
    let report = import_text(&read_input(input)?);
    print_report(&report, json, true);
    let Some(song) = report.song.as_ref().filter(|_| !report.has_errors()) else {
        return Err(crate::fail(
            1,
            format!(
                "{}: {} error(s), nothing written",
                input.display(),
                report.errors()
            ),
        ));
    };
    let bytes = song
        .write()
        .map_err(|e| crate::fail(1, format!("{}: {e}", input.display())))?;
    std::fs::write(output, bytes)
        .map_err(|e| crate::fail(1, format!("{}: {e}", output.display())))?;
    Ok(())
}
