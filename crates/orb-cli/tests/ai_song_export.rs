//! The AI song format's export and the corpus round trip (task-229, docs/ai_song_format.md
//! section 15): every song of the reference corpus (`tests/refs/manifest.json`, the 145
//! diagnostic songs and the 18 shipped ones, all committed under `tests/songs/`) goes `.rbs`
//! to JSON to `.rbs`:
//!
//! - with `preserve` the file is the same, byte for byte;
//! - without it the rebuilt song is the same song as the engine holds it (every value, and the
//!   tracks' events by position and controller), it renders the same, and export, import, export is
//!   stable.
//!
//! None of it needs the original's files; the mod songs render with the built-in kit, or with
//! their own mod when `ORB_CD_ISO` is set.

mod common;

use std::collections::BTreeMap;
use std::path::PathBuf;

use boon::{Compiler, SchemaIndex, Schemas};
use orb_cli::ai_song::tables::SECS;
use orb_cli::ai_song::{ExportOptions, Exported, export_rbs, import_text};
use orb_cli::mods::ModOpts;
use orb_cli::render::Renderer;
use orb_engine::song::Song as EngineSong;
use rbs::Song;
use serde_json::Value;

#[path = "../../../tests/common/command.rs"]
mod command;
use command::test_command;
use common::root;

const SCHEMA_ID: &str = "https://github.com/pingw33n/OpenRB-338/schema/ai_song.schema.json";

fn schema() -> (Schemas, SchemaIndex) {
    let text = std::fs::read_to_string(root().join("schema/ai_song.schema.json")).unwrap();
    let mut schemas = Schemas::new();
    let mut c = Compiler::new();
    c.enable_content_assertions();
    c.add_resource(SCHEMA_ID, serde_json::from_str(&text).unwrap())
        .unwrap();
    let idx = c.compile(SCHEMA_ID, &mut schemas).unwrap();
    (schemas, idx)
}

/// Every song of the manifest (the committed corpus), sorted: `(name, path)`.
fn corpus() -> Vec<(String, PathBuf)> {
    let m: Value = serde_json::from_str(
        &std::fs::read_to_string(root().join("tests/refs/manifest.json")).unwrap(),
    )
    .unwrap();
    let mut songs: BTreeMap<String, PathBuf> = BTreeMap::new();
    for set in ["diag", "shipped", "app", "mod", "modapp"] {
        for (name, e) in m[set].as_object().unwrap() {
            let p = root().join(e["song"].as_str().unwrap());
            assert!(p.is_file(), "{set}/{name}: {} is missing", p.display());
            songs.insert(e["song"].as_str().unwrap().to_string(), p);
        }
    }
    // the shipped songs that have no reference render are part of the corpus too
    for e in std::fs::read_dir(root().join("tests/songs/shipped")).unwrap() {
        let p = e.unwrap().path();
        if p.extension().is_some_and(|x| x == "rbs") {
            let key = format!(
                "tests/songs/shipped/{}",
                p.file_name().unwrap().to_string_lossy()
            );
            songs.entry(key).or_insert(p);
        }
    }
    songs.into_iter().collect()
}

fn export(song: &Song, preserve: bool) -> Exported {
    export_rbs(
        song,
        ExportOptions {
            full: false,
            preserve,
        },
    )
    .unwrap()
}

fn import(text: &str) -> Song {
    let r = import_text(text);
    assert!(!r.has_errors(), "{}", r.to_text());
    r.song.unwrap()
}

// ------------------------------------------------------------------ the same song

/// The constructor's value of every automatable controller, per track (the position-0 events
/// a song without one plays).
fn defaults() -> [Vec<(u8, u8)>; 9] {
    let mut d: [Vec<(u8, u8)>; 9] = Default::default();
    d[0] = vec![(1, 0), (2, 0)];
    for c in 0..4u8 {
        d[0].extend([
            (6 + 6 * c, 100),
            (7 + 6 * c, 64),
            (8 + 6 * c, 0),
            (9 + 6 * c, 0),
        ]);
    }
    for s in &SECS {
        d[s.track] = s.fields.iter().map(|f| (f.ctrl, f.def)).collect();
    }
    d
}

