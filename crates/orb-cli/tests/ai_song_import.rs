//! The AI song format's import (task-228, docs/ai_song_format.md): the example songs import to
//! an `.rbs` that crates/rbs reads back and orb renders, every error kind has its test (with the
//! JSON path and what was found), every check the schema cannot make is an import error, the
//! warnings do not stop the import, and `orb song import` / `orb song check` work end to end.
//! None of it needs the original's files.

mod common;

use std::path::Path;

use orb_cli::ai_song::{Problem, Report, Severity, import_text, import_value};
use orb_cli::mods::ModOpts;
use orb_cli::render::Renderer;
use rbs::Song;
use serde_json::{Value, json};

#[path = "../../../tests/common/command.rs"]
mod command;
use command::test_command;
use common::root;

fn example(name: &str) -> String {
    std::fs::read_to_string(root().join("tests/ai_song").join(name)).unwrap()
}

/// A document with `format` and `version` and the members of `extra`.
fn doc(extra: Value) -> Value {
    let mut d = json!({ "format": "orb-song", "version": 1 });
    for (k, v) in extra.as_object().unwrap() {
        d[k] = v.clone();
    }
    d
}

fn has(r: &Report, sev: Severity, path: &str, found: &str) -> bool {
    r.problems
        .iter()
        .any(|p: &Problem| p.severity == sev && p.path == path && p.found.contains(found))
}

/// The document has an error at `path` whose found text contains `found`, and no song.
#[track_caller]
fn assert_error(extra: Value, path: &str, found: &str) -> Report {
    let r = import_value(&doc(extra));
    assert!(
        has(&r, Severity::Error, path, found),
        "no error at {path} with {found:?}: {:#?}",
        r.problems
    );
    assert!(r.song.is_none());
    assert!(r.problems.iter().all(|p| !p.expected.is_empty()));
    r
}

#[track_caller]
fn assert_warning(extra: Value, path: &str, found: &str) -> Report {
    let r = import_value(&doc(extra));
    assert!(
        has(&r, Severity::Warning, path, found),
        "no warning at {path} with {found:?}: {:#?}",
        r.problems
    );
    assert!(r.song.is_some(), "{:#?}", r.problems);
    r
}

#[track_caller]
fn song_of(extra: Value) -> Song {
    let r = import_value(&doc(extra));
    assert!(!r.has_errors(), "{:#?}", r.problems);
    r.song.unwrap()
}

fn steps303(song: &Song, pat: usize) -> Vec<(u8, u8, u8, u8, u8, u8)> {
    song.tb303[0].patterns[pat]
        .steps
        .iter()
        .map(|s| (s.note, s.slide, s.accent, s.up, s.down, s.rest))
        .collect()
}

fn zeros_b64(n: usize) -> String {
    let mut s = "A".repeat(n / 3 * 4);
    s.push_str(match n % 3 {
        1 => "AA==",
        2 => "AAA=",
        _ => "",
    });
    s
}

// ------------------------------------------------------------------ the examples

#[test]
fn the_examples_import_read_back_and_render() {
    for name in ["acid_loop.orb.json", "song_32_bars.orb.json"] {
        let r = import_text(&example(name));
        assert!(!r.has_errors(), "{name}: {:#?}", r.problems);
        let song = r.song.unwrap();
        let bytes = song.write().unwrap();
        let back = Song::parse(&bytes).unwrap();
        assert_eq!(back.glob.tempo, song.glob.tempo, "{name}");
        assert_eq!(back.tb303[0].patterns, song.tb303[0].patterns, "{name}");
        assert_eq!(back.tr909.patterns, song.tr909.patterns, "{name}");
        assert_eq!(back.mixer.channels, song.mixer.channels, "{name}");
        assert_eq!(back.tracks, song.tracks, "{name}");
        // a window of the song, to keep the debug build quick
        let mut d: Value = serde_json::from_str(&example(name)).unwrap();
        d["mode"] = json!("song");
        d["loop"] = json!({ "on": true, "start": 5, "length": 2 });
        let song = import_value(&d).song.unwrap();
        // every event passes the exe's track checks (sub_42FCE5, sub_42FD00, sub_42FD60)
        for (t, track) in song.tracks.iter().enumerate() {
            for e in &track.events {
                let (lo, hi) = orb_engine::load::control_range(t as u8, e.ctrl)
                    .unwrap_or_else(|| panic!("{name}: track {t} controller {}", e.ctrl));
                assert!((lo..=hi).contains(&e.value), "{name}: track {t} {e:?}");
                assert!(e.pos * 24 <= 767_231, "{name}: {e:?}");
            }
        }
        let engine_song = orb_engine::load::convert(&song).unwrap();
        let pcm = Renderer::new(ModOpts::default())
            .render(name, &engine_song, 0)
            .unwrap();
        assert!(!pcm.is_empty());
        assert!(pcm.iter().any(|&s| s != 0), "{name} renders silence");
    }
}

#[test]
fn the_example_values_are_in_the_song() {
    let song = import_text(&example("acid_loop.orb.json")).song.unwrap();
    assert_eq!(song.glob.tempo, 128_000);
    assert_eq!(song.glob.song_mode, 0);
    assert_eq!(song.usri.window_title, "Acid Loop");
    assert!(
        song.usri.text.contains('\r'),
        "a line break is stored as 0x0D"
    );
    let p = steps303(&song, 0);
    assert_eq!(p[0], (0, 0, 1, 0, 0, 0), "C2 acc");
    assert_eq!(p[2], (12, 1, 0, 0, 0, 0), "C3 slide");
    assert_eq!(p[4], (3, 0, 0, 0, 0, 0), "D#2");
    assert_eq!(p[5], (0, 0, 0, 0, 0, 1), "a rest");
    assert_eq!(song.tb303[0].params, [1, 0, 64, 42, 105, 72, 55, 90, 0]);
    assert_eq!(song.tr909.patterns[0].steps[0][1], 1, "BD on step 1");
    assert_eq!(
        song.tr909.patterns[0].steps[0][0], 2,
        "the 909's accent byte is 2"
    );
    // every automatable controller has a position-0 event, in descending order
    let counts: Vec<usize> = song.tracks.iter().map(|t| t.events.len()).collect();
    assert_eq!(counts, [18, 9, 9, 29, 30, 5, 3, 7, 3]);
    for t in &song.tracks {
        assert!(t.events.windows(2).all(|w| w[0].ctrl > w[1].ctrl));
    }
}

