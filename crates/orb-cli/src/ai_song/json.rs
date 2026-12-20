//! A small ordered JSON tree and its pretty printer, for the export: the keys come out in the
//! order of the specification (`serde_json`'s map sorts them), the steps and the points are
//! written in lines a person reads, and the text is deterministic.

/// A JSON value with its object keys in order.
#[derive(Clone, Debug, PartialEq)]
pub enum J {
    Bool(bool),
    /// The number as it is written.
    Num(String),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
}

impl J {
    pub fn int(n: impl Into<i64>) -> J {
        J::Num(n.into().to_string())
    }

    pub fn str(s: impl Into<String>) -> J {
        J::Str(s.into())
    }

    /// An object of the given members.
    pub fn obj<const N: usize>(members: [(&str, J); N]) -> J {
        J::Obj(
            members
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .collect(),
        )
    }

    fn scalar(&self) -> bool {
        !matches!(self, J::Arr(_) | J::Obj(_))
    }

    /// The value on one line: `{ "at": "5", "on": true }`, `["C2", "-"]`.
    fn inline(&self) -> String {
        match self {
            J::Bool(b) => b.to_string(),
            J::Num(n) => n.clone(),
            J::Str(s) => serde_json::to_string(s).unwrap_or_default(),
            J::Arr(a) => {
                let items: Vec<String> = a.iter().map(J::inline).collect();
                format!("[{}]", items.join(", "))
            }
            J::Obj(o) if o.is_empty() => "{}".into(),
            J::Obj(o) => {
                let items: Vec<String> = o
                    .iter()
                    .map(|(k, v)| {
                        format!(
                            "{}: {}",
                            serde_json::to_string(k).unwrap_or_default(),
                            v.inline()
                        )
                    })
                    .collect();
                format!("{{ {} }}", items.join(", "))
            }
        }
    }

    /// The pretty text, ending with a line break.
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        self.write(0, &mut out);
        out.push('\n');
        out
    }

    fn write(&self, indent: usize, out: &mut String) {
        const WIDTH: usize = 100;
        let pad = "  ".repeat(indent);
        match self {
            J::Arr(a) if a.iter().all(J::scalar) => {
                let one = self.inline();
                if pad.len() + one.len() + 20 <= WIDTH || a.is_empty() {
                    out.push_str(&one);
                    return;
                }
                // scalars wrapped at the width, several to a line
                out.push_str("[\n");
                let mut line = String::new();
                for (i, v) in a.iter().enumerate() {
                    let item = v.inline();
                    let sep = if i + 1 < a.len() { "," } else { "" };
                    if !line.is_empty() && pad.len() + 2 + line.len() + item.len() + 2 > WIDTH {
                        out.push_str(&format!("{pad}  {}\n", line.trim_end()));
                        line.clear();
                    }
                    line.push_str(&format!("{item}{sep} "));
                }
                out.push_str(&format!("{pad}  {}\n{pad}]", line.trim_end()));
            }
            J::Arr(a) => {
                out.push_str("[\n");
                for (i, v) in a.iter().enumerate() {
                    out.push_str(&format!("{pad}  "));
                    let one = v.inline();
                    if pad.len() + one.len() + 4 <= WIDTH {
                        out.push_str(&one);
                    } else {
                        v.write(indent + 1, out);
                    }
                    out.push_str(if i + 1 < a.len() { ",\n" } else { "\n" });
                }
                out.push_str(&format!("{pad}]"));
            }
            J::Obj(o) if !o.is_empty() => {
                out.push_str("{\n");
                for (i, (k, v)) in o.iter().enumerate() {
                    out.push_str(&format!(
                        "{pad}  {}: ",
                        serde_json::to_string(k).unwrap_or_default()
                    ));
                    v.write(indent + 1, out);
                    out.push_str(if i + 1 < o.len() { ",\n" } else { "\n" });
                }
                out.push_str(&format!("{pad}}}"));
            }
            _ => out.push_str(&self.inline()),
        }
    }
}
