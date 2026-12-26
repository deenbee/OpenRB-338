//! The checks of a module's drawings (docs/third_party_modules.md, sections 7.2 and 7.3), done
//! before resvg sees the file.
//!
//! What is accepted is a list: the static elements below, references to `#id` of the same file
//! only, and bounds on what a renderer would do with them (the elements counted with everything
//! each reference pulls in, their depth, and no reference that leads back to itself).

use std::collections::HashMap;

use roxmltree::{Document, Node, ParsingOptions};

use crate::problem::{Problem, Problems};

/// The most bytes of `panel.svg`.
pub const MAX_PANEL_BYTES: u64 = 512 * 1024;
/// The most bytes of one knob drawing.
pub const MAX_PART_BYTES: u64 = 128 * 1024;

/// The most elements, counting what every reference pulls in.
const MAX_ELEMENTS: u64 = 20_000;
/// The deepest tree, references included: renderers walk it by recursion.
const MAX_DEPTH: u32 = 32;
const MAX_STOPS: usize = 256;
/// Bounds that keep the XML parser's time linear enough: it compares every attribute of a tag
/// with the others, and copies the namespaces for every element that declares one.
const MAX_ATTRIBUTES: usize = 256;
const MAX_XMLNS: usize = 32;

const SVG_NS: &str = "http://www.w3.org/2000/svg";

const ELEMENTS: &[&str] = &[
    "svg",
    "g",
    "defs",
    "title",
    "desc",
    "metadata",
    "symbol",
    "use",
    "path",
    "rect",
    "circle",
    "ellipse",
    "line",
    "polyline",
    "polygon",
    "linearGradient",
    "radialGradient",
    "stop",
    "clipPath",
    "mask",
];

/// What the root's `viewBox` must be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Viewbox {
    /// `0 0 840 H`, with the panel's height.
    Panel { height: f64 },
    /// `0 0 S S`, a knob's drawing.
    Knob,
}

/// Every problem of the drawing `file`; none when it may be drawn.
pub fn check_svg(file: &str, bytes: &[u8], viewbox: Viewbox) -> Vec<Problem> {
    let mut p = Problems::new(file);
    let limit = match viewbox {
        Viewbox::Panel { .. } => MAX_PANEL_BYTES,
        Viewbox::Knob => MAX_PART_BYTES,
    };
    if bytes.len() as u64 > limit {
        p.error(
            "$",
            format!("{} bytes", bytes.len()),
            &format!("at most {limit}"),
        );
        return p.into_vec();
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => check(
            &mut p,
            text.strip_prefix('\u{feff}').unwrap_or(text),
            viewbox,
        ),
        Err(_) => p.error("$", "bytes that are not UTF-8", "SVG in UTF-8"),
    }
    p.into_vec()
}

/// What must be known before the XML parser runs.
fn pre_scan(p: &mut Problems, text: &str) -> bool {
    if text.to_ascii_lowercase().contains("@import") {
        p.error("$", "@import", "no @import");
        return false;
    }
    if text.matches("xmlns").count() > MAX_XMLNS {
        p.error("$", "many namespace declarations", "at most 32 xmlns");
        return false;
    }
    let bytes = text.as_bytes();
    let find = |from: usize, end: &str| {
        text.get(from..)
            .and_then(|rest| rest.find(end))
            .map_or(text.len(), |i| from + i + end.len())
    };
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] != b'<' {
            at += 1;
            continue;
        }
        let rest = &bytes[at..];
        if rest.starts_with(b"<!--") {
            at = find(at + 4, "-->");
        } else if rest.starts_with(b"<![CDATA[") {
            at = find(at + 9, "]]>");
        } else if rest.starts_with(b"<?") {
            at = find(at + 2, "?>");
        } else if rest.starts_with(b"<!") {
            p.error("$", "a DOCTYPE or another declaration", "no DOCTYPE");
            return false;
        } else {
            let (mut quote, mut values) = (None, 0);
            at += 1;
            while at < bytes.len() {
                let b = bytes[at];
                at += 1;
                match quote {
                    Some(q) if b == q => quote = None,
                    Some(_) => {}
                    None if b == b'"' || b == b'\'' => {
                        quote = Some(b);
                        values += 1;
                    }
                    None if b == b'>' => break,
                    None => {}
                }
            }
            if values > MAX_ATTRIBUTES {
                p.error(
                    "$",
                    "a tag with many attributes",
                    "at most 256 on an element",
                );
                return false;
            }
        }
    }
    true
}

