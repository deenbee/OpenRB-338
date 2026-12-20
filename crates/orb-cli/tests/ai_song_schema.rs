//! The AI song format's JSON Schema (`schema/ai_song.schema.json`, docs/ai_song_format.md,
//! task-227): it is a valid JSON Schema 2020-12, the example songs of `tests/ai_song/` validate
//! against it and broken songs do not, every field has a description and every number a range,
//! and its defaults are the new song's: the values a fresh engine holds (the device
//! constructors' position-0 events, the globals), as orb-ui's File > New builds it.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use boon::{Compiler, SchemaIndex, Schemas};
use orb_engine::frame::{Devices, Engine, MixerParams};
use orb_engine::tables::Tables;
use serde_json::{Value, json};

const SCHEMA_ID: &str = "https://github.com/pingw33n/OpenRB-338/schema/ai_song.schema.json";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read_json(p: &Path) -> Value {
    let text = std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn schema() -> Value {
    read_json(&root().join("schema/ai_song.schema.json"))
}

/// The compiled schema. Compiling validates it against the 2020-12 metaschema (boon's built-in
/// copy) and resolves every `$ref`.
fn compiled() -> (Schemas, SchemaIndex) {
    let mut schemas = Schemas::new();
    let mut c = Compiler::new();
    c.enable_content_assertions();
    c.add_resource(SCHEMA_ID, schema()).unwrap();
    let idx = c
        .compile(SCHEMA_ID, &mut schemas)
        .unwrap_or_else(|e| panic!("the schema does not compile: {e:#}"));
    (schemas, idx)
}

fn examples() -> Vec<PathBuf> {
    let dir = root().join("tests/ai_song");
    let mut v: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.to_string_lossy().ends_with(".orb.json"))
        .collect();
    v.sort();
    v
}

#[test]
fn the_schema_is_2020_12_and_the_examples_validate() {
    assert_eq!(
        schema()["$schema"],
        "https://json-schema.org/draft/2020-12/schema"
    );
    let (schemas, idx) = compiled();
    let found = examples();
    let names: Vec<String> = found
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["acid_loop.orb.json", "song_32_bars.orb.json"]);
    for p in &found {
        let song = read_json(p);
        if let Err(e) = schemas.validate(&song, idx) {
            panic!("{}: {e:#}", p.display());
        }
    }
    // the pattern-mode loop and the song-mode song the task asks for
    let acid = read_json(&found[0]);
    assert_eq!(acid["mode"], "pattern");
    let song = read_json(&found[1]);
    assert_eq!(song["mode"], "song");
    assert_eq!(song["loop"]["length"], 32);
    assert!(song["automation"]["tb303_1.cutoff"][0]["ramp"] == true);
    let arr = &song["arrangement"]["tb303_1"];
    assert!(arr.as_array().unwrap().iter().any(|e| e["on"] == false));
    assert!(
        arr.as_array()
            .unwrap()
            .iter()
            .any(|e| e.get("pattern").is_some())
    );
}

/// Sets `pointer` (a JSON pointer, created if missing) in a copy of `base` to `v`.
fn with(base: &Value, pointer: &str, v: Value) -> Value {
    let mut out = base.clone();
    let mut cur = &mut out;
    for key in pointer.split('/').skip(1) {
        if cur.is_null() {
            *cur = json!({});
        }
        cur = match cur {
            Value::Array(a) => &mut a[key.parse::<usize>().unwrap()],
            Value::Object(o) => o.entry(key.to_string()).or_insert(Value::Null),
            _ => panic!("{pointer}: not a container"),
        };
    }
    *cur = v;
    out
}

