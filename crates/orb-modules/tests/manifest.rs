//! The rules of `module.toml` (docs/third_party_modules.md 4.1 to 4.3, 7.1, 7.3): each one is
//! broken in the example's manifest and found.

use orb_modules::manifest::{ControlKind, Curve, PartKind, RESERVED_VENDORS};
use orb_modules::{MAX_PROBLEMS, Manifest, Problem, Severity, parse_manifest};

const EXAMPLE: &str = include_str!("fixtures/acme.tapedelay/module.toml");

fn read(text: &str, panel: bool) -> (Option<Manifest>, Vec<Problem>) {
    parse_manifest(text, "acme.tapedelay", panel)
}

/// The example with the first `from` replaced by `to`.
fn with(from: &str, to: &str) -> String {
    assert!(EXAMPLE.contains(from), "{from:?} is not in the example");
    EXAMPLE.replacen(from, to, 1)
}

/// The text is refused, with an error at `key`.
fn refused(text: &str, panel: bool, key: &str) -> Vec<Problem> {
    let (manifest, problems) = read(text, panel);
    assert!(manifest.is_none(), "accepted: {key}");
    assert!(
        problems.iter().any(|p| p.is_error() && p.key == key),
        "no error at {key}: {problems:#?}"
    );
    problems
}

fn accepted(text: &str, panel: bool) -> Manifest {
    let (manifest, problems) = read(text, panel);
    assert!(problems.is_empty(), "{problems:#?}");
    manifest.unwrap()
}

#[test]
fn the_example_loads() {
    let m = accepted(EXAMPLE, true);
    assert_eq!(m.id, "acme.tapedelay");
    assert_eq!((m.name.as_str(), m.version), ("Tape Delay", (1, 2, 0)));
    assert_eq!((m.inputs.len(), m.outputs.len()), (1, 1));
    assert_eq!((m.controls.len(), m.meters.len()), (5, 1));
    assert!(matches!(
        m.controls[0].kind,
        ControlKind::Continuous {
            curve: Curve::Log,
            decimals: 0,
            ..
        }
    ));
    assert_eq!(m.panel.height, Some(104.0));
    assert_eq!(m.panel.parts.len(), 6);
    let PartKind::Knob { art: Some(art), .. } = &m.panel.parts[2].kind else {
        panic!("the TONE knob has its own art");
    };
    assert_eq!(art.body, "parts/tone_body.svg");
}

#[test]
fn the_example_is_the_documents() {
    let doc = include_str!("../../../docs/third_party_modules.md").replace("\r\n", "\n");
    let block = |after: &str, lang: &str| {
        let rest = &doc[doc.find(after).unwrap()..];
        let start = rest.find(lang).unwrap() + lang.len();
        let end = rest[start..].find("\n```").unwrap() + 1;
        rest[start..start + end].to_string()
    };
    assert_eq!(block("### 4.4", "```toml\n"), EXAMPLE);
    assert_eq!(
        block("`panel.svg`:", "```xml\n"),
        include_str!("fixtures/acme.tapedelay/panel.svg")
    );
    assert_eq!(
        block("`parts/tone_body.svg`:", "```xml\n"),
        include_str!("fixtures/acme.tapedelay/parts/tone_body.svg")
    );
    assert_eq!(
        block("`parts/tone_pointer.svg`:", "```xml\n"),
        include_str!("fixtures/acme.tapedelay/parts/tone_pointer.svg")
    );
}

#[test]
fn the_top_level() {
    for (from, to, key) in [
        ("format = \"orb-module\"", "format = \"module\"", "format"),
        ("format = \"orb-module\"", "", "format"),
        ("manifest = 1", "manifest = 0", "manifest"),
        ("manifest = 1", "manifest = \"1\"", "manifest"),
        ("manifest = 1", "manifest = 2", "manifest"),
        ("[module]", "[other]", "module"),
    ] {
        refused(&with(from, to), true, key);
    }
    // A later layout is not judged by these rules.
    let text = with("manifest = 1", "manifest = 2").replace("\"Acme Audio\"", "7");
    assert_eq!(refused(&text, true, "manifest").len(), 1);
}

