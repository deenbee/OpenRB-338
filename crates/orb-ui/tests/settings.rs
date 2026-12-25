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

/// A file written before the browser's keys, or with a bad `browser_sort`, reads with their
/// defaults and keeps the rest.
#[test]
fn missing_and_bad_browser_keys_read_as_the_defaults() {
    let d = tempfile::tempdir().unwrap();
    let file = d.path().join("ui.toml");
    for text in [
        "startup_sound = false\n",
        "startup_sound = false\nbrowser_sort = \"color\"\n",
        "startup_sound = false\nbrowser_sort = 3\nbrowser_sort_desc = \"yes\"\n",
    ] {
        fs::write(&file, text).unwrap();
        let s = Settings::load_from(&file);
        let want = Settings::default();
        assert!(!s.startup_sound, "{text}");
        assert_eq!(s.browser_sort, want.browser_sort, "{text}");
        assert_eq!(s.browser_sort_desc, want.browser_sort_desc, "{text}");
        assert_eq!(s.browser_width, None, "{text}");
        assert_eq!(s.browser_height, None, "{text}");
        assert!(s.recent_files.is_empty(), "{text}");
    }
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

/// The settings file stores nothing of the rack's patch (task-215): the keys of an older file
/// (`rack_lfo`, `rack_cv`, `rack_cv_trim`) are ignored and are gone after the next write; the
/// window preferences stay.
#[test]
fn an_older_files_rack_patch_keys_are_ignored_and_dropped_at_the_next_write() {
    let d = tempfile::tempdir().unwrap();
    let file = d.path().join("ui.toml");
    fs::write(
        &file,
        "rack_zoom = 1.25\nrack_cable_anim = false\n\
         [rack_lfo]\ncross = 0.5\n[rack_lfo.lfo1]\non = true\n\
         [[rack_cv]]\nfrom = \"lfo1.out1\"\nto = \"eq.band3.freq\"\ntrim = 0.1\n\
         [rack_cv_trim]\n\"eq.band3.freq\" = 0.9\n",
    )
    .unwrap();
    let s = Settings::load_from(&file);
    assert_eq!(s.rack_zoom, 1.25);
    assert!(!s.rack_cable_anim);
    s.save().unwrap();
    let t: toml::Table = fs::read_to_string(&file).unwrap().parse().unwrap();
    assert_eq!(t["rack_zoom"].as_float(), Some(1.25));
    assert!(
        t.keys().all(|k| !k.starts_with("rack_")
            || k.starts_with("rack_texture")
            || k == "rack_zoom"
            || k == "rack_cable_anim"),
        "{:?}",
        t.keys().collect::<Vec<_>>()
    );
    assert_eq!(Settings::load_from(&file), s);
}

/// ORB-TKR's zoom is stored as `tracker_zoom` (task-223): it round-trips, a missing key, a
/// non-number and nan give 1, an integer is a zoom, and a value out of 0.75..=1.5 is held at
/// the nearest end (as `rack_zoom`).
#[test]
fn the_tracker_zoom_is_stored_and_a_missing_or_bad_value_is_1() {
    let d = tempfile::tempdir().unwrap();
    let file = d.path().join("ui.toml");
    let mut s = Settings::load_from(&file);
    assert_eq!(s.tracker_zoom, 1.0, "no file");
    s.tracker_zoom = 1.25;
    s.save().unwrap();
    let t: toml::Table = fs::read_to_string(&file).unwrap().parse().unwrap();
    assert_eq!(t["tracker_zoom"].as_float(), Some(1.25));
    assert_eq!(Settings::load_from(&file).tracker_zoom, 1.25);
    for (text, zoom) in [
        ("startup_sound = false\n", 1.0),
        ("tracker_zoom = \"big\"\n", 1.0),
        ("tracker_zoom = nan\n", 1.0),
        ("tracker_zoom = true\n", 1.0),
        ("tracker_zoom = 2\n", 1.5),
        ("tracker_zoom = 0.75\n", 0.75),
        ("tracker_zoom = 1.5\n", 1.5),
        ("tracker_zoom = 9.0\n", 1.5),
        ("tracker_zoom = -inf\n", 1.0),
        ("tracker_zoom = 0.1\n", 0.75),
    ] {
        fs::write(&file, text).unwrap();
        let s = Settings::load_from(&file);
        assert_eq!(s.tracker_zoom, zoom, "{text:?}");
        // a bad value leaves the other keys alone
        assert_eq!(s.rack_zoom, 1.0, "{text:?}");
    }
}

/// ORB-TKR's VU mode is stored as `tracker_vu_mode` (task-225): it round-trips, and a missing
/// key, a bad type or an unknown name gives peak.
#[test]
fn the_tracker_vu_mode_is_stored_and_a_missing_or_bad_value_is_peak() {
    use orb_ui::tracker_vu::VuMode;
    let d = tempfile::tempdir().unwrap();
    let file = d.path().join("ui.toml");
    let mut s = Settings::load_from(&file);
    assert_eq!(s.tracker_vu_mode, VuMode::Peak, "no file");
    s.tracker_vu_mode = VuMode::Avg;
    s.save().unwrap();
    let t: toml::Table = fs::read_to_string(&file).unwrap().parse().unwrap();
    assert_eq!(t["tracker_vu_mode"].as_str(), Some("avg"));
    assert_eq!(Settings::load_from(&file).tracker_vu_mode, VuMode::Avg);
    for (text, mode) in [
        ("startup_sound = false\n", VuMode::Peak),
        ("tracker_vu_mode = \"avg\"\n", VuMode::Avg),
        ("tracker_vu_mode = \"peak\"\n", VuMode::Peak),
        ("tracker_vu_mode = \"AVG\"\n", VuMode::Peak),
        ("tracker_vu_mode = \"rms\"\n", VuMode::Peak),
        ("tracker_vu_mode = 1\n", VuMode::Peak),
        ("tracker_vu_mode = true\n", VuMode::Peak),
    ] {
        fs::write(&file, text).unwrap();
        let s = Settings::load_from(&file);
        assert_eq!(s.tracker_vu_mode, mode, "{text:?}");
        assert_eq!(s.tracker_zoom, 1.0, "{text:?}");
    }
}
