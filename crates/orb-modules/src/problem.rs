//! What is wrong with a module's files, in the style of `orb song check`.

use std::fmt;

/// How bad a problem is: an error leaves the module (or the preset) out, a warning does not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

/// One problem of a module's file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub severity: Severity,
    /// The file, relative to the module's folder (`module.toml`, `parts/a.svg`); empty for the
    /// folder itself.
    pub file: String,
    /// What in the file, for example `control[2].max`; `$` for the whole file.
    pub key: String,
    /// What is there.
    pub found: String,
    /// What the format allows there.
    pub expected: String,
}

impl Problem {
    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let severity = match self.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
        };
        let file = if self.file.is_empty() {
            "folder"
        } else {
            &self.file
        };
        write!(
            f,
            "{severity}: {file}: {}: found {}; expected {}",
            self.key, self.found, self.expected
        )
    }
}

/// Whether one of them is an error.
pub fn has_errors(problems: &[Problem]) -> bool {
    problems.iter().any(Problem::is_error)
}

/// The most problems listed of one file, so that a hostile file cannot make the list large. When
/// there are more, one line after them says how many.
pub const MAX_PROBLEMS: usize = 100;

/// Collects the problems of one file.
pub(crate) struct Problems {
    file: String,
    list: Vec<Problem>,
    /// How many were not listed, and whether an error is among them.
    more: usize,
    more_errors: bool,
}

impl Problems {
    pub(crate) fn new(file: &str) -> Self {
        Problems {
            file: clip(file),
            list: Vec::new(),
            more: 0,
            more_errors: false,
        }
    }

    fn push(&mut self, severity: Severity, key: &str, found: &str, expected: &str) {
        // A warning never takes the place of an error: the last places stay for errors.
        let limit = match severity {
            Severity::Error => MAX_PROBLEMS,
            Severity::Warning => MAX_PROBLEMS / 2,
        };
        if self.list.len() >= limit {
            self.more += 1;
            self.more_errors |= severity == Severity::Error;
            return;
        }
        self.list.push(Problem {
            severity,
            file: self.file.clone(),
            key: clip(key),
            found: clip(found),
            expected: expected.to_string(),
        });
    }

    pub(crate) fn error(&mut self, key: &str, found: impl AsRef<str>, expected: &str) {
        self.push(Severity::Error, key, found.as_ref(), expected);
    }

    pub(crate) fn warn(&mut self, key: &str, found: impl AsRef<str>, expected: &str) {
        self.push(Severity::Warning, key, found.as_ref(), expected);
    }

    pub(crate) fn has_errors(&self) -> bool {
        has_errors(&self.list)
    }

    pub(crate) fn into_vec(mut self) -> Vec<Problem> {
        if self.more > 0 {
            let severity = if self.more_errors {
                Severity::Error
            } else {
                Severity::Warning
            };
            self.list.push(Problem {
                severity,
                file: self.file,
                key: "$".to_string(),
                found: format!("{} more problems", self.more),
                expected: "the listed ones fixed, then another check to see the rest".to_string(),
            });
        }
        self.list
    }
}

/// `text` short and on one line: what comes from a file goes to a terminal and a tooltip.
pub(crate) fn clip(text: &str) -> String {
    clip_to(text, 80)
}

/// [`clip`] after `max` characters.
pub(crate) fn clip_to(text: &str, max: usize) -> String {
    let mut out = String::new();
    for (i, c) in text.chars().enumerate() {
        if i == max {
            out.push_str("...");
            break;
        }
        if c.is_control() || is_bidi_control(c) {
            out.extend(c.escape_unicode());
        } else {
            out.push(c);
        }
    }
    out
}

/// The characters that change the direction of the text around them.
pub(crate) fn is_bidi_control(c: char) -> bool {
    matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}'
        | '\u{2066}'..='\u{2069}')
}