#[test]
fn the_module_table() {
    let long = "x".repeat(25);
    let long = format!("name = \"{long}\"");
    let author = format!("author = \"{}\"", "x".repeat(65));
    let description = format!("description = \"{}\"", "x".repeat(201));
    for (from, to, key) in [
        ("id = \"acme.tapedelay\"", "", "module.id"),
        ("id = \"acme.tapedelay\"", "id = \"acme.echo\"", "module.id"),
        ("name = \"Tape Delay\"", "name = \"\"", "module.name"),
        ("name = \"Tape Delay\"", "name = \"  \"", "module.name"),
        ("name = \"Tape Delay\"", "name = \"a\\nb\"", "module.name"),
        (
            "name = \"Tape Delay\"",
            "name = \"a\\u202Eb\"",
            "module.name",
        ),
        ("name = \"Tape Delay\"", &long, "module.name"),
        ("\"1.2.0\"", "\"1.2\"", "module.version"),
        ("\"1.2.0\"", "\"1.2.0-beta\"", "module.version"),
        ("\"1.2.0\"", "\"1.02.0\"", "module.version"),
        ("\"1.2.0\"", "\"1.+2.0\"", "module.version"),
        ("abi = \"1.0\"", "abi = \"1\"", "module.abi"),
        ("abi = \"1.0\"", "abi = 1.0", "module.abi"),
        ("abi = \"1.0\"", "abi = \"1.1\"", "module.abi"),
        ("author = \"Acme Audio\"", "author = \"\"", "module.author"),
        ("author = \"Acme Audio\"", &author, "module.author"),
        ("\"GPL-3.0-only\"", "\"free for all!\"", "module.license"),
        ("license = \"GPL-3.0-only\"", "", "module.license"),
        (
            "description = \"A stereo",
            &format!("{description} #"),
            "module.description",
        ),
        ("https://", "http://", "module.homepage"),
        (
            "https://example.com/tapedelay",
            "https://",
            "module.homepage",
        ),
        ("latency = 0", "latency = -1", "module.latency"),
        ("latency = 0", "latency = 4097", "module.latency"),
        ("latency = 0", "latency = 1.5", "module.latency"),
    ] {
        refused(&with(from, to), true, key);
    }
    let newer = refused(&with("abi = \"1.0\"", "abi = \"2.0\""), true, "module.abi");
    assert!(newer[0].expected.contains("newer OpenRB-338"));
    assert_eq!(
        accepted(&with("latency = 0", "latency = 4096"), true).latency,
        4096
    );
    // A license that is not free is not refused here: that is `orb module check`'s.
    accepted(&with("\"GPL-3.0-only\"", "\"LicenseRef-acme\""), true);
}

#[test]
fn ids_and_reserved_vendors() {
    let check = |id: &str| {
        let text = with("id = \"acme.tapedelay\"", &format!("id = \"{id}\""));
        parse_manifest(&text, id, true)
    };
    let long = "a".repeat(33);
    for id in [
        "acme",
        "a.tapedelay",
        "acme.t",
        "acme.tape.delay",
        "Acme.tapedelay",
        "1cme.tapedelay",
        "acme.tape_delay",
        "-cme.tapedelay",
        &format!("{long}.delay"),
    ] {
        let (manifest, problems) = check(id);
        assert!(manifest.is_none(), "{id}");
        assert!(problems.iter().any(|p| p.key == "module.id"), "{id}");
    }
    let windows = ["con", "prn", "aux", "nul", "com1", "com9", "lpt1", "lpt9"];
    for vendor in RESERVED_VENDORS.iter().chain(&windows) {
        assert!(check(&format!("{vendor}.delay")).0.is_none(), "{vendor}");
    }
    for id in [
        "ac.de",
        "a-c.d-9",
        "orb-audio.delay",
        "com10.delay",
        "acme.con",
    ] {
        assert!(check(id).0.is_some(), "{id}");
    }
}

#[test]
fn ports() {
    let input = "[[input]]\nkey = \"in\"\nlabel = \"AUDIO IN\"\n";
    let output = "[[output]]\nkey = \"out\"\nlabel = \"AUDIO OUT\"\n";
    let port = |list: &str, n: usize| {
        (0..n)
            .map(|i| format!("[[{list}]]\nkey = \"p{i}\"\nlabel = \"P{i}\"\n"))
            .collect::<String>()
    };
    accepted(&with(input, ""), true);
    accepted(&with(input, &port("input", 4)), true);
    accepted(&with(output, &port("output", 2)), true);
    refused(&with(input, &port("input", 5)), true, "input");
    refused(&with(output, &port("output", 3)), true, "output");
    refused(&with(output, ""), true, "output");
    refused(&with("key = \"in\"", "key = \"In\""), true, "input[0].key");
    refused(&with("key = \"in\"", ""), true, "input[0].key");
    refused(&with(input, &input.repeat(2)), true, "input[1].key");
    refused(
        &with("\"AUDIO OUT\"", "\"AUDIO OUTPUT!\""),
        true,
        "output[0].label",
    );
    refused(&with("label = \"AUDIO IN\"", ""), true, "input[0].label");
}

