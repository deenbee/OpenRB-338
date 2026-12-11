//! The settings file (task-046, task-107): TOML round trip, damaged files, unknown keys,
//! atomic writes and `ORB_UI_CONFIG`.

use std::fs;
use std::path::PathBuf;

use orb_ui::settings::{MAX_RECENT, RackTexture, Settings};

fn p(s: &str) -> PathBuf {
    PathBuf::from(s)
}

#[test]
fn the_settings_round_trip_through_toml() {
    let d = tempfile::tempdir().unwrap();
    let file = d.path().join("OpenRB-338").join("ui.toml");
    let mut s = Settings::load_from(&file);
    assert!(s.startup_sound);
    s.songs_dir = Some(p("/songs"));
    s.mods_dir = Some(p("/mods dir/with \"quotes\" and \\"));
    s.recent = vec![p("/b"), p("/a")];
    s.startup_sound = false;
    s.save().unwrap();
    // It is TOML: it parses and holds the documented keys.
    let text = fs::read_to_string(&file).unwrap();
    let t: toml::Table = text.parse().unwrap();
    assert_eq!(t["songs_dir"].as_str(), Some("/songs"));
    assert_eq!(t["startup_sound"].as_bool(), Some(false));
    assert_eq!(t["recent"].as_array().unwrap().len(), 2);
    let r = Settings::load_from(&file);
    assert_eq!(r, s);
    // Unset paths are absent from the file and come back unset.
    let mut s2 = Settings::load_from(&file);
    s2.songs_dir = None;
    s2.mods_dir = None;
    s2.save().unwrap();
    let t: toml::Table = fs::read_to_string(&file).unwrap().parse().unwrap();
    assert!(!t.contains_key("songs_dir") && !t.contains_key("mods_dir"));
    assert_eq!(Settings::load_from(&file), s2);
    // Saving leaves no temporary file behind.
    assert_eq!(fs::read_dir(file.parent().unwrap()).unwrap().count(), 1);
}

/// The Master Rack's TEXTURE switch is `rack_texture` = `off`, `grain` or `desk`; the bool an
/// older file holds reads as `desk` (on) or `off`.
#[test]
fn the_rack_texture_round_trips_and_reads_the_old_bool() {
    let d = tempfile::tempdir().unwrap();
    let file = d.path().join("ui.toml");
    assert_eq!(Settings::load_from(&file).rack_texture, RackTexture::Desk);
    for t in [RackTexture::Off, RackTexture::Grain, RackTexture::Desk] {
        let mut s = Settings::load_from(&file);
        s.rack_texture = t;
        s.save().unwrap();
        assert_eq!(Settings::load_from(&file).rack_texture, t);
    }
    let t: toml::Table = fs::read_to_string(&file).unwrap().parse().unwrap();
    assert_eq!(t["rack_texture"].as_str(), Some("desk"));
    for (old, want) in [("true", RackTexture::Desk), ("false", RackTexture::Off)] {
        fs::write(&file, format!("rack_texture = {old}\n")).unwrap();
        assert_eq!(Settings::load_from(&file).rack_texture, want);
    }
}

/// task-151: the preferred file among mods that share an INFO name is the table
/// `preferred_mods`; the name is compared ignoring ASCII case.
#[test]
fn the_preferred_mods_round_trip_through_toml() {
    let d = tempfile::tempdir().unwrap();
    let file = d.path().join("ui.toml");
    let mut s = Settings::load_from(&file);
    assert!(s.preferred_mod("AXIOM").is_none());
    s.set_preferred_mod("AXIOM", Some("axiom(b3).rbm"));
    s.set_preferred_mod("Alpha 2.0", Some("alpha3.rbm"));
    s.recent = vec![p("/r")];
    s.save().unwrap();
    let t: toml::Table = fs::read_to_string(&file).unwrap().parse().unwrap();
    assert_eq!(t["preferred_mods"]["AXIOM"].as_str(), Some("axiom(b3).rbm"));
    assert_eq!(t["recent"].as_array().unwrap().len(), 1);
    let r = Settings::load_from(&file);
    assert_eq!(r, s);
    assert_eq!(r.preferred_mod("axiom"), Some("axiom(b3).rbm"));
    // setting under another case replaces; None clears; empty means no table
    let mut r = r;
    r.set_preferred_mod("axiom", Some("AXIOM.rbm"));
    assert_eq!(r.preferred_mods.len(), 2);
    assert_eq!(r.preferred_mod("AXIOM"), Some("AXIOM.rbm"));
    r.set_preferred_mod("AXIOM", None);
    r.set_preferred_mod("Alpha 2.0", None);
    r.save().unwrap();
    let t: toml::Table = fs::read_to_string(&file).unwrap().parse().unwrap();
    assert!(!t.contains_key("preferred_mods"));
    // wrong types are skipped
    fs::write(&file, "[preferred_mods]\nA = 3\nB = \"b.rbm\"\nC = \"\"\n").unwrap();
    let r = Settings::load_from(&file);
    assert_eq!(r.preferred_mods.len(), 1);
    assert_eq!(r.preferred_mod("B"), Some("b.rbm"));
    fs::write(&file, "preferred_mods = 4\n").unwrap();
    assert!(Settings::load_from(&file).preferred_mods.is_empty());
}