#[test]
fn the_song_example_has_its_arrangement_and_ramp_events() {
    let song = import_text(&example("song_32_bars.orb.json")).song.unwrap();
    let ev = |t: usize, pos: u32, ctrl: u8| {
        song.tracks[t]
            .events
            .iter()
            .find(|e| e.pos == pos && e.ctrl == ctrl)
            .map(|e| e.value)
    };
    assert_eq!(ev(1, 4 * 32, 0), Some(1), "303 #1 on at bar 5");
    assert_eq!(ev(1, 16 * 32, 1), Some(1), "pattern A2 at bar 17");
    assert_eq!(ev(1, 28 * 32, 0), Some(0), "303 #1 off at bar 29");
    assert_eq!(ev(3, 15 * 32, 1), Some(1), "808 A2 at bar 16");
    assert_eq!(ev(0, 16 * 32, 2), Some(3), "the PCF on the 808 at bar 17");
    assert_eq!(ev(1, 4 * 32, 3), Some(30), "the cutoff ramp starts at 30");
    assert_eq!(ev(1, 12 * 32, 3), Some(110), "and reaches 110 at bar 13");
    let cutoff = song.tracks[1].events.iter().filter(|e| e.ctrl == 3).count();
    assert!(cutoff > 100, "{cutoff} cutoff events: the ramp is expanded");
    // the tracks are in position order
    for t in &song.tracks {
        assert!(t.events.windows(2).all(|w| w[0].pos <= w[1].pos));
    }
}

/// The 32-bar example in song mode plays, bar by bar, the patterns its arrangement selects
/// (task-230). The engine runs the whole song as the export does (load, locate to the loop
/// start, play), and in the middle of every bar each machine's selected pattern (the one its
/// step function latched at the bar line, 0x100253A0 and its 808/909 counterparts) is read;
/// every bar renders sound, and the 303 #1 only while its arrangement has it on.
#[test]
fn the_32_bar_arrangement_plays_the_right_pattern_each_bar() {
    use orb_engine::frame::{Activation, Devices, Engine};
    let song = import_text(&example("song_32_bars.orb.json")).song.unwrap();
    let es = orb_engine::load::convert(&song).unwrap();
    let mut r = Renderer::new(ModOpts::default());
    let samples = r.samples("song_32_bars", &es).unwrap();
    let mut e = Engine::new(r.tables.clone(), Devices::implemented(samples));
    e.load(&es).unwrap();
    e.activate(Activation::ReplacesCurrent {
        current_playing: false,
    });
    e.stop();
    e.render(&mut [], 0);
    e.locate(0);
    e.play();
    e.render(&mut [], 0);
    let mut seen: Vec<Option<[u8; 4]>> = vec![None; 32];
    let mut sound = [0u64; 32];
    let mut buf = vec![0i16; 2 * 256];
    while seen.iter().any(Option::is_none) {
        let tick = e.frame.seq.tick_pos();
        let bar = (tick / 768) as usize;
        assert!(bar < 32, "the loop of 32 bars wraps");
        if tick % 768 >= 384 && seen[bar].is_none() {
            let d = &e.frame.devices.channels;
            seen[bar] = Some(std::array::from_fn(|m| d[m].playing_pattern().unwrap()));
        }
        e.render(&mut buf, 256);
        sound[bar] += buf.iter().map(|s| s.unsigned_abs() as u64).sum::<u64>();
    }
    // A1 = 0, A2 = 1, B1 = 8 (bank * 8 + number - 1)
    let want = |bar: usize| -> [u8; 4] {
        let tb1 = u8::from((17..=24).contains(&bar));
        let tr808 = u8::from(bar == 16 || bar == 24);
        let tr909 = u8::from((17..=30).contains(&bar));
        [tb1, 8, tr808, tr909]
    };
    for (i, got) in seen.iter().enumerate() {
        assert_eq!(got.unwrap(), want(i + 1), "bar {}", i + 1);
        assert!(sound[i] > 0, "bar {} is silent", i + 1);
    }
    // the 303 #1 (on from bar 5 to 28) sounds: a render without its channel differs there only
    let mut quiet = song.clone();
    quiet.tracks[1]
        .events
        .retain(|ev| !(ev.ctrl == 0 && ev.pos > 0));
    let a = r.render("a", &es, 0).unwrap();
    let b = r
        .render("b", &orb_engine::load::convert(&quiet).unwrap(), 0)
        .unwrap();
    // the loop is the 32 bars; the first difference is at the start of bar 5 (within a block)
    let frames_per_bar = a.len() as f64 / 2.0 / 32.0;
    let first = a.iter().zip(&b).position(|(x, y)| x != y).unwrap() / 2;
    let at = first as f64 / frames_per_bar;
    assert!(
        (at - 4.0).abs() < 0.01,
        "the 303 #1 starts at bar {}",
        at + 1.0
    );
}

// ------------------------------------------------------------------ ramps and positions