#[test]
fn controls() {
    let steps = (0..65).map(|i| format!("\"s{i}\"")).collect::<Vec<_>>();
    let stepped = |steps: &str, default: &str| {
        format!("kind = \"stepped\"\nsteps = {steps}\ndefault = {default}\n#")
    };
    for (from, to, key) in [
        ("key = \"time_ms\"", "key = \"time-ms\"", "control[0].key"),
        ("key = \"time_ms\"", "key = \"active\"", "control[0].key"),
        ("key = \"feedback\"", "key = \"time_ms\"", "control[1].key"),
        (
            "label = \"TIME\"",
            "label = \"DELAY TIME!\"",
            "control[0].label",
        ),
        (
            "label = \"FEEDBACK\"",
            "label = \"TIME\"",
            "control[1].label",
        ),
        (
            "kind = \"continuous\"",
            "kind = \"knob\"",
            "control[0].kind",
        ),
        ("min = 20.0", "", "control[0].min"),
        ("min = 20.0", "min = -inf", "control[0].min"),
        ("max = 2000.0", "max = 2e9", "control[0].max"),
        ("max = 2000.0", "max = 20.0", "control[0].max"),
        ("max = 2000.0", "max = nan", "control[0].max"),
        ("default = 350.0", "default = 10.0", "control[0].default"),
        ("default = 350.0", "", "control[0].default"),
        ("curve = \"log\"", "curve = \"exp\"", "control[0].curve"),
        ("min = 20.0", "min = 0.0", "control[0].min"),
        ("unit = \"ms\"", "unit = \"seconds\"", "control[0].unit"),
        ("scale = 100.0", "scale = 0.0", "control[1].scale"),
        ("scale = 100.0", "scale = inf", "control[1].scale"),
        ("decimals = 0", "decimals = 4", "control[0].decimals"),
        ("default = false", "default = 0", "control[4].default"),
        (
            "default = false",
            "default = false\ncv = 1",
            "control[4].cv",
        ),
    ] {
        refused(&with(from, to), true, key);
    }
    let freeze = "kind = \"switch\"\ndefault = false";
    // FREEZE as a stepped control has a switch part, which is refused too: look at its key.
    for (to, key) in [
        (stepped("[\"A\"]", "0"), "control[4].steps"),
        (
            stepped(&format!("[{}]", steps.join(",")), "0"),
            "control[4].steps",
        ),
        (stepped("[\"A\", \"A\"]", "0"), "control[4].steps[1]"),
        (
            stepped("[\"A\", \"ABCDEFGHIJKLM\"]", "0"),
            "control[4].steps[1]",
        ),
        (stepped("[\"A\", 2]", "0"), "control[4].steps[1]"),
        (stepped("[\"A\", \"B\"]", "2"), "control[4].default"),
        (stepped("[\"A\", \"B\"]", "\"B\""), "control[4].default"),
    ] {
        refused(&with(freeze, &to), true, key);
    }
    let text = with(freeze, &stepped("[\"CLEAN\", \"WORN\", \"BROKEN\"]", "1"))
        .replace("kind = \"switch\"", "kind = \"selector\"");
    let m = accepted(&text, true);
    assert!(matches!(
        &m.controls[4].kind,
        ControlKind::Stepped { default: 1, .. }
    ));
    // At most 64.
    let many = (0..65)
        .map(|i| format!("[[control]]\nkey = \"k{i}\"\nlabel = \"K{i}\"\nkind = \"switch\"\n"))
        .collect::<String>();
    refused(&format!("{}\n{many}", head_only()), false, "control");
    // A number may be an integer.
    accepted(&with("min = 20.0", "min = 20"), true);
}

/// The example without controls, meters and panel.
fn head_only() -> &'static str {
    &EXAMPLE[..EXAMPLE.find("[[control]]").unwrap()]
}

#[test]
fn meters() {
    for (from, to, key) in [
        ("key = \"wet\"", "key = \"Wet\"", "meter[0].key"),
        ("label = \"WET\"", "label = \"\"", "meter[0].label"),
        ("max = 1.0\nhold", "max = 0.0\nhold", "meter[0].max"),
        (
            "min = 0.0\nmax = 1.0\nhold",
            "max = 1.0\nhold",
            "meter[0].min",
        ),
        ("hold = \"max\"", "hold = \"peak\"", "meter[0].hold"),
        ("hold = \"max\"", "", "meter[0].hold"),
    ] {
        refused(&with(from, to), true, key);
    }
    let many = (0..9)
        .map(|i| {
            format!(
                "[[meter]]\nkey = \"m{i}\"\nlabel = \"M{i}\"\nmin = 0\nmax = 1\n\
                 hold = \"last\"\n"
            )
        })
        .collect::<String>();
    refused(&format!("{}\n{many}", head_only()), false, "meter");
}

