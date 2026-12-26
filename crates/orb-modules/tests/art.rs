//! The drawings' rules (docs/third_party_modules.md 7.2 and 7.3).

use std::time::{Duration, Instant};

use orb_modules::{MAX_PANEL_BYTES, MAX_PART_BYTES, Viewbox, check_svg};

const PANEL: Viewbox = Viewbox::Panel { height: 104.0 };

fn svg(body: &str) -> String {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" \
         xmlns:xlink=\"http://www.w3.org/1999/xlink\" viewBox=\"0 0 840 104\">{body}</svg>"
    )
}

fn ok(text: &str) {
    let problems = check_svg("panel.svg", text.as_bytes(), PANEL);
    assert!(problems.is_empty(), "{problems:#?}\n{text}");
}

fn refused(text: &str) {
    let problems = check_svg("panel.svg", text.as_bytes(), PANEL);
    assert!(!problems.is_empty(), "accepted: {text:.300}");
}

#[test]
fn the_examples_drawings_pass() {
    let panel = include_str!("fixtures/acme.tapedelay/panel.svg");
    ok(panel);
    for part in [
        include_str!("fixtures/acme.tapedelay/parts/tone_body.svg"),
        include_str!("fixtures/acme.tapedelay/parts/tone_pointer.svg"),
    ] {
        assert_eq!(check_svg("a.svg", part.as_bytes(), Viewbox::Knob), []);
    }
}

#[test]
fn what_is_accepted() {
    ok(&svg(
        "<title>t</title><defs><linearGradient id=\"g\"><stop offset=\"0\"/></linearGradient>\
         <linearGradient id=\"h\" xlink:href=\"#g\"/><clipPath id=\"c\"><rect/></clipPath>\
         <mask id=\"m\"><circle/></mask><g id=\"s\"><path d=\"M0 0\"/></g></defs>\
         <g clip-path=\"url(#c)\" mask=\"url( '#m' )\"><rect fill=\"url(#h) red\" \
         style=\"stroke: url(&quot;#g&quot;); stroke-width: 2\"/><use href=\"#s\"/>\
         <use xlink:href=\"#s\"/><ellipse/><line/><polyline/><polygon/></g>",
    ));
    ok(&format!(
        "\u{feff}<?xml version=\"1.0\"?><!-- a > b -->{}",
        svg("")
    ));
}

#[test]
fn every_forbidden_construct() {
    for element in [
        "image",
        "feImage",
        "text",
        "script",
        "style",
        "foreignObject",
        "filter",
        "animate",
        "animateTransform",
        "animateMotion",
        "set",
        "a",
        "switch",
        "pattern",
        "marker",
        "font",
        "svg",
    ] {
        refused(&svg(&format!("<{element}/>")));
        refused(&svg(&format!("<g><{element}/></g>")));
    }
    for body in [
        "<rect onload=\"x()\"/>",
        "<use href=\"other.svg#a\"/>",
        "<use href=\"https://example.com/a.svg\"/>",
        "<use href=\"#\"/>",
        "<use xlink:href=\"data:image/svg+xml;base64,AA\"/>",
        "<linearGradient xlink:href=\"file:///etc/passwd\"/>",
        "<title><rect/></title>",
        "<metadata><x/></metadata>",
        "<x:rect xmlns:x=\"urn:x\"/>",
        "<rect xmlns=\"\"/>",
        "<?xml-stylesheet href=\"a.css\"?>",
        "<rect id=\"a\"/><rect id=\"a\"/>",
    ] {
        refused(&svg(body));
    }
    // url() to anything but #id, in an attribute and inside style.
    for url in [
        "url(a.svg#b)",
        "url(https://example.com/a)",
        "url('file:///c:/a')",
        "url(data:image/png;base64,AA)",
        "url()",
        "url(#)",
        "url(#a",
        "url('#a)",
        "url(#a b)",
        "URL(#a)",
        "url (#a)",
        "red url(#a) url(b)",
    ] {
        for attribute in [
            "fill",
            "stroke",
            "clip-path",
            "mask",
            "filter",
            "cursor",
            "d",
        ] {
            let url = url.replace('"', "&quot;");
            refused(&svg(&format!("<rect {attribute}=\"{url}\"/>")));
        }
        refused(&svg(&format!(
            "<rect style=\"fill: {}\"/>",
            url.replace('\'', "&apos;")
        )));
    }
    // Whatever the case, and with nothing between `url` and its parenthesis.
    refused(&svg("<rect onLoad=\"x()\"/>"));
    refused(&svg("<rect ONCLICK=\"x()\"/>"));
    refused(&svg("<rect style=\"@IMPORT 'a.css'\"/>"));
    refused(&svg("<!-- @Import -->"));
    refused(&svg("<rect fill=\"url/**/(a.png)\"/>"));
    refused(&svg("<rect fill=\"url /* */ (#a)\"/>"));
    refused(&svg("<rect fill=\"url\\28 a.png)\"/>"));
    refused(&svg("<rect fill=\"URL\\(a.png)\"/>"));
    // What a plain reading of the text would miss.
    refused(&svg("<rect style=\"fill: u\\72l(a.png)\"/>"));
    refused(&svg("<rect style=\"fill: url/**/(a.png)\"/>"));
    refused(&svg("<rect fill=\"&#117;rl(a.png)\"/>"));
    refused(&svg("<rect style=\"@import 'a.css'\"/>"));
    refused(&svg("<rect style=\"&#64;import 'a.css'\"/>"));
    refused(&svg("<!-- @import -->"));
    refused(&format!("<!DOCTYPE svg>{}", svg("")));
    refused(&format!(
        "<!DOCTYPE svg [<!ENTITY a \"aaaaaaaaaa\">]>{}",
        svg("<title>&a;</title>")
    ));
}