#[test]
fn the_ramp_of_the_specification_expands_as_documented() {
    let song = song_of(json!({
        "mode": "song",
        "automation": { "tb303_1.cutoff": [
            { "at": "1.1.1", "value": 40, "ramp": true },
            { "at": "9.1.1", "value": 120 } ] }
    }));
    let ev: Vec<(u32, u8)> = song.tracks[1]
        .events
        .iter()
        .filter(|e| e.ctrl == 3)
        .map(|e| (e.pos, e.value))
        .collect();
    assert_eq!(ev[0], (0, 40));
    assert_eq!(ev[1], (2, 41), "R(80*2, 256) = 1");
    assert_eq!(ev[2], (5, 42));
    assert_eq!(ev.last(), Some(&(256, 120)));
    let between = ev.iter().filter(|(p, _)| *p > 0 && *p < 256).count();
    assert_eq!(between, 80, "one event for every step of the rounded value");
    assert!(ev.windows(2).all(|w| w[0].0 < w[1].0 && w[0].1 <= w[1].1));
}

#[test]
fn a_falling_ramp_rounds_half_away_from_zero() {
    // 10 -> 7 over 8 32nd notes: -3 * p / 8: p=1 -0.375 -> 0, p=2 -0.75 -> -1, p=3 -1.125 -> -1,
    // p=4 -1.5 -> -2 (away from zero), p=5 -1.875 -> -2, p=6 -2.25 -> -2, p=7 -2.625 -> -3
    let song = song_of(json!({
        "automation": { "tb303_1.reso": [
            { "at": "1.1.1", "value": 10, "ramp": true },
            { "at": "1.2.1", "value": 7 } ] }
    }));
    let ev: Vec<(u32, u8)> = song.tracks[1]
        .events
        .iter()
        .filter(|e| e.ctrl == 4)
        .map(|e| (e.pos, e.value))
        .collect();
    assert_eq!(ev, [(0, 10), (2, 9), (4, 8), (7, 7), (8, 7)]);
}

#[test]
fn a_point_at_1_1_1_replaces_the_static_value_at_position_0() {
    let song = song_of(json!({
        "tb303_1": { "cutoff": 20 },
        "automation": { "tb303_1.cutoff": [ { "at": "1", "value": 99 } ] },
        "arrangement": { "tr909": [ { "at": "1", "pattern": "B2" } ] }
    }));
    let at0 = |t: usize, ctrl: u8| {
        let v: Vec<_> = song.tracks[t]
            .events
            .iter()
            .filter(|e| e.pos == 0 && e.ctrl == ctrl)
            .collect();
        assert_eq!(v.len(), 1);
        v[0].value
    };
    assert_eq!(at0(1, 3), 99);
    assert_eq!(
        song.tb303[0].params[3], 20,
        "the static value stays what pattern mode plays"
    );
    assert_eq!(at0(4, 1), 9, "B2 = 8 + 2 - 1");
    assert_eq!(song.tr909.params[1], 0);
}

#[test]
fn the_last_position_is_999_4_4_2() {
    let song = song_of(json!({
        "automation": { "tb303_1.cutoff": [ { "at": "999.4.4.2", "value": 1 } ] }
    }));
    let e = song.tracks[1].events.last().unwrap();
    assert_eq!((e.pos, e.ctrl), (31967, 3));
}

#[test]
fn rests_ties_flats_and_shortcuts() {
    let song = song_of(json!({
        "tb303_1": { "patterns": { "A1": { "steps": [
            "G2 acc", "tie", "tie slide", "-", "Db2", "G1", "D#3 slide", "- G2 slide" ] } } }
    }));
    let p = steps303(&song, 0);
    assert_eq!(song.tb303[0].patterns[0].length, 8);
    assert_eq!(p[0], (7, 1, 1, 0, 0, 0), "the step before a tie slides");
    assert_eq!(
        p[1],
        (7, 1, 1, 0, 0, 0),
        "a tie keeps pitch and accent, a tie before a tie slides"
    );
    assert_eq!(p[2], (7, 1, 1, 0, 0, 0), "tie slide");
    assert_eq!(p[3], (0, 0, 0, 0, 0, 1));
    assert_eq!(p[4], (1, 0, 0, 0, 0, 0), "Db2 = C#2");
    assert_eq!(p[5], (7, 0, 0, 0, 1, 0), "G1 = G2 down");
    assert_eq!(p[6], (3, 1, 0, 1, 0, 0), "D#3 = D#2 up");
    assert_eq!(p[7], (7, 1, 0, 0, 0, 1), "a rest with a key and slide");
    assert_eq!(
        steps303(&song, 5)[0],
        (0, 0, 0, 0, 0, 1),
        "an unset pattern is a rest"
    );
}

#[test]
fn drum_characters_map_to_the_rbs_bytes() {
    let song = song_of(json!({
        "tr909": { "patterns": { "A1": { "rows": {
            "BD": "x.X.f.F.", "ACC": "x.X.....", "OH": "x......." } } } },
        "tr808": { "patterns": { "A2": { "length": 4, "rows": { "CH": "x.x.x.x.x.x.x.x.",
            "ACC": "x..............." } } } }
    }));
    let s9 = &song.tr909.patterns[0];
    let bd: Vec<u8> = s9.steps[..8].iter().map(|s| s[1]).collect();
    assert_eq!(bd, [1, 0, 2, 0, 3, 0, 4, 0]);
    let acc: Vec<u8> = s9.steps[..4].iter().map(|s| s[0]).collect();
    assert_eq!(acc, [2, 0, 2, 0]);
    assert_eq!(s9.length, 8, "no length: the length of the rows");
    assert_eq!(s9.steps[0][9], 1, "OH is column 9 of the 909");
    let s8 = &song.tr808.patterns[1];
    assert_eq!(
        (s8.length, s8.steps[0][11], s8.steps[0][0], s8.steps[15][11]),
        (4, 1, 1, 0)
    );
}