#[test]
fn keys_are_short_and_used_once() {
    let key = |n: usize| format!("key = \"{}\"", "k".repeat(n));
    refused(&with("key = \"in\"", &key(33)), true, "input[0].key");
    accepted(&with("key = \"in\"", &key(32)), true);
    let meter = "[[meter]]\nkey = \"wet\"\nlabel = \"WET\"\nmin = 0\nmax = 1\nhold = \"max\"\n";
    let problems = refused(&format!("{EXAMPLE}\n{meter}"), true, "meter[1].key");
    assert!(problems.iter().any(|p| p.key == "meter[1].label"));
}

#[test]
fn the_panel_and_its_parts() {
    for (from, to, key) in [
        ("height = 104", "height = 39", "panel.height"),
        ("height = 104", "height = 481", "panel.height"),
        ("height = 104", "", "panel.height"),
        ("kind = \"knob\"", "kind = \"slider\"", "panel.part[0].kind"),
        (
            "kind = \"knob\"",
            "kind = \"switch\"",
            "panel.part[0].control",
        ),
        (
            "kind = \"knob\"",
            "kind = \"selector\"",
            "panel.part[0].control",
        ),
        (
            "control = \"time_ms\"",
            "control = \"time\"",
            "panel.part[0].control",
        ),
        (
            "control = \"time_ms\"",
            "control = \"freeze\"",
            "panel.part[0].control",
        ),
        ("x = 60.0", "", "panel.part[0].x"),
        ("x = 60.0", "x = 20.0", "panel.part[0]"),
        ("x = 60.0", "x = 830.0", "panel.part[0]"),
        ("y = 44.0", "y = 80.0", "panel.part[0]"),
        ("x = 150.0", "x = 100.0", "panel.part[1]"),
        ("size = 42.0", "size = 23.0", "panel.part[0].size"),
        ("size = 42.0", "size = 97.0", "panel.part[0].size"),
        (
            "pointer = \"parts/tone_pointer.svg\"",
            "",
            "panel.part[2].pointer",
        ),
        ("body = \"parts/tone_body.svg\"", "", "panel.part[2].body"),
        ("meter = \"wet\"", "meter = \"dry\"", "panel.part[5].meter"),
        ("w = 200.0", "", "panel.part[5].w"),
        ("h = 12.0", "h = 0.0", "panel.part[5].h"),
        ("kind = \"meter\"", "kind = \"led\"", "panel.part[5].size"),
        (
            "kind = \"meter\"",
            "kind = \"led\"\nsize = 25",
            "panel.part[5].size",
        ),
    ] {
        refused(&with(from, to), true, key);
    }
    let value = |of: &str| {
        format!("{EXAMPLE}\n[[panel.part]]\nkind = \"value\"\n{of}x = 500\ny = 90\nw = 40\n")
    };
    accepted(&value("control = \"mix\"\n"), true);
    accepted(&value("meter = \"wet\"\n"), true);
    refused(&value(""), true, "panel.part[6]");
    refused(
        &value("control = \"mix\"\nmeter = \"wet\"\n"),
        true,
        "panel.part[6]",
    );
    let led =
        with("kind = \"meter\"", "kind = \"led\"\nsize = 6").replace("w = 200.0\nh = 12.0\n", "");
    accepted(&led, true);
    let second = format!(
        "{EXAMPLE}\n[[panel.part]]\nkind = \"switch\"\ncontrol = \"freeze\"\nx = 480\ny = 44\n"
    );
    refused(&second, true, "panel.part");
}

#[test]
fn paths_outside_parts_are_refused() {
    for path in [
        "tone_body.svg",
        "../tone_body.svg",
        "parts/../panel.svg",
        "parts/a/b.svg",
        "parts\\\\tone_body.svg",
        "/parts/tone_body.svg",
        "C:/parts/tone_body.svg",
        "parts/C:x.svg",
        "parts/.svg",
        "parts/a.b.svg",
        "parts/Tone.svg",
        "parts/con.svg",
        "parts/com1.svg",
        "parts/tone_body.png",
        "https://example.com/a.svg",
    ] {
        let text = with("\"parts/tone_body.svg\"", &format!("\"{path}\""));
        refused(&text, true, "panel.part[2].body");
    }
}