/// The tracks as the original plays them: one value per position and controller (the last
/// wins), a machine's on and pattern events moved to the next bar line, the position-0 values
/// the song constructor inserts where the file has none.
fn played(e: &EngineSong) -> [BTreeMap<(u32, u8), u8>; 9] {
    let def = defaults();
    std::array::from_fn(|t| {
        let mut m = BTreeMap::new();
        for (ctrl, v) in &def[t] {
            m.insert((0, *ctrl), *v);
        }
        for ev in &e.tracks[t] {
            let mut tick = ev.tick;
            if (1..=4).contains(&t) && ev.ctrl <= 1 {
                tick = tick.div_ceil(768) * 768;
            }
            // the DLL drops the events above tick 767231 (0x1001477B)
            if tick > 767_231 {
                continue;
            }
            m.insert((tick, ev.ctrl), ev.value);
        }
        m
    })
}

/// Everything the engine plays of a song: its values and its tracks as `played` says.
#[track_caller]
fn assert_same_song(a: &EngineSong, b: &EngineSong, what: &str) {
    assert_eq!(a.mod_name, b.mod_name, "{what}: mod");
    assert_eq!(a.globals, b.globals, "{what}: globals");
    assert_eq!(a.mixer, b.mixer, "{what}: mixer");
    assert_eq!(a.delay, b.delay, "{what}: delay");
    assert_eq!(a.pcf, b.pcf, "{what}: pcf");
    assert_eq!(a.dist, b.dist, "{what}: dist");
    assert_eq!(a.comp, b.comp, "{what}: comp");
    assert_eq!(a.tb303, b.tb303, "{what}: 303");
    assert_eq!(a.tr808, b.tr808, "{what}: 808");
    assert_eq!(a.tr909, b.tr909, "{what}: 909");
    let (pa, pb) = (played(a), played(b));
    for t in 0..9 {
        if pa[t] != pb[t] {
            let diff: Vec<_> = pa[t]
                .iter()
                .filter(|(k, v)| pb[t].get(*k) != Some(*v))
                .take(3)
                .collect();
            panic!(
                "{what}: track {t} differs ({} against {} events), for example {diff:?} \
                 against {:?}",
                pa[t].len(),
                pb[t].len(),
                diff.first().map(|(k, _)| pb[t].get(*k))
            );
        }
    }
}

fn engine(song: &Song) -> EngineSong {
    orb_engine::load::convert(song).unwrap()
}

// ------------------------------------------------------------------ the corpus

#[test]
fn every_corpus_song_round_trips_byte_for_byte_with_preserve() {
    let (schemas, idx) = schema();
    let songs = corpus();
    assert!(songs.len() >= 160, "{} songs", songs.len());
    let mut bad = Vec::new();
    let mut sizes = (0usize, 0usize);
    for (name, path) in &songs {
        let bytes = std::fs::read(path).unwrap();
        let song = Song::parse(&bytes).unwrap();
        let ex = export(&song, true);
        let doc: Value = serde_json::from_str(&ex.text).unwrap();
        if let Err(e) = schemas.validate(&doc, idx) {
            bad.push(format!("{name}: the document is not valid: {e:#}"));
            continue;
        }
        let r = import_text(&ex.text);
        if r.has_errors() {
            bad.push(format!("{name}: {}", r.to_text()));
            continue;
        }
        let back = r.song.unwrap().write().unwrap();
        if back != bytes {
            let at = back.iter().zip(&bytes).position(|(a, b)| a != b);
            bad.push(format!(
                "{name}: {} bytes against {}, first difference at {at:?}",
                back.len(),
                bytes.len()
            ));
        }
        sizes.0 += ex.text.len();
        sizes.1 += export(&song, false).text.len();
    }
    assert!(
        bad.is_empty(),
        "{} of {} songs differ:\n{}",
        bad.len(),
        songs.len(),
        bad.join("\n")
    );
    println!(
        "{} songs equal byte for byte; documents {} bytes with preserve, {} without",
        songs.len(),
        sizes.0,
        sizes.1
    );
}

