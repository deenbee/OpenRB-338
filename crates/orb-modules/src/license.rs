//! `module.license`: the form of an SPDX expression (a scan checks only that), and whether the
//! license is free software that GPL-3.0-only code can be passed on with (section 9.4, for
//! `orb module check`).

/// The licenses of [`check_free`], by their SPDX ids: free software that can be combined with
/// GPL-3.0-only code (the FSF's list of GPL-compatible licenses). `GPL-2.0-only` is not one.
pub const FREE_LICENSES: &[&str] = &[
    "0BSD",
    "AGPL-3.0-only",
    "AGPL-3.0-or-later",
    "Apache-2.0",
    "Artistic-2.0",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "BSL-1.0",
    "CC0-1.0",
    "GPL-2.0-or-later",
    "GPL-3.0-only",
    "GPL-3.0-or-later",
    "ISC",
    "LGPL-2.0-only",
    "LGPL-2.0-or-later",
    "LGPL-2.1-only",
    "LGPL-2.1-or-later",
    "LGPL-3.0-only",
    "LGPL-3.0-or-later",
    "MIT",
    "MIT-0",
    "MPL-2.0",
    "NCSA",
    "Unlicense",
    "UPL-1.0",
    "WTFPL",
    "X11",
    "Zlib",
];

/// The ids that have a `+` form meaning "or later" which is compatible though the id alone is not.
const FREE_WITH_PLUS: &[&str] = &["GPL-2.0", "GPL-3.0", "LGPL-2.0", "LGPL-2.1", "LGPL-3.0"];

/// The exceptions of [`check_free`] (after `WITH`): each only gives more permissions, so the
/// license it belongs to is judged without it.
pub const FREE_EXCEPTIONS: &[&str] = &[
    "Bison-exception-2.2",
    "Classpath-exception-2.0",
    "Font-exception-2.0",
    "GCC-exception-3.1",
    "GPL-3.0-linking-exception",
    "LLVM-exception",
];

/// The longest expression read.
const MAX_LEN: usize = 256;

/// Whether `text` has the form of an SPDX license expression (`LicenseRef-...` included). The ids
/// are not looked up.
pub fn check_form(text: &str) -> Result<(), String> {
    evaluate(text, &|_, _, _| true).map(|_| ())
}

/// Whether the expression lets the module be passed on as free software with GPL-3.0-only code:
/// one side of an `OR` is enough, both sides of an `AND` are needed, `LicenseRef-...` is not free.
pub fn check_free(text: &str) -> Result<(), String> {
    let free = evaluate(text, &|id, plus, exception| {
        let listed = |list: &[&str], x: &str| list.iter().any(|l| l.eq_ignore_ascii_case(x));
        (listed(FREE_LICENSES, id) || plus && listed(FREE_WITH_PLUS, id))
            && exception.is_none_or(|e| listed(FREE_EXCEPTIONS, e))
    })?;
    if free {
        Ok(())
    } else {
        Err("not a free license that is compatible with GPL-3.0-only".to_string())
    }
}

/// Judges one license of the expression: its id, whether it has a `+`, and its exception.
type Judge<'a> = dyn Fn(&str, bool, Option<&str>) -> bool + 'a;

fn evaluate(text: &str, judge: &Judge) -> Result<bool, String> {
    if text.len() > MAX_LEN {
        return Err(format!("longer than {MAX_LEN} bytes"));
    }
    let spaced = text.replace('(', " ( ").replace(')', " ) ");
    // Only the space separates: a tab or a new line is not part of an expression.
    let tokens: Vec<&str> = spaced.split(' ').filter(|t| !t.is_empty()).collect();
    let mut parser = Parser {
        tokens,
        at: 0,
        judge,
    };
    let value = parser.or(0)?;
    match parser.peek() {
        None => Ok(value),
        Some(t) => Err(format!("{t:?} where the expression should end")),
    }
}

struct Parser<'t, 'j> {
    tokens: Vec<&'t str>,
    at: usize,
    judge: &'j Judge<'j>,
}