#[test]
fn a_damaged_settings_file_gives_the_defaults_and_stays_until_saved() {
    let d = tempfile::tempdir().unwrap();
    let file = d.path().join("ui.toml");
    let defaults = Settings {
        file: Some(file.clone()),
        ..Settings::default()
    };
    for bad in [
        &[0xff, 0xfe, b'=', 0x80, b'\n', b's'][..],
        b"songs_dir = \"/x\nrecent = [",
        b"[[[",
        b"",
    ] {
        fs::write(&file, bad).unwrap();
        assert_eq!(Settings::load_from(&file), defaults);
        // Loading does not touch the file.
        assert_eq!(fs::read(&file).unwrap(), bad);
    }
    // The next save replaces it.
    let mut s = Settings::load_from(&file);
    s.songs_dir = Some(p("/x"));
    s.save().unwrap();
    assert_eq!(Settings::load_from(&file).songs_dir, Some(p("/x")));
    // A key of the wrong type is skipped, the others are kept.
    fs::write(
        &file,
        "songs_dir = 3\nmods_dir = \"/m\"\nstartup_sound = \"x\"\nrecent = [\"/r\", 4, \"/r\"]\n",
    )
    .unwrap();
    let s = Settings::load_from(&file);
    assert_eq!(s.songs_dir, None);
    assert_eq!(s.mods_dir, Some(p("/m")));
    assert!(s.startup_sound);
    assert_eq!(s.recent, vec![p("/r")]);
    // At most MAX_RECENT recent folders are read.
    let many: Vec<String> = (0..MAX_RECENT + 3).map(|i| format!("\"/r{i}\"")).collect();
    fs::write(&file, format!("recent = [{}]\n", many.join(", "))).unwrap();
    assert_eq!(Settings::load_from(&file).recent.len(), MAX_RECENT);
}

#[cfg(unix)]
#[test]
fn paths_that_are_not_utf8_are_left_out_of_a_save() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let d = tempfile::tempdir().unwrap();
    let file = d.path().join("ui.toml");
    let bad = PathBuf::from(OsStr::from_bytes(b"/bad/\xff\xfe"));
    let mut s = Settings::load_from(&file);
    s.songs_dir = Some(bad.clone());
    s.mods_dir = Some(p("/mods"));
    s.last_song_dir = Some(bad.clone());
    s.last_mod_dir = Some(bad.clone());
    s.recent = vec![p("/a"), bad, p("/b")];
    s.save().unwrap();
    let r = Settings::load_from(&file);
    assert_eq!(r.songs_dir, None);
    assert_eq!(r.last_song_dir, None);
    assert_eq!(r.last_mod_dir, None);
    assert_eq!(r.mods_dir, Some(p("/mods")));
    assert_eq!(r.recent, vec![p("/a"), p("/b")]);
}

#[test]
fn a_failed_rename_leaves_no_temporary_file() {
    let d = tempfile::tempdir().unwrap();
    let file = d.path().join("ui.toml");
    // A directory where the file should go: the rename onto it fails.
    fs::create_dir(&file).unwrap();
    let mut s = Settings::load_from(&file);
    s.songs_dir = Some(p("/x"));
    assert!(s.save().is_err());
    let names: Vec<_> = fs::read_dir(d.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, vec![std::ffi::OsString::from("ui.toml")]);
}