#[test]
fn the_text_the_selectors_and_the_globals_are_written() {
    let song = song_of(json!({
        "info": { "title": "T", "text": "a\nb", "web_page": "w", "show_on_open": true,
            "copyright": "(c)" },
        "mod": "Other", "mode": "song", "tempo": 120.5, "shuffle": 99, "vintage": true,
        "loop": { "on": true, "start": 3, "length": 4 },
        "tr808": { "lt_lc": "LT", "mt_mc": "MC", "rs_cl": "RS", "cp_ma": "CP", "ht_hc": "HT",
            "pattern": "D8" },
        "delay": { "mode": "triplet", "steps": 5 }, "pcf": { "mode": "bp", "wave": 7 },
        "mixer": { "master": 80, "comp": "tr808", "pcf": "tb303_2",
            "tr909": { "on": false, "level": 1, "pan": 2, "delay_send": 3, "dist": true } }
    }));
    assert_eq!(song.usri.text, "a\rb");
    assert_eq!(
        (song.usri.web_page.as_str(), song.usri.show_on_open),
        ("w", 1)
    );
    assert_eq!(song.head.copyright, "(c)");
    assert_eq!(song.glob.mod_name, "Other");
    assert_eq!(
        (
            song.glob.song_mode,
            song.glob.tempo,
            song.glob.shuffle,
            song.glob.vintage
        ),
        (1, 120_500, 99, 1)
    );
    assert_eq!(
        (song.glob.loop_on, song.glob.loop_start, song.glob.loop_end),
        (1, 1536, 4608)
    );
    assert_eq!(song.tr808.params[11], 1);
    assert_eq!(song.tr808.params[14], 0);
    assert_eq!(
        &song.tr808.params[17..22],
        &[1, 100, 1, 100, 1][..],
        "HT, RS level, RS, CP level, CP"
    );
    assert_eq!(song.tr808.params[1], 31);
    assert_eq!(&song.delay.values[..], &[1, 5, 0, 80, 64]);
    assert_eq!(&song.pcf.values[..], &[1, 70, 64, 40, 7, 90, 0]);
    assert_eq!(
        (song.mixer.master, song.mixer.comp_id, song.mixer.pcf_id),
        (80, 4, 2)
    );
    let c = song.mixer.channels[3];
    assert_eq!(
        (c.enabled, c.level, c.pan, c.delay_send, c.dist),
        (0, 1, 2, 3, 1)
    );
    let d = Song::empty();
    let _ = d;
}

#[test]
fn a_new_song_is_the_default_song() {
    let song = song_of(json!({}));
    assert_eq!(song.glob.tempo, 140_000);
    assert_eq!(
        (song.glob.loop_start, song.glob.loop_end, song.glob.shuffle),
        (0, 768, 64)
    );
    assert_eq!(song.glob.mod_name, "Standard ReBirth");
    assert_eq!(song.mixer.master, 100);
    assert_eq!(song.mixer.channels[0].level, 100);
    assert_eq!(song.tr909.params[2], 32);
    let counts: Vec<usize> = song.tracks.iter().map(|t| t.events.len()).collect();
    assert_eq!(counts, [18, 9, 9, 29, 30, 5, 3, 7, 3]);
}

/// The field tables of the import hold the schema's defaults.
#[test]
fn the_import_defaults_are_the_schemas() {
    use orb_cli::ai_song::tables::{Kind, SECS};
    let s: Value = serde_json::from_str(
        &std::fs::read_to_string(root().join("schema/ai_song.schema.json")).unwrap(),
    )
    .unwrap();
    for sec in &SECS {
        let base = match sec.name {
            "tb303_1" | "tb303_2" => "/$defs/tb303/properties".to_string(),
            "tr808" | "tr909" => format!("/$defs/{}/properties", sec.name),
            n => format!("/properties/{n}/properties"),
        };
        assert_eq!(
            sec.fields.len(),
            s.pointer(&base).unwrap().as_object().unwrap().len() - usize::from(sec.patterns)
        );
        for f in sec.fields {
            let d = s
                .pointer(&format!("{base}/{}/default", f.key))
                .unwrap_or_else(|| panic!("{} {}: no default", sec.name, f.key));
            let b = match (f.kind, d) {
                (_, Value::Bool(b)) => u8::from(*b),
                (Kind::Pattern, Value::String(t)) => {
                    (t.as_bytes()[0] - b'A') * 8 + t.as_bytes()[1] - b'1'
                }
                (Kind::Enum(names), Value::String(t)) => {
                    names.iter().position(|n| n == t).unwrap() as u8
                }
                (_, Value::Number(n)) => n.as_u64().unwrap() as u8,
                _ => panic!("{} {}", sec.name, f.key),
            };
            assert_eq!(b, f.def, "{}.{}", sec.name, f.key);
        }
    }
}

// ------------------------------------------------------------------ errors, one per kind

#[test]
fn error_value_out_of_range() {
    assert_error(
        json!({ "tb303_1": { "cutoff": 200 } }),
        "tb303_1.cutoff",
        "200",
    );
    assert_error(json!({ "delay": { "steps": 0 } }), "delay.steps", "0");
    assert_error(json!({ "shuffle": 128 }), "shuffle", "128");
    assert_error(json!({ "tempo": 19 }), "tempo", "19");
    assert_error(json!({ "tr909": { "flam": -1 } }), "tr909.flam", "-1");
}

#[test]
fn error_wrong_type_enum_and_integer() {
    assert_error(json!({ "tempo": "fast" }), "tempo", "fast");
    assert_error(
        json!({ "tb303_1": { "waveform": "triangle" } }),
        "tb303_1.waveform",
        "triangle",
    );
    assert_error(
        json!({ "tb303_1": { "cutoff": 3.5 } }),
        "tb303_1.cutoff",
        "3.5",
    );
    assert_error(json!({ "tb303_1": { "on": 1 } }), "tb303_1.on", "1");
    assert_error(json!({ "tr808": [] }), "tr808", "array");
    assert_error(
        json!({ "mixer": { "comp": "tr303" } }),
        "mixer.comp",
        "tr303",
    );
    assert_error(json!({ "tempo": 120.0004 }), "tempo", "120.0004");
}