impl<'t> Parser<'t, '_> {
    fn peek(&self) -> Option<&'t str> {
        self.tokens.get(self.at).copied()
    }

    fn take(&mut self) -> Option<&'t str> {
        let t = self.peek();
        self.at += usize::from(t.is_some());
        t
    }

    fn or(&mut self, depth: usize) -> Result<bool, String> {
        let mut value = self.and(depth)?;
        while self.peek() == Some("OR") {
            self.at += 1;
            value |= self.and(depth)?;
        }
        Ok(value)
    }

    fn and(&mut self, depth: usize) -> Result<bool, String> {
        let mut value = self.one(depth)?;
        while self.peek() == Some("AND") {
            self.at += 1;
            value &= self.one(depth)?;
        }
        Ok(value)
    }

    fn one(&mut self, depth: usize) -> Result<bool, String> {
        let Some(token) = self.take() else {
            return Err("the expression ends where a license id should be".to_string());
        };
        if token == "(" {
            if depth == 16 {
                return Err("parentheses more than 16 deep".to_string());
            }
            let value = self.or(depth + 1)?;
            return match self.take() {
                Some(")") => Ok(value),
                _ => Err("a \"(\" without its \")\"".to_string()),
            };
        }
        let (id, plus) = match token.strip_suffix('+') {
            Some(id) => (id, true),
            None => (token, false),
        };
        let reference = match id.split_once(':') {
            Some((doc, r)) => {
                is_id(doc)
                    && doc.starts_with("DocumentRef-")
                    && r.starts_with("LicenseRef-")
                    && is_id(r)
            }
            None => is_id(id),
        };
        if !reference || matches!(id, "AND" | "OR" | "WITH") {
            return Err(format!("{token:?} where a license id should be"));
        }
        let exception = if self.peek() == Some("WITH") {
            self.at += 1;
            match self.take() {
                Some(e) if is_id(e) && !matches!(e, "AND" | "OR" | "WITH") => Some(e),
                _ => return Err("WITH without an exception id".to_string()),
            }
        } else {
            None
        };
        Ok((self.judge)(id, plus, exception))
    }
}

fn is_id(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forms() {
        for good in [
            "GPL-3.0-only",
            "MIT OR Apache-2.0",
            "(MIT AND BSD-2-Clause) OR GPL-2.0+",
            "Apache-2.0 WITH LLVM-exception",
            "LicenseRef-acme-1",
            "DocumentRef-a:LicenseRef-b",
            "SomethingNobodyKnows-1.0",
        ] {
            assert_eq!(check_form(good), Ok(()), "{good}");
        }
        let long = "MIT OR ".repeat(40) + "MIT";
        let deep = "(".repeat(20) + "MIT" + &")".repeat(20);
        for bad in [
            "",
            "  ",
            "MIT OR",
            "OR MIT",
            "MIT Apache-2.0",
            "MIT or Apache-2.0",
            "(MIT",
            "MIT)",
            "MIT WITH",
            "GPL 3",
            "free!",
            "MIT\nOR ISC",
            "a:b",
            &long,
            &deep,
        ] {
            assert!(check_form(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn free() {
        for id in FREE_LICENSES {
            assert_eq!(check_free(id), Ok(()), "{id}");
        }
        for good in [
            "gpl-3.0-only",
            "GPL-2.0+",
            "LGPL-2.1+",
            "GPL-2.0-only OR MIT",
            "MIT AND (Zlib OR LicenseRef-x)",
            "Apache-2.0 WITH LLVM-exception",
        ] {
            assert_eq!(check_free(good), Ok(()), "{good}");
        }
        for bad in [
            "GPL-2.0-only",
            "GPL-2.0",
            "LicenseRef-acme",
            "CC-BY-NC-4.0",
            "BUSL-1.1",
            "MIT AND LicenseRef-x",
            "Apache-2.0 WITH Commons-Clause",
            "GPL-2.0-only WITH Classpath-exception-2.0",
            "Proprietary",
            "MIT OR",
        ] {
            assert!(check_free(bad).is_err(), "{bad}");
        }
    }
}