/// The ids named by every `url(...)` of an attribute's value, or `None` when one of them is not
/// `url(#id)`.
fn url_targets(value: &str) -> Option<Vec<&str>> {
    let lower = value.to_ascii_lowercase();
    let mut out = Vec::new();
    for (at, _) in lower.match_indices("url") {
        let after = value[at + 3..].trim_start();
        // A comment or an escape there could hide the parenthesis from this reading.
        if after.starts_with("/*") || after.starts_with('\\') {
            return None;
        }
        if !after.starts_with('(') {
            continue;
        }
        if !value[at..].starts_with("url(") {
            return None;
        }
        let mut rest = value[at + 4..].trim_start();
        let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''));
        rest = &rest[usize::from(quote.is_some())..];
        rest = rest.strip_prefix('#')?;
        let end = rest.find(|c: char| c.is_whitespace() || "\"'()".contains(c))?;
        let (id, mut tail) = rest.split_at(end);
        if let Some(q) = quote {
            tail = tail.strip_prefix(q)?;
        }
        if id.is_empty() || !tail.trim_start().starts_with(')') {
            return None;
        }
        out.push(id);
    }
    Some(out)
}

/// An element as the bounds see it: its children and what it refers to.
#[derive(Default)]
struct Element {
    children: Vec<usize>,
    refs: Vec<usize>,
}

fn check_attributes<'a>(p: &mut Problems, node: Node<'a, '_>, name: &str) -> Vec<&'a str> {
    let mut targets = Vec::new();
    for a in node.attributes() {
        let key = format!("<{name}> {}", a.name());
        let value = a.value();
        if a.namespace().is_none() && a.name().to_ascii_lowercase().starts_with("on") {
            p.error(&key, "an event handler", "a static drawing");
        }
        if value.to_ascii_lowercase().contains("@import") {
            p.error(&key, "@import", "no @import");
        }
        if a.name() == "style" && (value.contains('\\') || value.contains("/*")) {
            p.error(&key, "a CSS escape or comment", "plain declarations");
        }
        if a.name() == "href" {
            match value.strip_prefix('#').filter(|id| !id.is_empty()) {
                Some(id) => targets.push(id),
                None => p.error(&key, format!("{value:?}"), "#id of the same file"),
            }
        }
        match url_targets(value) {
            Some(ids) => targets.extend(ids),
            None => p.error(&key, format!("{value:?}"), "url(#id) of the same file only"),
        }
    }
    targets
}

fn check_viewbox(p: &mut Problems, root: Node, viewbox: Viewbox) {
    let value = root.attribute("viewBox").unwrap_or_default();
    let numbers: Vec<Option<f64>> = value
        .split([' ', ',', '\t', '\r', '\n'])
        .filter(|s| !s.is_empty())
        .map(|s| s.parse::<f64>().ok().filter(|n| n.is_finite()))
        .collect();
    let (ok, expected) = match (viewbox, numbers.as_slice()) {
        (Viewbox::Panel { height }, v) => (
            v == [Some(0.0), Some(0.0), Some(840.0), Some(height)],
            format!("\"0 0 840 {height}\""),
        ),
        (Viewbox::Knob, [Some(x), Some(y), Some(w), Some(h)]) => (
            *x == 0.0 && *y == 0.0 && *w > 0.0 && w == h,
            "a square \"0 0 S S\"".to_string(),
        ),
        (Viewbox::Knob, _) => (false, "a square \"0 0 S S\"".to_string()),
    };
    if !ok {
        p.error("<svg> viewBox", format!("{value:?}"), &expected);
    }
}