#[test]
fn every_corpus_song_is_the_same_song_without_preserve() {
    let (schemas, idx) = schema();
    let mut bad = Vec::new();
    for (name, path) in &corpus() {
        let song = Song::parse(&std::fs::read(path).unwrap()).unwrap();
        let ex = export(&song, false);
        let doc: Value = serde_json::from_str(&ex.text).unwrap();
        assert!(doc.get("preserve").is_none());
        if let Err(e) = schemas.validate(&doc, idx) {
            bad.push(format!("{name}: the document is not valid: {e:#}"));
            continue;
        }
        let rebuilt = import(&ex.text);
        let r =
            std::panic::catch_unwind(|| assert_same_song(&engine(&song), &engine(&rebuilt), name));
        if let Err(e) = r {
            let msg = e.downcast_ref::<String>().cloned().unwrap_or_default();
            bad.push(msg);
            continue;
        }
        // export, import, export is stable
        let again = export(&rebuilt, false);
        if again.text != ex.text {
            bad.push(format!("{name}: export, import, export differs"));
        }
        // the rebuilt file is a plain 4.2 song, and writes back as it is
        let bytes = rebuilt.write().unwrap();
        let reread = Song::parse(&bytes).unwrap();
        if reread.write().unwrap() != bytes || reread.head.version() != "4.2" {
            bad.push(format!(
                "{name}: the rebuilt file is not a canonical 4.2 song"
            ));
        }
    }
    assert!(
        bad.is_empty(),
        "{} songs differ:\n{}",
        bad.len(),
        bad.join("\n")
    );
}

/// The first difference of two renders, or `None`.
fn first_difference(a: &[i16], b: &[i16]) -> Option<usize> {
    if a.len() != b.len() {
        return Some(a.len().min(b.len()));
    }
    a.iter().zip(b).position(|(x, y)| x != y)
}

fn render_both(name: &str, song: &Song, rebuilt: &Song, r: &mut Renderer) -> Option<usize> {
    let (a, b) = (engine(song), engine(rebuilt));
    let pa = r.render(name, &a, 9088).unwrap();
    let pb = r.render(name, &b, 9088).unwrap();
    first_difference(&pa, &pb)
}

/// The renderer: with the mods of the CD image when `ORB_CD_ISO` is set, else with the built-in
/// kit for a song whose mod is missing (an empty mod folder, so that the mods installed on this
/// machine are not looked up). The folder lives as long as the process.
fn renderer() -> Renderer {
    let mut opts = ModOpts {
        standard_kit: true,
        ..ModOpts::default()
    };
    if let Some(dir) = orb_testkit::recrypted_mods() {
        opts.mod_dir = Some(dir.to_path_buf());
    } else {
        static EMPTY: std::sync::OnceLock<tempfile::TempDir> = std::sync::OnceLock::new();
        let empty = EMPTY.get_or_init(|| tempfile::tempdir().unwrap());
        opts.mod_dir = Some(empty.path().to_path_buf());
        eprintln!("ORB_CD_ISO is not set: the mod songs render with the built-in kit");
    }
    Renderer::new(opts)
}