#[test]
fn broken_songs_do_not_validate() {
    let (schemas, idx) = compiled();
    let acid = read_json(&root().join("tests/ai_song/acid_loop.orb.json"));
    let song = read_json(&root().join("tests/ai_song/song_32_bars.orb.json"));
    let bad = [
        (with(&acid, "/format", json!("rbs")), "wrong format"),
        (with(&acid, "/version", json!(2)), "wrong version"),
        (
            with(&acid, "/tb303_1/cutoff", json!(128)),
            "knob out of range",
        ),
        (
            with(&acid, "/tb303_1/cutoff", json!(40.5)),
            "knob not an integer",
        ),
        (with(&acid, "/tb303_1/cutof", json!(40)), "unknown key"),
        (with(&acid, "/tempo", json!(501)), "tempo out of range"),
        (with(&acid, "/tb303_1/pattern", json!("E1")), "pattern name"),
        (
            with(&acid, "/tb303_1/patterns/A9", json!({})),
            "pattern key",
        ),
        (
            with(&acid, "/tb303_1/patterns/A1/steps/0", json!("H2")),
            "bad note",
        ),
        (
            with(&acid, "/tb303_1/patterns/A1/steps/0", json!("C2 accent")),
            "bad word",
        ),
        (
            with(&acid, "/tb303_1/patterns/A1/steps/0", json!("C5")),
            "note out of range",
        ),
        (
            with(&acid, "/tb303_1/patterns/A1/steps/0", json!("tie acc")),
            "tie with acc",
        ),
        (
            with(&acid, "/tb303_1/patterns/A1/steps/0", json!("G1 up")),
            "shortcut with up",
        ),
        (
            with(&acid, "/tb303_1/patterns/A1/steps/0", json!("D#3 down")),
            "shortcut with down",
        ),
        (
            with(&acid, "/tb303_1/patterns/A1/steps/0", json!("- C4 up")),
            "rest shortcut with up",
        ),
        (
            with(&acid, "/tb303_1/waveform", json!("triangle")),
            "waveform",
        ),
        (
            with(&acid, "/tr909/patterns/A1/rows/BD", json!("x...o...")),
            "drum char",
        ),
        (
            with(&acid, "/tr909/patterns/A1/rows/ACC", json!("f...")),
            "909 accent flam",
        ),
        (
            with(&acid, "/tr808/patterns/A1/rows/BD", json!("f...")),
            "808 flam",
        ),
        (
            with(&acid, "/tr808/patterns/A1/rows/BD", json!("x".repeat(17))),
            "row too long",
        ),
        (
            with(&acid, "/tr808/patterns/A1/rows/XX", json!("x")),
            "unknown row",
        ),
        (with(&acid, "/tr808/lt_lc", json!("LX")), "808 switch"),
        (
            with(&acid, "/mixer/pcf", json!("master")),
            "PCF on the master",
        ),
        (with(&acid, "/loop/start", json!(0)), "loop start"),
        (
            with(&acid, "/info/title", json!("t".repeat(41))),
            "title too long",
        ),
        (
            with(&song, "/arrangement/tb303_1/0/at", json!("5.2")),
            "entry off a bar",
        ),
        (
            with(&song, "/arrangement/tb303_1/0", json!({"at": "5"})),
            "empty entry",
        ),
        (
            with(&song, "/arrangement/tb303_1/0/pattern", json!("off")),
            "off as pattern",
        ),
        (
            with(&song, "/automation/tb303_1.cutoff/0/at", json!("0.1.1")),
            "bar 0",
        ),
        (
            with(&song, "/automation/tb303_1.cutoff/0/at", json!("5.5.1")),
            "beat 5",
        ),
        (
            with(&song, "/automation/tb303_1.cutoff/0/at", json!("5.1.1.3")),
            "32nd 3",
        ),
        (
            with(&song, "/automation/tb303_1.cutoff/0/at", json!("1000")),
            "bar 1000",
        ),
        (
            with(&song, "/automation/tb303_1.pattern", json!([])),
            "pattern as target",
        ),
        (
            with(&song, "/automation/mixer.master", json!([])),
            "master as target",
        ),
        (
            with(&song, "/automation/mixer.pcf/0/ramp", json!(true)),
            "ramp on a switch",
        ),
        (
            with(&song, "/automation/mixer.pcf/0/value", json!(1)),
            "routing as a number",
        ),
        (
            with(&song, "/preserve/head", json!("not base64!")),
            "bad base64",
        ),
    ];
    for (doc, what) in &bad {
        assert!(schemas.validate(doc, idx).is_err(), "{what}: accepted");
    }
    let mut minimal = json!({"format": "orb-song"});
    assert!(
        schemas.validate(&minimal, idx).is_err(),
        "no version: accepted"
    );
    minimal["version"] = json!(1);
    assert!(schemas.validate(&minimal, idx).is_ok(), "the minimal song");
    // the forms the specification allows
    let good = [
        with(
            &acid,
            "/tb303_1/patterns/A1/steps/0",
            json!("Eb2 up acc slide"),
        ),
        with(&acid, "/tb303_1/patterns/A1/steps/0", json!("- G2 slide")),
        with(&acid, "/tb303_1/patterns/A1/steps/0", json!("C4")),
        with(&acid, "/tb303_1/patterns/A1/steps/0", json!("G1 acc slide")),
        with(&acid, "/tb303_1/patterns/A1/steps/0", json!("C3 up down")),
        with(&acid, "/tb303_1/patterns/A1/steps/0", json!("- slide")),
        with(&acid, "/tb303_1/patterns/A1/steps/0", json!("tie slide")),
        with(&song, "/automation/tb303_1.cutoff/0/at", json!("999.4.4.2")),
        with(&song, "/arrangement/tb303_1/0/at", json!("5.1.1.1")),
        with(&acid, "/pcf/wave", json!(127)),
    ];
    for doc in &good {
        if let Err(e) = schemas.validate(doc, idx) {
            panic!("refused: {e:#}");
        }
    }
}