#[test]
fn unknown_keys_are_ignored() {
    let d = tempfile::tempdir().unwrap();
    let file = d.path().join("ui.toml");
    fs::write(
        &file,
        "future = 1\nsongs_dir = \"/s\"\n[section]\nx = true\n",
    )
    .unwrap();
    let s = Settings::load_from(&file);
    assert_eq!(s.songs_dir, Some(p("/s")));
    assert!(s.startup_sound);
}

#[test]
fn an_existing_ui_conf_is_ignored() {
    let d = tempfile::tempdir().unwrap();
    let old = d.path().join("ui.conf");
    let old_text = "songs=/old\nmods=/oldmods\nrecent=/r\nstartup_sound=0\n";
    fs::write(&old, old_text).unwrap();
    // The default file is ui.toml, next to nothing of the old one.
    let file = d.path().join("ui.toml");
    let mut s = Settings::load_from(&file);
    assert_eq!(s.songs_dir, None);
    assert!(s.recent.is_empty());
    assert!(s.startup_sound);
    s.songs_dir = Some(p("/new"));
    s.save().unwrap();
    // The old file is neither read nor deleted nor changed.
    assert_eq!(fs::read_to_string(&old).unwrap(), old_text);
    assert_eq!(Settings::load_from(&file).songs_dir, Some(p("/new")));
}

#[test]
fn orb_ui_config_names_the_settings_file() {
    let d = tempfile::tempdir().unwrap();
    let file = d.path().join("here.toml");
    // SAFETY: this is the only test in this binary that touches the variable.
    unsafe { std::env::set_var("ORB_UI_CONFIG", &file) };
    assert_eq!(orb_ui::settings::default_file(), Some(file.clone()));
    let mut s = Settings::load();
    s.mods_dir = Some(p("/mods"));
    s.save().unwrap();
    assert_eq!(Settings::load().mods_dir, Some(p("/mods")));
    // An empty value counts as unset.
    unsafe { std::env::set_var("ORB_UI_CONFIG", "") };
    assert_ne!(orb_ui::settings::default_file(), Some(PathBuf::new()));
    unsafe { std::env::remove_var("ORB_UI_CONFIG") };
    // Without the variable the file is OpenRB-338/ui.toml (there is none when no home is known).
    if let Some(default) = orb_ui::settings::default_file() {
        assert_eq!(default.file_name().unwrap(), "ui.toml");
        assert_eq!(default.parent().unwrap().file_name().unwrap(), "OpenRB-338");
    }
}

/// ORB-LFO2000's controls and the CV cables are `rack_lfo` and `rack_cv` (the layout of the
/// `.rbr` file's `lfo` and `cv`); a cable that cannot be plugged is dropped on reading.
#[test]
fn the_lfo_and_the_cables_round_trip_and_bad_cables_are_dropped() {
    use orb_engine::master_rack::params::ParamId;
    use orb_engine::master_rack::{CvCable, CvOutput, Waveform};

    let d = tempfile::tempdir().unwrap();
    let file = d.path().join("ui.toml");
    let mut s = Settings::load_from(&file);
    // without the table both LFOs are off, and there are no cables
    assert!(s.rack_cables.is_empty() && s.rack_lfo.lfo.iter().all(|l| !l.on));
    s.rack_lfo.lfo[0].on = true;
    s.rack_lfo.cross = 0.5;
    s.rack_lfo.lfo[0].waveform = Waveform::Square;
    s.rack_lfo.lfo[0].rate_hz = 4.5;
    s.rack_lfo.lfo[1].sync = true;
    s.rack_lfo.lfo[1].division = 9;
    for (from, to, trim) in [
        (CvOutput::normal(0, 1), "eq.band3.freq", 0.25),
        (CvOutput::inverted(0, 0), "saturation.drive", -1.0),
        (CvOutput::SUM, "lfo.lfo2.rate_hz", 0.5),
    ] {
        let to = ParamId::from_key(to).unwrap();
        s.rack_cables.plug(CvCable { from, to, trim }).unwrap();
    }
    s.save().unwrap();
    let t: toml::Table = fs::read_to_string(&file).unwrap().parse().unwrap();
    assert_eq!(t["rack_lfo"]["lfo1"]["waveform"].as_str(), Some("square"));
    let cv = t["rack_cv"].as_array().unwrap();
    assert_eq!(cv.len(), 3);
    assert_eq!(cv[0]["from"].as_str(), Some("lfo1.out2"));
    // a cable's trim is its input's: the inputs come back with the cables' trims (task-196)
    s.rack_cv_trims = s.rack_cv_trims.clone().with_cables(&s.rack_cables);
    assert_eq!(Settings::load_from(&file), s);

    // an unknown key, a duplicate jack and a duplicate control are dropped, a trim clamped
    fs::write(
        &file,
        "[[rack_cv]]\nfrom = \"lfo1.out1\"\nto = \"eq.band3.freq\"\ntrim = 9\n\
         [[rack_cv]]\nfrom = \"nope\"\nto = \"eq.band3.q\"\n\
         [[rack_cv]]\nfrom = \"lfo1.out1\"\nto = \"eq.band4.q\"\n\
         [[rack_cv]]\nfrom = \"lfo1.out2\"\nto = \"eq.band3.freq\"\n",
    )
    .unwrap();
    let r = Settings::load_from(&file);
    assert_eq!(r.rack_cables.cables().count(), 1);
    let c = r.rack_cables.cables().next().unwrap();
    assert_eq!(
        (c.from.key(), c.to.key(), c.trim),
        ("lfo1.out1", "eq.band3.freq", 1.0)
    );
    // no table at all: the defaults
    fs::write(&file, "startup_sound = false\n").unwrap();
    let r = Settings::load_from(&file);
    assert_eq!(r.rack_lfo, Settings::default().rack_lfo);
    assert!(r.rack_cables.is_empty());
    assert_eq!(r.rack_cv_trims, Settings::default().rack_cv_trims);
}