#[test]
fn the_root() {
    let root = |viewbox: &str| {
        format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{viewbox}\"/>")
    };
    ok(&root("0,0, 840.0 104"));
    for viewbox in [
        "",
        "0 0 840",
        "0 0 840 105",
        "0 0 841 104",
        "1 0 840 104",
        "0 0 840 x",
    ] {
        refused(&root(viewbox));
    }
    let knob = |viewbox: &str| check_svg("a.svg", root(viewbox).as_bytes(), Viewbox::Knob);
    assert!(knob("0 0 40 40").is_empty());
    for viewbox in [
        "0 0 40 41",
        "0 0 0 0",
        "0 0 -4 -4",
        "1 1 40 40",
        "0 0 inf inf",
    ] {
        assert!(!knob(viewbox).is_empty(), "{viewbox}");
    }
    refused("<svg viewBox=\"0 0 840 104\"/>");
    refused("<g xmlns=\"http://www.w3.org/2000/svg\"/>");
    refused("");
    refused("<svg");
    assert!(!check_svg("panel.svg", &[0x1f, 0x8b, 8, 0, 0xff], PANEL).is_empty());
}

#[test]
fn the_sizes() {
    let big = svg(&" ".repeat(MAX_PANEL_BYTES as usize));
    refused(&big);
    let part = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 4 4\">{}</svg>",
        " ".repeat(MAX_PART_BYTES as usize)
    );
    assert!(!check_svg("a.svg", part.as_bytes(), Viewbox::Knob).is_empty());
}

/// `<use>` of `<use>`: each level draws the one below ten times.
fn bomb(levels: usize) -> String {
    let mut body = "<defs><rect id=\"l0\"/>".to_string();
    for i in 1..=levels {
        let uses = format!("<use href=\"#l{}\"/>", i - 1).repeat(10);
        body += &format!("<g id=\"l{i}\">{uses}</g>");
    }
    svg(&format!("{body}</defs><use href=\"#l{levels}\"/>"))
}

#[test]
fn what_a_renderer_would_do_is_bounded() {
    let start = Instant::now();
    ok(&svg(&"<rect/>".repeat(19_999)));
    refused(&svg(&"<rect/>".repeat(20_000)));
    ok(&bomb(2));
    refused(&bomb(5));
    refused(&bomb(12));
    // Depth, by nesting and by reference.
    let nest = |n: usize| svg(&format!("{}{}", "<g>".repeat(n), "</g>".repeat(n)));
    ok(&nest(31));
    refused(&nest(32));
    refused(&nest(40_000));
    let chain = |n: usize| {
        let links: String = (0..n)
            .map(|i| format!("<clipPath id=\"c{i}\" clip-path=\"url(#c{})\"/>", i + 1))
            .collect();
        svg(&format!("{links}<clipPath id=\"c{n}\"/>"))
    };
    ok(&chain(10));
    refused(&chain(5000));
    // Cycles.
    refused(&svg("<use id=\"a\" href=\"#a\"/>"));
    refused(&svg("<g id=\"a\"><use href=\"#a\"/></g>"));
    refused(&svg(
        "<g id=\"a\"><use href=\"#b\"/></g><g id=\"b\"><use href=\"#a\"/></g>",
    ));
    refused(&svg("<linearGradient id=\"a\" href=\"#a\"/>"));
    refused(&svg(
        "<clipPath id=\"c\"><rect clip-path=\"url(#c)\"/></clipPath>",
    ));
    // Gradient stops.
    let stops = format!("<linearGradient>{}</linearGradient>", "<stop/>".repeat(257));
    refused(&svg(&stops));
    // What would make the XML parser itself slow.
    let attributes: String = (0..60_000).map(|i| format!(" a{i}=''")).collect();
    refused(&svg(&format!("<rect{attributes}/>")));
    let spaces: String = (0..10_000).map(|i| format!("<g xmlns:n{i}='u'>")).collect();
    refused(&svg(&spaces));
    assert!(
        start.elapsed() < Duration::from_secs(30),
        "{:?}",
        start.elapsed()
    );
}

#[test]
fn random_bytes_do_not_panic() {
    let pieces = [
        "<",
        ">",
        "/",
        "=",
        "\"",
        "'",
        " ",
        "svg",
        "g",
        "use",
        "href",
        "#a",
        "url(",
        ")",
        "id",
        "xmlns",
        "<!--",
        "-->",
        "<![CDATA[",
        "]]>",
        "<?",
        "?>",
        "<!",
        "&",
        ";",
        "é",
        "\u{0}",
    ];
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = move |n: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % n as u64) as usize
    };
    for round in 0..3000 {
        let mut text = if round % 2 == 0 {
            String::new()
        } else {
            svg("<g id=\"a\"><rect fill=\"url(#a)\"/></g>")
        };
        for _ in 0..next(60) {
            let mut at = next(text.len() + 1);
            while !text.is_char_boundary(at) {
                at -= 1;
            }
            text.insert_str(at, pieces[next(pieces.len())]);
        }
        check_svg("panel.svg", text.as_bytes(), PANEL);
        let bytes: Vec<u8> = (0..next(200)).map(|_| next(256) as u8).collect();
        check_svg("panel.svg", &bytes, PANEL);
    }
}