/// Walks every subschema of `v` with its JSON pointer.
fn walk<'a>(v: &'a Value, at: String, f: &mut impl FnMut(&str, &'a Value)) {
    f(&at, v);
    match v {
        Value::Object(o) => {
            for (k, x) in o {
                walk(x, format!("{at}/{k}"), f);
            }
        }
        Value::Array(a) => {
            for (i, x) in a.iter().enumerate() {
                walk(x, format!("{at}/{i}"), f);
            }
        }
        _ => {}
    }
}

#[test]
fn every_field_has_a_description_and_every_number_a_range() {
    let s = schema();
    let mut fields = 0;
    walk(&s, String::new(), &mut |at, v| {
        let Some(o) = v.as_object() else { return };
        if at.ends_with("/properties") && !at.ends_with("/properties/properties") {
            for (k, x) in o {
                fields += 1;
                assert!(
                    x.get("description").and_then(Value::as_str).is_some(),
                    "{at}/{k}: no description"
                );
            }
        }
        if matches!(
            o.get("type").and_then(Value::as_str),
            Some("integer" | "number")
        ) {
            assert!(
                o.contains_key("minimum") && o.contains_key("maximum"),
                "{at}: no range"
            );
        }
        if let Some(e) = o.get("enum") {
            assert!(!e.as_array().unwrap().is_empty(), "{at}: empty enum");
        }
    });
    assert!(fields > 300, "{fields} fields");
}

// ----------------------------------------------------------------------- the new song's values

/// The schema node at `pointer`, with a `$ref` followed once.
fn node<'a>(s: &'a Value, pointer: &str) -> &'a Value {
    s.pointer(pointer)
        .unwrap_or_else(|| panic!("{pointer}: not in the schema"))
}