#[test]
fn error_format_and_version() {
    assert_error(json!({ "format": "song" }), "format", "song");
    assert_error(json!({ "version": 2 }), "version", "2");
    let r = import_value(&json!({ "tempo": 120 }));
    assert!(has(&r, Severity::Error, "format", "missing"));
    assert!(has(&r, Severity::Error, "version", "missing"));
    let r = import_value(&json!([1]));
    assert!(has(&r, Severity::Error, "$", "array"));
}

#[test]
fn error_wrong_row_length() {
    let rows = |bd: &str| json!({ "tr808": { "patterns": { "A1": { "rows": { "BD": bd } } } } });
    assert_error(
        rows("x..............x."),
        "tr808.patterns.A1.rows.BD",
        "17 characters",
    );
    assert_error(rows(""), "tr808.patterns.A1.rows.BD", "0 characters");
}

#[test]
fn error_rows_of_different_lengths() {
    assert_error(
        json!({ "tr909": { "patterns": { "A1": { "rows": {
            "BD": "x...x...", "SD": "x..." } } } } }),
        "tr909.patterns.A1.rows",
        "different lengths",
    );
}

#[test]
fn error_row_count_neither_length_nor_16() {
    assert_error(
        json!({ "tr808": { "patterns": { "A1": { "length": 8, "rows": {
            "BD": "x...x......." } } } } }),
        "tr808.patterns.A1.rows.BD",
        "12 characters with length 8",
    );
    // length 8 with rows of 16 is fine; with a length, rows still match each other
    song_of(json!({ "tr808": { "patterns": { "A1": { "length": 8,
        "rows": { "BD": "x...x...x...x...", "SD": "x...x...x...x..." } } } } }));
    assert_error(
        json!({ "tr808": { "patterns": { "A1": { "length": 8, "rows": {
            "BD": "x...x...x...x...", "SD": "x...x..." } } } } }),
        "tr808.patterns.A1.rows",
        "different lengths",
    );
}

#[test]
fn error_step_count_neither_length_nor_16() {
    assert_error(
        json!({ "tb303_1": { "patterns": { "A1": { "length": 8,
            "steps": ["C2", "C2", "C2", "C2", "C2", "C2", "C2", "C2", "C2", "C2"] } } } }),
        "tb303_1.patterns.A1",
        "10 steps with length 8",
    );
    assert_error(
        json!({ "tb303_1": { "patterns": { "A1": { "steps": [] } } } }),
        "tb303_1.patterns.A1.steps",
        "0 steps",
    );
    assert_error(
        json!({ "tb303_1": { "patterns": { "A1": { "length": 17 } } } }),
        "tb303_1.patterns.A1.length",
        "17",
    );
}

#[test]
fn patterns_in_an_effect_section_are_ignored() {
    let r = assert_warning(
        json!({ "delay": { "patterns": { "A1": { "rows": { "BD": "x..." } } } } }),
        "delay.patterns",
        "unknown key",
    );
    let plain = song_of(json!({ "delay": {} }));
    assert_eq!(r.song.unwrap().tr808.patterns, plain.tr808.patterns);
}

#[test]
fn error_unknown_pattern() {
    assert_error(
        json!({ "arrangement": { "tr808": [ { "at": "1", "pattern": "E1" } ] } }),
        "arrangement.tr808[0].pattern",
        "E1",
    );
    assert_error(
        json!({ "tr909": { "pattern": "A9" } }),
        "tr909.pattern",
        "A9",
    );
    assert_error(
        json!({ "tb303_2": { "patterns": { "E1": { "steps": ["C2"] } } } }),
        "tb303_2.patterns.E1",
        "E1",
    );
}

#[test]
fn error_unknown_knob_is_an_unknown_target() {
    let r = assert_error(
        json!({ "automation": { "tb303_1.cutof": [ { "at": "1", "value": 3 } ] } }),
        "automation[\"tb303_1.cutof\"]",
        "unknown target",
    );
    assert_eq!(r.errors(), 1);
    assert_error(
        json!({ "automation": { "tr808.on": [ { "at": "1", "value": true } ] } }),
        "automation[\"tr808.on\"]",
        "unknown target",
    );
    assert_error(
        json!({ "automation": { "mixer.master": [ { "at": "1", "value": 3 } ] } }),
        "automation[\"mixer.master\"]",
        "unknown target",
    );
}

#[test]
fn error_bad_notes_and_words() {
    let step = |s: &str| json!({ "tb303_1": { "patterns": { "A1": { "steps": [s] } } } });
    let at = "tb303_1.patterns.A1.steps[0]";
    assert_error(step("H2"), at, "H2");
    assert_error(step("C5"), at, "C5");
    assert_error(step("C2 loud"), at, "loud");
    assert_error(step(""), at, "no word");
    assert_error(step("C2 acc C3"), at, "note after the first word");
    assert_error(step("tie loud"), at, "tie followed by loud");
}

#[test]
fn error_repeated_word_in_a_step() {
    let r = assert_error(
        json!({ "tb303_1": { "patterns": { "A1": { "steps": ["C2", "C2 acc acc"] } } } }),
        "tb303_1.patterns.A1.steps[1]",
        "\"acc\" twice",
    );
    assert!(r.problems[0].found.contains("step 2"));
}

#[test]
fn error_shortcut_with_up_or_down() {
    assert_error(
        json!({ "tb303_1": { "patterns": { "A1": { "steps": ["G1 up"] } } } }),
        "tb303_1.patterns.A1.steps[0]",
        "G1 up",
    );
}