#[test]
fn the_rebuilt_songs_render_sample_for_sample() {
    let mut r = renderer();
    let mut checked = 0;
    let mut bad = Vec::new();
    for (name, path) in &corpus() {
        // the shipped songs run minutes: they are rendered in release builds only
        let long = path.to_string_lossy().contains("shipped");
        if long && cfg!(debug_assertions) {
            continue;
        }
        let song = Song::parse(&std::fs::read(path).unwrap()).unwrap();
        let rebuilt = import(&export(&song, false).text);
        if let Some(i) = render_both(name, &song, &rebuilt, &mut r) {
            bad.push(format!("{name}: the renders differ at sample {i}"));
        }
        checked += 1;
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
    println!("{checked} songs render the same");
}

// ------------------------------------------------------------------ preserve and edits

fn shipped(name: &str) -> (Vec<u8>, Song) {
    let bytes = std::fs::read(root().join("tests/songs/shipped").join(name)).unwrap();
    let song = Song::parse(&bytes).unwrap();
    (bytes, song)
}

#[test]
fn an_edited_value_is_written_and_the_other_bytes_stay() {
    // Calm.rbs is a 4.1.0 file: its mixer channels' on bytes and its 808 tom tunings are read
    // with the version paths
    let (bytes, song) = shipped("Calm.rbs");
    let ex = Song::parse(&bytes).unwrap();
    // a change to a 303 pattern: the 4.1 file keeps its version and every other byte
    let mut doc: Value = serde_json::from_str(&export(&song, true).text).unwrap();
    doc["tb303_2"]["patterns"]["A1"]["steps"][0] = "D#2 acc".into();
    let back = import(&doc.to_string());
    assert_eq!(back.head.version(), "4.1");
    let mut want = ex.clone();
    let s0 = &mut want.tb303[1].patterns[0].steps[0];
    (s0.note, s0.accent, s0.rest, s0.slide, s0.up, s0.down) = (3, 1, 0, 0, 0, 0);
    assert_eq!(back.write().unwrap(), want.write().unwrap());

    // an edit to a track: the track is built from the document, the others keep their bytes
    let mut doc: Value = serde_json::from_str(&export(&song, true).text).unwrap();
    doc["automation"]["tb303_1.cutoff"][1]["value"] = 99.into();
    let r = import_text(&doc.to_string());
    assert!(!r.has_errors(), "{}", r.to_text());
    let back = r.song.unwrap();
    assert_eq!(back.tracks[2], ex.tracks[2]);
    assert_ne!(back.tracks[1], ex.tracks[1]);
    assert!(
        back.tracks[1]
            .events
            .iter()
            .any(|e| e.ctrl == 3 && e.value == 99)
    );
    assert!(
        r.problems
            .iter()
            .any(|p| p.path == "preserve.tracks.tb303_1" && !p.is_error())
    );
}

#[test]
fn an_edit_of_a_version_dependent_value_makes_a_4_2_file() {
    let (_, song) = shipped("Calm.rbs");
    assert_eq!(song.head.version(), "4.1");
    let mut doc: Value = serde_json::from_str(&export(&song, true).text).unwrap();
    doc["tr808"]["bd_level"] = 77.into();
    let r = import_text(&doc.to_string());
    assert!(!r.has_errors(), "{}", r.to_text());
    let back = r.song.unwrap();
    assert_eq!(back.head.version(), "4.2");
    assert!(r.problems.iter().any(|p| p.path == "preserve.head"));
    // it plays what the document says: only the edit differs from the original's load
    let (mut a, b) = (engine(&song), engine(&back));
    assert_eq!(b.tr808.params[3], 77);
    a.tr808.params[3] = 77;
    assert_same_song(&a, &b, "Calm with an edited 808");
}

#[test]
fn a_preserve_that_cannot_be_applied_is_a_warning() {
    let (_, song) = shipped("Calm.rbs");
    let mut doc: Value = serde_json::from_str(&export(&song, true).text).unwrap();
    doc["preserve"]["head"] = zeros_b64(256).into();
    let r = import_text(&doc.to_string());
    assert!(!r.has_errors(), "{}", r.to_text());
    assert!(r.problems.iter().any(|p| p.path == "preserve"));
    // the song is what the values build
    let plain = import(&export(&song, false).text);
    assert_eq!(r.song.unwrap().write().unwrap(), plain.write().unwrap());
}

// ------------------------------------------------------------------ the command

fn orb(args: &[&std::ffi::OsStr]) -> std::process::Output {
    test_command(env!("CARGO_BIN_EXE_orb"))
        .arg("song")
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn the_export_command_writes_the_document_and_the_import_gives_the_song_back() {
    let dir = tempfile::tempdir().unwrap();
    let song = root().join("tests/songs/shipped/Silent Default Song.rbs");
    let json = dir.path().join("s.orb.json");
    let o = orb(&[
        "export".as_ref(),
        song.as_ref(),
        "-o".as_ref(),
        json.as_ref(),
    ]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let text = std::fs::read_to_string(&json).unwrap();
    assert!(text.starts_with("{\n  \"format\": \"orb-song\""), "{text}");
    let back = dir.path().join("s.rbs");
    let o = orb(&[
        "import".as_ref(),
        json.as_ref(),
        "-o".as_ref(),
        back.as_ref(),
    ]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(std::fs::read(&back).unwrap(), std::fs::read(&song).unwrap());

    // the standard output, without preserve, and every field
    let o = orb(&["export".as_ref(), song.as_ref(), "--no-preserve".as_ref()]);
    assert!(o.status.success());
    let short = String::from_utf8(o.stdout).unwrap();
    assert!(!short.contains("\"preserve\""));
    let o = orb(&[
        "export".as_ref(),
        song.as_ref(),
        "--no-preserve".as_ref(),
        "--full".as_ref(),
    ]);
    let full = String::from_utf8(o.stdout).unwrap();
    assert!(
        full.len() > 3 * short.len(),
        "{} against {}",
        full.len(),
        short.len()
    );
    let (schemas, idx) = schema();
    schemas
        .validate(&serde_json::from_str::<Value>(&full).unwrap(), idx)
        .unwrap();
    assert!(!import_text(&full).has_errors());

    // a file that is no song
    let junk = dir.path().join("junk.rbs");
    std::fs::write(&junk, b"nothing").unwrap();
    let o = orb(&["export".as_ref(), junk.as_ref()]);
    assert_eq!(o.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&o.stderr).contains("not a valid .rbs song"));
}

#[test]
fn the_prompt_takes_an_rbs_as_the_current_song() {
    let song = root().join("tests/songs/shipped/Silent Default Song.rbs");
    let o = orb(&[
        "prompt".as_ref(),
        "--current".as_ref(),
        song.as_ref(),
        "--idea".as_ref(),
        "faster".as_ref(),
    ]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let p = String::from_utf8(o.stdout).unwrap();
    assert!(
        p.contains("<<<SONG") && p.contains("\"format\": \"orb-song\""),
        "{p}"
    );
    assert!(!p.contains("\"preserve\": {"));
}

// ------------------------------------------------------------------ ReBirth 1.x songs

/// A 1.x song: format 1, version text, the song sysex (loop from bar 2, 4 bars, song mode,
/// 128 BPM, title and text, three 303 and 808 mixer rows) and one controller change.
fn song_1x() -> Vec<u8> {
    use rbs::rb1x::{BLOCK_LEN, Block, Event, Kind, Song1x};
    let mut b = Box::new([0u8; BLOCK_LEN]);
    b[..5].copy_from_slice(&[0xBC, 3, 1, 0, 0]);
    b[5..9].copy_from_slice(b"TinY");
    b[9] = 90;
    b[10..14].copy_from_slice(&2u32.to_be_bytes());
    b[14..18].copy_from_slice(&4u32.to_be_bytes());
    b[0x12] = 1;
    b[0x2A..0x2E].copy_from_slice(&128_000u32.to_be_bytes());
    b[0x2E] = 1;
    for j in 0..3 {
        let r = 0x100 + 32 * j;
        b[r + 2..r + 5].copy_from_slice(&[100, 64, 20]);
        b[r + 7] = 0x3F;
        b[r + 0x17] = 1;
    }
    let put = |b: &mut [u8], off: usize, s: &[u8]| b[off..off + s.len()].copy_from_slice(s);
    put(&mut b[..], 0x3160, b"Old song");
    put(&mut b[..], 0x3160 + 41, b"first\rsecond \xe9");
    put(&mut b[..], 0x3160 + 242, b"www.example.org");
    let meta = |data: &[u8]| Event {
        time: 0,
        kind: Kind::Meta {
            kind: 2,
            data: data.to_vec(),
        },
    };
    Song1x {
        format: 1,
        division: 32,
        tracks: vec![
            vec![meta(b"File version 3.1.0")],
            vec![Event {
                time: 0,
                kind: Kind::Sysex(Block(b).encode()),
            }],
            vec![Event {
                time: 8,
                kind: Kind::Cc { ctrl: 14, value: 1 },
            }],
        ],
        version: (3, 1),
    }
    .write()
}

fn zeros_b64(n: usize) -> String {
    orb_cli::ai_song::base64_encode(&vec![0; n])
}

#[test]
fn a_rebirth_1x_song_exports_and_plays_the_same() {
    let data = song_1x();
    let parsed = rbs::rb1x::Song1x::parse(&data).unwrap();
    let ex = orb_cli::ai_song::export::export_1x(&parsed, ExportOptions::default()).unwrap();
    let doc: Value = serde_json::from_str(&ex.text).unwrap();
    assert!(doc.get("preserve").is_none());
    assert_eq!(doc["info"]["title"], "Old song");
    assert_eq!(doc["info"]["text"], "first\nsecond \u{e9}");
    assert_eq!(doc["tempo"], 128);
    assert_eq!(doc["mode"], "song");
    let (schemas, idx) = schema();
    schemas.validate(&doc, idx).unwrap();
    let rebuilt = import(&ex.text);
    let mut original = orb_engine::load::convert_1x(&parsed).unwrap();
    // the synthetic block holds a delay of 0 steps, which the format cannot say
    assert!(
        ex.warnings.iter().any(|w| w.contains("delay.steps")),
        "{:?}",
        ex.warnings
    );
    original.delay.params[1] = 1;
    assert_same_song(&original, &engine(&rebuilt), "the 1.x song");
    let mut r = renderer();
    let a = r.render("1x", &original, 9088).unwrap();
    let b = r.render("rebuilt", &engine(&rebuilt), 9088).unwrap();
    assert_eq!(first_difference(&a, &b), None);
}

// ------------------------------------------------------------------ the examples and the odd files

fn example(name: &str) -> Song {
    let text = std::fs::read_to_string(root().join("tests/ai_song").join(name)).unwrap();
    import(&text)
}

#[test]
fn the_examples_export_import_export_is_stable() {
    for name in ["acid_loop.orb.json", "song_32_bars.orb.json"] {
        let song = example(name);
        let first = export(&song, false);
        assert!(first.warnings.is_empty(), "{name}: {:?}", first.warnings);
        let again = import(&first.text);
        assert_same_song(&engine(&song), &engine(&again), name);
        assert_eq!(export(&again, false).text, first.text, "{name}");
        // with preserve, the file of the example comes back byte for byte
        let kept = export(&song, true);
        let bytes = song.write().unwrap();
        assert_eq!(import(&kept.text).write().unwrap(), bytes, "{name}");
    }
    // the 32-bar example: its ramps fold back into the points they were written as (task-230)
    let text = export(&example("song_32_bars.orb.json"), false).text;
    let doc: Value = serde_json::from_str(&text).unwrap();
    let src: Value =
        serde_json::from_str(&std::fs::read_to_string(root().join(EXAMPLE_32)).unwrap()).unwrap();
    assert_eq!(
        doc["automation"]["tb303_1.cutoff"],
        src["automation"]["tb303_1.cutoff"]
    );
    let level = &doc["automation"]["mixer.tr909.level"];
    assert_eq!(level, &src["automation"]["mixer.tr909.level"]);
    assert_eq!(level[0]["ramp"], true);
    assert_eq!(doc["arrangement"]["tb303_1"][0]["at"], "5");
    assert_eq!(doc["arrangement"]["tb303_1"][0]["on"], true);
}

const EXAMPLE_32: &str = "tests/ai_song/song_32_bars.orb.json";

/// Import, export, import with folded ramps: a document of ramps of every shape (rising,
/// falling, chained, steep, ending on a repeated value, a jump between two ramps, a target whose
/// range is not 0..127) gives the same tracks after an export, which writes the ramps back as
/// they were written, and a second export is the same text.
#[test]
fn ramps_survive_import_export_import() {
    let doc = serde_json::json!({
        "format": "orb-song",
        "version": 1,
        "mode": "song",
        "loop": { "on": true, "start": 1, "length": 16 },
        "automation": {
            "tb303_1.cutoff": [
                { "at": "1.1.1", "value": 40, "ramp": true },
                { "at": "9.1.1", "value": 120 } ],
            "tb303_1.reso": [
                { "at": "2.1.1", "value": 10, "ramp": true },
                { "at": "2.2.1", "value": 7 } ],
            "tr909.bd_level": [
                { "at": "3.1.1", "value": 0, "ramp": true },
                { "at": "5.1.1", "value": 16, "ramp": true },
                { "at": "6.1.1", "value": 48 },
                { "at": "7.1.1", "value": 100, "ramp": true },
                { "at": "7.1.2", "value": 0 } ],
            "delay.steps": [
                { "at": "4.1.1", "value": 1, "ramp": true },
                { "at": "12.1.1", "value": 32 } ],
            "mixer.tb303_1.pan": [
                { "at": "1.2.1", "value": 127, "ramp": true },
                { "at": "16.4.4.2", "value": 0 } ]
        }
    });
    let text = serde_json::to_string(&doc).unwrap();
    let song = import(&text);
    let first = export(&song, false);
    assert!(first.warnings.is_empty(), "{:?}", first.warnings);
    let out: Value = serde_json::from_str(&first.text).unwrap();
    for (key, points) in doc["automation"].as_object().unwrap() {
        assert_eq!(&out["automation"][key], points, "{key}");
    }
    let again = import(&first.text);
    assert_eq!(again.tracks, song.tracks);
    assert_same_song(&engine(&song), &engine(&again), "ramps");
    assert_eq!(export(&again, false).text, first.text);
}

#[test]
fn events_off_a_bar_line_move_to_the_next_bar_and_are_reported() {
    let mut song = example("song_32_bars.orb.json");
    // a pattern change in the middle of bar 2 (pos 40)
    song.tracks[1].events.push(rbs::Event {
        pos: 40,
        ctrl: 1,
        value: 9,
    });
    song.tracks[1].events.sort_by_key(|e| e.pos);
    let ex = export(&song, false);
    assert!(
        ex.warnings
            .iter()
            .any(|w| w.contains("moves to the next bar start")),
        "{:?}",
        ex.warnings
    );
    let doc: Value = serde_json::from_str(&ex.text).unwrap();
    let list = doc["arrangement"]["tb303_1"].as_array().unwrap();
    assert!(
        list.iter().any(|e| e["at"] == "3" && e["pattern"] == "B2"),
        "{list:?}"
    );
    // the rebuilt song plays the same: the original's load moves the event to the bar line
    assert_same_song(
        &engine(&song),
        &engine(&import(&ex.text)),
        "off the bar line",
    );
}

#[test]
fn unknown_chunks_and_bytes_after_the_events_are_kept_by_preserve() {
    let mut song = example("acid_loop.orb.json");
    song.unknown.push(rbs::Unknown {
        index: 2,
        tag: *b"NOTE",
        body: b"hello".to_vec(),
    });
    let bytes = song.write().unwrap();
    let song = Song::parse(&bytes).unwrap();
    assert_eq!(song.unknown.len(), 1);
    let ex = export(&song, true);
    assert!(ex.text.contains("\"unknown\""));
    assert_eq!(import(&ex.text).write().unwrap(), bytes);
    // without preserve it is gone, and the song is the same
    let plain = import(&export(&song, false).text);
    assert!(plain.unknown.is_empty());
}

#[test]
fn what_the_format_cannot_say_is_reported() {
    let mut song = example("acid_loop.orb.json");
    song.tb303[0].patterns[0].steps[0].flags_hi = 3;
    song.tr808.patterns[0].steps[0][1] = 5;
    song.tr909.patterns[0].steps[0][1] = 9;
    song.glob.mod_ftp = "ftp://example.org".into();
    // without preserve they are lost, and export says so
    let plain = export(&song, false);
    for what in ["unused flag bits", "above 1", "above 4", "ftp and www"] {
        assert!(
            plain.warnings.iter().any(|w| w.contains(what)),
            "{what}: {:?}",
            plain.warnings
        );
    }
    // preserve keeps them all, so there is nothing to warn about
    let ex = export(&song, true);
    assert!(ex.warnings.is_empty(), "{:?}", ex.warnings);
    let bytes = song.write().unwrap();
    assert_eq!(import(&ex.text).write().unwrap(), bytes);
}