/// A static field's default as the byte the `.rbs` stores (docs/ai_song_format.md section 14).
fn default_byte(s: &Value, pointer: &str) -> u8 {
    let n = node(s, pointer);
    let d = n
        .get("default")
        .unwrap_or_else(|| panic!("{pointer}: no default"));
    match d {
        Value::Bool(b) => *b as u8,
        Value::Number(x) => x.as_u64().unwrap() as u8,
        Value::String(t) => {
            let names: &[&str] = match t.as_str() {
                "saw" | "square" => &["saw", "square"],
                "triplet" | "sixteenth" => &["triplet", "sixteenth"],
                "bp" | "lp" => &["bp", "lp"],
                // the 808 switches: 0 plays the upper label (docs/ui_spec.md section 6)
                "LC" | "LT" => &["LC", "LT"],
                "MC" | "MT" => &["MC", "MT"],
                "HC" | "HT" => &["HC", "HT"],
                "CL" | "RS" => &["CL", "RS"],
                "MA" | "CP" => &["MA", "CP"],
                _ if pointer.ends_with("/mixer/properties/comp") => {
                    &["off", "master", "tb303_1", "tb303_2", "tr808", "tr909"]
                }
                _ if pointer.ends_with("/mixer/properties/pcf") => {
                    &["off", "tb303_1", "tb303_2", "tr808", "tr909"]
                }
                _ if pointer.ends_with("/pattern") => {
                    let b = t.as_bytes();
                    return (b[0] - b'A') * 8 + (b[1] - b'1');
                }
                _ => panic!("{pointer}: {t}"),
            };
            names.iter().position(|n| n == t).unwrap() as u8
        }
        _ => panic!("{pointer}: {d}"),
    }
}

const TB303: [&str; 9] = [
    "on", "pattern", "tune", "cutoff", "reso", "envmod", "decay", "accent", "waveform",
];
const TR808: [&str; 29] = [
    "on",
    "pattern",
    "ac_level",
    "bd_level",
    "bd_tone",
    "bd_decay",
    "sd_level",
    "sd_tone",
    "sd_snappy",
    "lt_level",
    "lt_tuning",
    "lt_lc",
    "mt_level",
    "mt_tuning",
    "mt_mc",
    "ht_level",
    "ht_tuning",
    "ht_hc",
    "rs_level",
    "rs_cl",
    "cp_level",
    "cp_ma",
    "cb_level",
    "cy_level",
    "cy_tone",
    "cy_decay",
    "oh_level",
    "oh_decay",
    "ch_level",
];
const TR909: [&str; 30] = [
    "on",
    "pattern",
    "ac_level",
    "bd_level",
    "bd_tune",
    "bd_attack",
    "bd_decay",
    "sd_level",
    "sd_tune",
    "sd_tone",
    "sd_snappy",
    "lt_level",
    "lt_tune",
    "lt_decay",
    "mt_level",
    "mt_tune",
    "mt_decay",
    "ht_level",
    "ht_tune",
    "ht_decay",
    "rs_level",
    "cp_level",
    "hh_level",
    "ch_decay",
    "oh_decay",
    "cc_level",
    "cc_tune",
    "rc_level",
    "rc_tune",
    "flam",
];
const DELAY: [&str; 5] = ["on", "steps", "mode", "feedback", "pan"];
const DIST: [&str; 3] = ["on", "amount", "shape"];
const PCF: [&str; 7] = ["on", "freq", "q", "amt", "wave", "dec", "mode"];
const COMP: [&str; 3] = ["on", "ratio", "threshold"];
const CHANNELS: [&str; 4] = ["tb303_1", "tb303_2", "tr808", "tr909"];
const CHANNEL: [&str; 4] = ["level", "pan", "delay_send", "dist"];