/// The CV inputs' trims are `rack_cv_trim` (the `.rbr` file's `cv_trim`): the trims off 50 %
/// by registry key, an unplugged input's included; a plugged cable's trim is its input's; bad
/// entries are dropped.
#[test]
fn the_cv_inputs_trims_round_trip() {
    use orb_engine::master_rack::params::ParamId;
    use orb_engine::master_rack::{CV_DEFAULT_TRIM, CvCable, CvOutput};

    let id = |k: &str| ParamId::from_key(k).unwrap();
    let d = tempfile::tempdir().unwrap();
    let file = d.path().join("ui.toml");
    let mut s = Settings::load_from(&file);
    assert_eq!(s.rack_cv_trims.get(id("eq.band3.freq")), CV_DEFAULT_TRIM);
    // an unplugged input's knob, and a cable with its own trim
    s.rack_cv_trims.set(id("eq.band3.freq"), -0.25);
    s.rack_cables
        .plug(CvCable {
            from: CvOutput::SUM,
            to: id("limiter.ceiling_db"),
            trim: 0.75,
        })
        .unwrap();
    s.rack_cv_trims.set(id("limiter.ceiling_db"), 0.75);
    s.save().unwrap();
    let t: toml::Table = fs::read_to_string(&file).unwrap().parse().unwrap();
    let ct = t["rack_cv_trim"].as_table().unwrap();
    assert_eq!(ct.len(), 2, "only the trims off 50 %: {ct:?}");
    assert_eq!(ct["eq.band3.freq"].as_float(), Some(-0.25));
    let r = Settings::load_from(&file);
    assert_eq!(r, s);
    assert_eq!(r.rack_cv_trims.get(id("eq.band3.freq")), -0.25);
    // a cable's trim wins over the table's; an unknown key or a word is dropped
    fs::write(
        &file,
        "[[rack_cv]]\nfrom = \"lfo1.out1\"\nto = \"eq.band3.freq\"\ntrim = 0.1\n\
         [rack_cv_trim]\n\"eq.band3.freq\" = 0.9\n\"nope\" = 0.3\n\"eq.band4.q\" = \"x\"\n\
         \"eq.band5.q\" = -4\n",
    )
    .unwrap();
    let r = Settings::load_from(&file);
    assert_eq!(r.rack_cv_trims.get(id("eq.band3.freq")), 0.1);
    assert_eq!(r.rack_cv_trims.get(id("eq.band4.q")), CV_DEFAULT_TRIM);
    assert_eq!(r.rack_cv_trims.get(id("eq.band5.q")), -1.0);
}