#[test]
fn error_tie_on_step_1_and_after_a_rest() {
    assert_error(
        json!({ "tb303_1": { "patterns": { "A1": { "steps": ["tie", "C2"] } } } }),
        "tb303_1.patterns.A1.steps[0]",
        "step 1",
    );
    assert_error(
        json!({ "tb303_1": { "patterns": { "A1": { "steps": ["C2", "-", "tie"] } } } }),
        "tb303_1.patterns.A1.steps[2]",
        "after a rest",
    );
}

#[test]
fn error_drum_character_the_row_does_not_allow() {
    let r = |m: &str, row: &str, s: &str| {
        let pat = json!({ "rows": { row: s } });
        json!({ m: { "patterns": { "A1": pat } } })
    };
    assert_error(
        r("tr808", "BD", "x.f."),
        "tr808.patterns.A1.rows.BD",
        "'f' at step 3",
    );
    assert_error(
        r("tr808", "BD", "x.X."),
        "tr808.patterns.A1.rows.BD",
        "'X' at step 3",
    );
    assert_error(
        r("tr909", "ACC", "x.F."),
        "tr909.patterns.A1.rows.ACC",
        "'F' at step 3",
    );
    assert_error(
        r("tr909", "BD", "x.?."),
        "tr909.patterns.A1.rows.BD",
        "'?' at step 3",
    );
}

#[test]
fn error_bad_position() {
    let pt = |at: &str| json!({ "automation": { "tb303_1.cutoff": [ { "at": at, "value": 1 } ] } });
    let p = "automation[\"tb303_1.cutoff\"][0].at";
    assert_error(pt("0.1.1"), p, "0.1.1");
    assert_error(pt("5.5"), p, "5.5");
    assert_error(pt("abc"), p, "abc");
    assert_error(pt("1000"), p, "1000");
    assert_error(pt("4.4.4.3"), p, "4.4.4.3");
    assert_error(pt("01"), p, "01");
}

#[test]
fn error_arrangement_entry_off_a_bar_start_or_empty() {
    assert_error(
        json!({ "arrangement": { "tr909": [ { "at": "5.2", "on": true } ] } }),
        "arrangement.tr909[0].at",
        "not the start of a bar",
    );
    assert_error(
        json!({ "arrangement": { "tr909": [ { "at": "5" } ] } }),
        "arrangement.tr909[0]",
        "neither pattern nor on",
    );
    assert_error(
        json!({ "arrangement": { "tr909": [ { "on": true } ] } }),
        "arrangement.tr909[0].at",
        "missing",
    );
}

#[test]
fn error_malformed_json() {
    let r = import_text("{\n  \"format\": \"orb-song\",\n  \"version\": 1,\n}\n");
    assert!(r.song.is_none());
    assert_eq!(r.problems.len(), 1);
    let p = &r.problems[0];
    assert_eq!((p.severity, p.path.as_str()), (Severity::Error, "$"));
    assert!(
        p.found.contains("trailing comma at line 4, column 1"),
        "{}",
        p.found
    );
    // inside a fenced block, the line is that of the text
    let r = import_text("Here is the song.\n```json\n{\n  \"format\": 1,\n}\n```\nEnjoy!");
    assert!(
        r.problems[0]
            .found
            .contains("trailing comma at line 5, column 1"),
        "{}",
        r.problems[0].found
    );
    let r = import_text("no song here");
    assert!(has(&r, Severity::Error, "$", "no JSON"));
    let r = import_text("{\"format\": }");
    assert!(has(&r, Severity::Error, "$", "line 1, column"));
}

#[test]
fn a_fenced_or_wrapped_answer_imports() {
    let d = example("acid_loop.orb.json");
    for text in [
        format!("Here is your song:\n\n```json\n{d}\n```\n\nHope you like it {{really}}."),
        format!("```\n{d}\n```"),
        format!("Sure! {d}\nThat is all."),
        format!("\u{feff}{d}"),
    ] {
        let r = import_text(&text);
        assert!(!r.has_errors(), "{:#?}", r.problems);
        assert_eq!(r.song.unwrap().glob.tempo, 128_000);
    }
}

#[test]
fn error_two_entries_at_one_position() {
    assert_error(
        json!({ "arrangement": { "tr808": [
            { "at": "5", "on": true }, { "at": "5.1.1.1", "pattern": "A1" } ] } }),
        "arrangement.tr808[1].at",
        "same position",
    );
}

#[test]
fn error_two_points_at_one_position() {
    assert_error(
        json!({ "automation": { "delay.feedback": [
            { "at": "5.1.1", "value": 1 }, { "at": "5.1.1.1", "value": 2 } ] } }),
        "automation[\"delay.feedback\"][1].at",
        "same position",
    );
}

#[test]
fn error_entries_out_of_time_order() {
    assert_error(
        json!({ "arrangement": { "tb303_1": [
            { "at": "9", "on": true }, { "at": "5", "on": false } ] } }),
        "arrangement.tb303_1[1].at",
        "before the one above",
    );
}

#[test]
fn error_points_out_of_time_order() {
    assert_error(
        json!({ "automation": { "pcf.freq": [
            { "at": "9", "value": 1 }, { "at": "8.4.4.2", "value": 2 } ] } }),
        "automation[\"pcf.freq\"][1].at",
        "before the one above",
    );
}

#[test]
fn error_ramp_on_the_last_point() {
    assert_error(
        json!({ "automation": { "pcf.freq": [
            { "at": "1", "value": 1 }, { "at": "9", "value": 2, "ramp": true } ] } }),
        "automation[\"pcf.freq\"][1].ramp",
        "last point",
    );
}

#[test]
fn error_ramp_on_a_non_numeric_target() {
    assert_error(
        json!({ "automation": { "mixer.pcf": [
            { "at": "1", "value": "off", "ramp": true }, { "at": "9", "value": "tr808" } ] } }),
        "automation[\"mixer.pcf\"][0].ramp",
        "switch or a choice",
    );
}