fn check(p: &mut Problems, text: &str, viewbox: Viewbox) {
    if !pre_scan(p, text) {
        return;
    }
    let options = ParsingOptions {
        allow_dtd: false,
        nodes_limit: 100_000,
        ..ParsingOptions::default()
    };
    let doc = match Document::parse_with_options(text, options) {
        Ok(doc) => doc,
        Err(e) => return p.error("$", e.to_string(), "SVG"),
    };
    let root = doc.root_element();
    if root.tag_name().name() != "svg" || root.tag_name().namespace() != Some(SVG_NS) {
        return p.error("$", "another document", "<svg> in the SVG namespace");
    }
    check_viewbox(p, root, viewbox);

    let mut elements: Vec<Element> = Vec::new();
    let mut depths: Vec<u32> = Vec::new();
    let mut targets: Vec<Vec<&str>> = Vec::new();
    let mut ids: HashMap<&str, usize> = HashMap::new();
    let mut index: HashMap<roxmltree::NodeId, usize> = HashMap::new();
    for node in doc.descendants() {
        if node.is_pi() {
            p.error("$", "a processing instruction", "elements only");
        }
        if !node.is_element() {
            continue;
        }
        let name = node.tag_name().name();
        let here = elements.len();
        if here as u64 >= MAX_ELEMENTS {
            return p.error("$", "more than 20000 elements", "at most 20000");
        }
        if node.tag_name().namespace() != Some(SVG_NS) || !ELEMENTS.contains(&name) {
            p.error(
                &format!("<{name}>"),
                "an element that is not accepted",
                "shapes, groups, gradients, clips, masks and <use>",
            );
        }
        if name == "svg" && node != root {
            p.error("<svg>", "a second <svg>", "one, at the root");
        }
        let mut depth = 1;
        if let Some(&parent) = node.parent_element().and_then(|n| index.get(&n.id())) {
            elements[parent].children.push(here);
            depth = depths[parent] + 1;
        }
        if depth > MAX_DEPTH {
            return p.error("$", "elements more than 32 deep", "at most 32");
        }
        if matches!(name, "title" | "desc" | "metadata") && node.children().any(|c| c.is_element())
        {
            p.error(&format!("<{name}>"), "elements inside", "text only");
        }
        if matches!(name, "linearGradient" | "radialGradient")
            && node.children().filter(|c| c.is_element()).count() > MAX_STOPS
        {
            p.error(&format!("<{name}>"), "many stops", "at most 256");
        }
        if let Some(id) = node.attribute("id")
            && ids.insert(id, here).is_some()
        {
            p.error(
                &format!("<{name}> id"),
                format!("{id:?} again"),
                "unique ids",
            );
        }
        targets.push(check_attributes(p, node, name));
        index.insert(node.id(), here);
        elements.push(Element::default());
        depths.push(depth);
    }
    for (element, targets) in elements.iter_mut().zip(&targets) {
        // A reference to an id that is not there draws nothing.
        element.refs = targets.iter().filter_map(|t| ids.get(t).copied()).collect();
    }
    check_expansion(p, &elements);
}

/// Bounds what drawing the file takes: the root with everything its references pull in.
fn check_expansion(p: &mut Problems, elements: &[Element]) {
    // (elements, depth) of each element that is done.
    let mut done: Vec<Option<(u64, u32)>> = vec![None; elements.len()];
    let mut open = vec![false; elements.len()];
    let next = |e: &Element, n: usize| {
        e.children
            .get(n)
            .or_else(|| e.refs.get(n - e.children.len()))
            .copied()
    };
    let mut stack = vec![(0, 0, 1u64, 1u32)];
    open[0] = true;
    while let Some(top) = stack.last_mut() {
        let (at, edge, size, height) = *top;
        match next(&elements[at], edge) {
            Some(to) => match done[to] {
                Some((s, h)) => *top = (at, edge + 1, size.saturating_add(s), height.max(h + 1)),
                None if open[to] => {
                    return p.error("$", "references that lead back", "no cycle of references");
                }
                None => {
                    if stack.len() > MAX_DEPTH as usize {
                        return p.error("$", "references more than 32 deep", "at most 32");
                    }
                    open[to] = true;
                    stack.push((to, 0, 1, 1));
                }
            },
            None => {
                done[at] = Some((size, height));
                open[at] = false;
                stack.pop();
            }
        }
    }
    if let Some((size, height)) = done[0] {
        if size > MAX_ELEMENTS {
            p.error(
                "$",
                "more than 20000 elements once the references are followed",
                "at most 20000",
            );
        }
        if height > MAX_DEPTH {
            p.error("$", "references more than 32 deep", "at most 32");
        }
    }
}