/// The schema field of controller `ctrl` of track `t` (the RBS track numbering): its JSON
/// pointer to the static field and its automation target (None for the machines' on and
/// pattern, which the arrangement sets).
fn controller(t: usize, ctrl: u8) -> (String, Option<String>) {
    let c = ctrl as usize;
    let (section, key, def) = match t {
        0 => {
            return match c {
                1 | 2 => {
                    let k = if c == 1 { "comp" } else { "pcf" };
                    (
                        format!("/properties/mixer/properties/{k}"),
                        Some(format!("mixer.{k}")),
                    )
                }
                _ => {
                    let (ch, k) = ((c - 6) / 6, (c - 6) % 6);
                    (
                        format!("/$defs/channel/properties/{}", CHANNEL[k]),
                        Some(format!("mixer.{}.{}", CHANNELS[ch], CHANNEL[k])),
                    )
                }
            };
        }
        1 | 2 => (CHANNELS[t - 1], TB303[c], "/$defs/tb303"),
        3 => ("tr808", TR808[c], "/$defs/tr808"),
        4 => ("tr909", TR909[c], "/$defs/tr909"),
        5 => ("delay", DELAY[c], "/properties/delay"),
        6 => ("dist", DIST[c], "/properties/dist"),
        7 => ("pcf", PCF[c], "/properties/pcf"),
        _ => ("comp", COMP[c], "/properties/comp"),
    };
    let target = (!(1..=4).contains(&t) || c > 1).then(|| format!("{section}.{key}"));
    (format!("{def}/properties/{key}"), target)
}

#[test]
fn the_defaults_are_the_new_songs() {
    let s = schema();
    // a new song as orb-ui's File > New builds it (Link::load_new: Player::build_new)
    let engine = Engine::new(
        Arc::new(Tables::new()),
        Devices::implemented(Some(rbm::standard::builtin_samples())),
    );
    let seq = &engine.frame.seq;
    // every automatable controller has a position-0 event with the constructor's default
    // (docs/song_load.md 4.9); each is a static field whose default it must be
    let mut targets = Vec::new();
    let mut count = [0usize; 9];
    for (t, n) in count.iter_mut().enumerate() {
        for e in seq.events(t).iter().filter(|e| e.tick == 0) {
            let (pointer, target) = controller(t, e.ctrl);
            assert_eq!(
                default_byte(&s, &pointer),
                e.value,
                "track {t} controller {}: {pointer}",
                e.ctrl
            );
            targets.extend(target);
            *n += 1;
        }
    }
    assert_eq!(count, [18, 9, 9, 29, 30, 5, 3, 7, 3]);
    // ...and the automation targets are exactly those controllers, the machines' on and
    // pattern (the arrangement) left out
    let mut listed: Vec<String> = node(&s, "/properties/automation/properties")
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    targets.sort();
    targets.dedup();
    listed.sort();
    assert_eq!(listed, targets);
    assert_eq!(listed.len(), 105);

    // the parts no controller reaches
    let m = MixerParams::default();
    assert_eq!(
        default_byte(&s, "/properties/mixer/properties/master"),
        m.master
    );
    let ch = m.channels[0];
    assert_eq!(default_byte(&s, "/$defs/channel/properties/on"), ch.enabled);
    let g = &seq.globals;
    let num = |p: &str| node(&s, p)["default"].as_f64().unwrap();
    assert_eq!(num("/properties/tempo") * 1000.0, g.tempo as f64);
    assert_eq!(num("/properties/shuffle"), g.shuffle as f64);
    assert_eq!(default_byte(&s, "/properties/vintage"), g.vintage);
    assert_eq!(
        default_byte(&s, "/properties/loop/properties/on"),
        g.loop_on
    );
    let start = num("/properties/loop/properties/start");
    let length = num("/properties/loop/properties/length");
    assert_eq!(((start - 1.0) * 768.0) as u32, g.loop_start);
    assert_eq!(((start - 1.0 + length) * 768.0) as u32, g.loop_end);
    assert_eq!(node(&s, "/properties/mode")["default"], "pattern");
    assert_eq!(g.song_mode, 0);
    // the new song's mod (docs/ui_spec.md 18.1)
    assert_eq!(node(&s, "/properties/mod")["default"], "Standard ReBirth");
}