/// The example's panel without some of it.
fn without_parts(height: bool) -> String {
    let head = &EXAMPLE[..EXAMPLE.find("[panel]").unwrap()];
    if height {
        format!("{head}[panel]\nheight = 104\n")
    } else {
        head.to_string()
    }
}

#[test]
fn panel_svg_is_optional() {
    // Without it, with the parts and without them.
    accepted(EXAMPLE, false);
    let m = accepted(&without_parts(false), false);
    assert!(m.panel.parts.is_empty() && m.panel.height.is_none());
    refused(&without_parts(true), false, "panel.height");
    // Only some parts: refused either way.
    let freeze = "[[panel.part]]\nkind = \"switch\"\ncontrol = \"freeze\"\nx = 430.0\ny = 44.0\n";
    for panel in [false, true] {
        refused(&with(freeze, ""), panel, "panel.part");
    }
    // No parts with a panel.svg.
    refused(&without_parts(true), true, "panel.part");
    refused(&without_parts(false), true, "panel.height");
    // Nothing to place: a panel.svg needs no part.
    let bare = format!("{}[panel]\nheight = 40\n", head_only());
    accepted(&bare, true);
}

#[test]
fn every_problem_is_reported_together() {
    let text = EXAMPLE
        .replace("\"Tape Delay\"", "3")
        .replace("latency = 0", "latency = 9999")
        .replace("default = false", "default = \"off\"")
        .replace("hold = \"max\"", "hold = 1\ncolor = \"red\"");
    let (manifest, problems) = read(&text, true);
    assert!(manifest.is_none());
    let keys: Vec<&str> = problems.iter().map(|p| p.key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "module.name",
            "module.latency",
            "control[4].default",
            "meter[0].hold",
            "meter[0].color"
        ]
    );
    for p in &problems {
        assert!(!p.found.is_empty() && !p.expected.is_empty(), "{p}");
    }
    assert_eq!(
        problems[1].to_string(),
        "error: module.toml: module.latency: found 9999; expected an integer from 0 to 4096"
    );
}

#[test]
fn an_unknown_key_is_a_warning() {
    let text = with("latency = 0", "latency = 0\nnotes = \"x\"");
    let (manifest, problems) = read(&text, true);
    assert!(manifest.is_some());
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].severity, Severity::Warning);
    assert_eq!(problems[0].key, "module.notes");
}

#[test]
fn hostile_text() {
    // Not TOML, nested without end, keys without end: an error, not a crash.
    for text in [
        "a = ".to_string(),
        format!("a = {}", "[".repeat(30_000)),
        format!("a = {}1{}", "{b = ".repeat(10_000), "}".repeat(10_000)),
        format!("{}a = 1", "a.".repeat(30_000)),
        "a = 1\na = 2".to_string(),
    ] {
        let (manifest, problems) = read(&text, true);
        assert!(manifest.is_none() && !problems.is_empty());
    }
    // Many unknown keys do not hide an error, and the list stays short.
    let noise: String = (0..5000).map(|i| format!("k{i} = 1\n")).collect();
    let (manifest, problems) = read(&format!("{noise}{EXAMPLE}"), true);
    // Warnings stop at half the list, and the last line says how many more there are.
    assert!(manifest.is_some());
    assert_eq!(problems.len(), MAX_PROBLEMS / 2 + 1);
    let last = problems.last().unwrap();
    assert_eq!((last.severity, last.key.as_str()), (Severity::Warning, "$"));
    assert_eq!(last.found, "4950 more problems");
    let (_, problems) = read(&format!("{noise}{}", with("manifest = 1", "")), true);
    assert!(problems.iter().any(|p| p.is_error() && p.key == "manifest"));
    // Errors beyond the list are counted too: 4 ports, each with a bad key and a bad label.
    let ports = "[[input]]\nkey = 1\nlabel = 1\n".repeat(4);
    let meters = "[[meter]]\n".repeat(8);
    let controls = "[[control]]\n".repeat(64);
    let text = format!("{ports}{meters}{controls}");
    let (_, problems) = read(&text, false);
    assert_eq!(problems.len(), MAX_PROBLEMS + 1);
    let last = problems.last().unwrap();
    assert!(
        last.is_error() && last.found.ends_with(" more problems"),
        "{last}"
    );
    // A byte order mark is not part of the file.
    accepted(&format!("\u{feff}{EXAMPLE}"), true);
}