#[test]
fn error_loop_beyond_bar_999() {
    assert_error(
        json!({ "loop": { "start": 990, "length": 11 } }),
        "loop",
        "end at bar 1000",
    );
    song_of(json!({ "loop": { "start": 990, "length": 10 } }));
    assert_error(json!({ "loop": { "length": 0 } }), "loop.length", "0");
}

#[test]
fn error_info_text_over_400_bytes_a_line_break_counting_2() {
    let t = |breaks: usize, rest: usize| "\n".repeat(breaks) + &"a".repeat(rest);
    song_of(json!({ "info": { "text": t(200, 0) } }));
    song_of(json!({ "info": { "text": t(0, 400) } }));
    assert_error(
        json!({ "info": { "text": t(201, 0) } }),
        "info.text",
        "402 bytes",
    );
    assert_error(
        json!({ "info": { "text": t(1, 399) } }),
        "info.text",
        "401 bytes",
    );
    // a CR LF is one line break
    song_of(json!({ "info": { "text": "a\r\n".repeat(132) + &"b".repeat(2) } }));
}

#[test]
fn error_text_too_long() {
    assert_error(
        json!({ "info": { "title": "t".repeat(41) } }),
        "info.title",
        "41 characters",
    );
    assert_error(
        json!({ "info": { "web_page": "w".repeat(101) } }),
        "info.web_page",
        "101",
    );
    assert_error(
        json!({ "info": { "copyright": "c".repeat(129) } }),
        "info.copyright",
        "129",
    );
    assert_error(json!({ "mod": "m".repeat(65) }), "mod", "65");
    assert_error(json!({ "mod": "" }), "mod", "empty");
}

#[test]
fn error_character_outside_latin_1() {
    let r = assert_error(
        json!({ "info": { "title": "Caf\u{e9} \u{20ac}" } }),
        "info.title",
        "U+20AC",
    );
    assert!(r.problems[0].found.contains("position 6"));
    song_of(json!({ "info": { "title": "Caf\u{e9} \u{ff}" } }));
}

#[test]
fn error_preserve_member_size_and_base64() {
    assert_error(
        json!({ "preserve": { "head": zeros_b64(255) } }),
        "preserve.head",
        "255 bytes",
    );
    assert_error(
        json!({ "preserve": { "mixr": "AAA" } }),
        "preserve.mixr",
        "not valid base64",
    );
    assert_error(
        json!({ "preserve": { "dely": "AA!A" } }),
        "preserve.dely",
        "not valid base64",
    );
    assert_error(
        json!({ "preserve": { "tracks": { "mixer": "AA==" } } }),
        "preserve.tracks.mixer",
        "1 bytes",
    );
    assert_error(
        json!({ "preserve": { "unknown": [ { "index": 1, "tag": "ABC", "body": "AAAA" } ] } }),
        "preserve.unknown[0].tag",
        "ABC",
    );
    // the right sizes pass; bytes that are no song (a HEAD of zeros has no version) are a
    // warning, and the song is what the values build (task-229: tests/ai_song_export.rs)
    let r = assert_warning(
        json!({ "preserve": { "head": zeros_b64(256), "tr909": zeros_b64(6239),
            "tracks": { "comp": zeros_b64(4) },
            "unknown": [ { "index": 3, "tag": "ABCD", "body": "AAAA" } ] } }),
        "preserve",
        "the preserved bytes",
    );
    assert_eq!(r.errors(), 0);
    assert!(r.song.is_some());
}

#[test]
fn every_problem_is_reported_at_once() {
    let r = import_value(&doc(json!({
        "tempo": 900,
        "tb303_1": { "cutoff": 200, "patterns": { "A1": { "steps": ["C2 acc acc", "tie x"] } } },
        "tr808": { "patterns": { "A1": { "rows": { "BD": "x.f." } } } },
        "arrangement": { "tr909": [ { "at": "1.2" } ] },
        "automation": { "nope": [] }
    })));
    let errors: Vec<&str> = r
        .problems
        .iter()
        .filter(|p| p.is_error())
        .map(|p| p.path.as_str())
        .collect();
    for path in [
        "tempo",
        "tb303_1.cutoff",
        "tb303_1.patterns.A1.steps[0]",
        "tb303_1.patterns.A1.steps[1]",
        "tr808.patterns.A1.rows.BD",
        "arrangement.tr909[0].at",
        "arrangement.tr909[0]",
        "automation[\"nope\"]",
    ] {
        assert!(errors.contains(&path), "{path} missing from {errors:?}");
    }
}

// ------------------------------------------------------------------ warnings

#[test]
fn warning_unknown_key_is_ignored() {
    assert_warning(
        json!({ "tb303_1": { "cutof": 3 } }),
        "tb303_1.cutof",
        "unknown key",
    );
    assert_warning(json!({ "colour": 1 }), "colour", "unknown key");
    assert_warning(
        json!({ "tr808": { "patterns": { "A1": { "rows": { "HH": "x" } } } } }),
        "tr808.patterns.A1.rows.HH",
        "unknown key",
    );
    let r = import_value(&doc(json!({ "$schema": "x" })));
    assert!(r.problems.is_empty());
}

#[test]
fn warning_empty_selected_or_arranged_pattern() {
    assert_warning(
        json!({ "tr909": { "pattern": "C3" } }),
        "tr909.pattern",
        "C3 is empty",
    );
    assert_warning(
        json!({ "arrangement": { "tr909": [ { "at": "1", "pattern": "B1" } ] } }),
        "arrangement.tr909[0].pattern",
        "B1 is empty",
    );
}

#[test]
fn warning_pattern_change_while_off_with_nothing_switching_it_on() {
    let pats = json!({ "A1": { "steps": ["C2"] }, "A2": { "steps": ["C3"] } });
    let r = assert_warning(
        json!({ "mode": "song", "tb303_1": { "on": false, "patterns": pats },
            "arrangement": { "tb303_1": [ { "at": "2", "pattern": "A2" } ] } }),
        "arrangement.tb303_1[0].pattern",
        "while the machine is off",
    );
    assert_eq!(r.warnings(), 1);
    let r = import_value(&doc(json!({
        "mode": "song", "tb303_1": { "on": false, "patterns": pats },
        "arrangement": { "tb303_1": [ { "at": "2", "pattern": "A2" }, { "at": "3", "on": true } ] }
    })));
    assert_eq!(r.warnings(), 0, "{:#?}", r.problems);
}

#[test]
fn warning_effect_on_but_reached_by_nothing() {
    assert_warning(
        json!({ "delay": { "feedback": 90 } }),
        "delay",
        "nothing reaches it",
    );
    assert_warning(
        json!({ "pcf": { "freq": 90 } }),
        "pcf",
        "nothing reaches it",
    );
    assert_warning(
        json!({ "dist": { "amount": 90 } }),
        "dist",
        "nothing reaches it",
    );
    assert_warning(
        json!({ "comp": { "ratio": 90 } }),
        "comp",
        "nothing reaches it",
    );
    let r = import_value(&doc(json!({
        "delay": { "feedback": 90 }, "pcf": {}, "dist": { "on": false },
        "mixer": { "tb303_1": { "delay_send": 10 }, "pcf": "tr808" }
    })));
    assert_eq!(r.warnings(), 0, "{:#?}", r.problems);
}

#[test]
fn warning_arrangement_and_automation_in_a_pattern_mode_song() {
    let r = assert_warning(
        json!({ "arrangement": { "tr909": [ { "at": "2", "on": false } ] },
            "automation": { "pcf.freq": [ { "at": "2", "value": 3 } ] } }),
        "arrangement",
        "pattern-mode",
    );
    assert!(has(&r, Severity::Warning, "automation", "pattern-mode"));
    let r = import_value(&doc(json!({
        "mode": "song", "arrangement": { "tr909": [ { "at": "2", "on": false } ] } })));
    assert_eq!(r.warnings(), 0);
}

#[test]
fn warning_normalized_note_and_pcf_wave() {
    assert_warning(
        json!({ "tb303_1": { "patterns": { "A1": { "steps": ["Db2"] } } } }),
        "tb303_1.patterns.A1.steps[0]",
        "Db2",
    );
    assert_warning(json!({ "pcf": { "wave": 55 } }), "pcf.wave", "55");
    assert_warning(
        json!({ "automation": { "pcf.wave": [ { "at": "2", "value": 120 } ] } }),
        "automation[\"pcf.wave\"][0].value",
        "120",
    );
}

// ------------------------------------------------------------------ the commands

fn orb(args: &[&str]) -> std::process::Output {
    test_command(env!("CARGO_BIN_EXE_orb"))
        .args(args)
        .output()
        .unwrap()
}

fn path_str(p: &Path) -> &str {
    p.to_str().unwrap()
}

#[test]
fn song_import_writes_a_song_that_renders() {
    let dir = tempfile::tempdir().unwrap();
    let input = root().join("tests/ai_song/acid_loop.orb.json");
    let out = dir.path().join("acid.rbs");
    let r = orb(&["song", "import", path_str(&input), "-o", path_str(&out)]);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let song = Song::parse(&std::fs::read(&out).unwrap()).unwrap();
    assert_eq!(song.glob.tempo, 128_000);
    let wav = dir.path().join("acid.wav");
    let r = orb(&[
        "render",
        path_str(&out),
        "-o",
        path_str(&wav),
        "--idle-blocks",
        "0",
    ]);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    assert!(std::fs::metadata(&wav).unwrap().len() > 44);
    let r = orb(&["info", path_str(&out)]);
    assert!(String::from_utf8_lossy(&r.stdout).contains("Title: Acid Loop"));
}

#[test]
fn song_check_exits_1_on_errors_and_has_json() {
    let dir = tempfile::tempdir().unwrap();
    let bad = dir.path().join("bad.orb.json");
    std::fs::write(
        &bad,
        concat!(
            "```json\n{\"format\":\"orb-song\",\"version\":1,\"tempo\":900,",
            "\"tb303_1\":{\"cutof\":1}}\n```"
        ),
    )
    .unwrap();
    let r = orb(&["song", "check", path_str(&bad)]);
    assert_eq!(r.status.code(), Some(1));
    let out = String::from_utf8_lossy(&r.stdout);
    assert!(out.contains("error: tempo: found 900"), "{out}");
    assert!(out.contains("warning: tb303_1.cutof"), "{out}");
    assert!(out.contains("1 error(s), 2 warning(s)"), "{out}");
    let r = orb(&["song", "check", path_str(&bad), "--json"]);
    assert_eq!(r.status.code(), Some(1));
    let v: Value = serde_json::from_slice(&r.stdout).unwrap();
    assert_eq!(
        (v["ok"].clone(), v["errors"].clone(), v["warnings"].clone()),
        (json!(false), json!(1), json!(2))
    );
    assert_eq!(v["problems"][0]["severity"], "error");
    assert_eq!(v["problems"][0]["path"], "tempo");
    assert!(v["problems"][0]["found"].as_str().unwrap().contains("900"));
    assert!(
        v["problems"][0]["expected"]
            .as_str()
            .unwrap()
            .contains("20 to 500")
    );
    // an import with an error writes nothing and exits 1
    let out = dir.path().join("no.rbs");
    let r = orb(&["song", "import", path_str(&bad), "-o", path_str(&out)]);
    assert_eq!(r.status.code(), Some(1));
    assert!(!out.exists());
    // a good file passes, with --json
    let good = root().join("tests/ai_song/song_32_bars.orb.json");
    let r = orb(&["song", "check", path_str(&good), "--json"]);
    assert!(r.status.success());
    let v: Value = serde_json::from_slice(&r.stdout).unwrap();
    assert_eq!(v["ok"], true);
}
