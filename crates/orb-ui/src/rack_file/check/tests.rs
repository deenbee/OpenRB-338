//! task-221: what a `.rbr` file holds that is not read as it is, counted and said; and nothing
//! counted for the files the app wrote.

use std::path::Path;

use orb_engine::master_rack::{MAX_COPIES, MasterRackSettings, ModuleKind, RackSettings, params};

use super::super::{
    CableReport, RackCvTrims, default_rack, from_text_rack, loaded_message, to_text_rack,
};

fn rbr(version: u8, body: &str) -> String {
    format!("format = \"OpenRB-F38 Master Rack\"\nversion = {version}\n{body}")
}

fn read(text: &str) -> (RackSettings, CableReport) {
    let (s, _, report) = from_text_rack(text).unwrap_or_else(|e| panic!("{e}: {text}"));
    (s, report)
}

fn counts(text: &str) -> (usize, usize, usize) {
    let (_, r) = read(text);
    // nothing else is counted
    let want = CableReport {
        values_clamped: r.values_clamped,
        values_ignored: r.values_ignored,
        unknown_keys: r.unknown_keys,
        ..Default::default()
    };
    assert_eq!(r, want, "{text}");
    (r.values_clamped, r.values_ignored, r.unknown_keys)
}

#[test]
fn clamped_numbers_are_counted_in_every_kind_of_table() {
    let body = "input_trim_db = 12\n[eq]\noutput_db = 40\n[eq.sub_clean]\ncutoff_hz = 1\n\
                [eq.low_cut]\nfreq = 5\n[[eq.bands]]\nq = 99\n[compressor]\nratio = -3\n\
                release_ms = 2\n[lfo]\ncross = 5\n[lfo.lfo1]\nrate_hz = 99\n";
    let text = rbr(4, body);
    assert_eq!(counts(&text), (9, 0, 0));
    // what is read is what it was: the limits
    let (s, _) = read(&text);
    assert_eq!(s.banks[0].input_trim_db, 3.0);
    assert_eq!(s.banks[0].compressor.release_ms, 10.0);
    // the release: below -1 is clamped, any other negative is the automatic one
    let release = |v: &str| counts(&rbr(4, &format!("[compressor]\nrelease_ms = {v}\n"))).0;
    assert_eq!(
        ["-5", "-1", "-0.5", "0", "10", "3000"].map(release),
        [1, 0, 0, 1, 0, 1]
    );
    // a mixer channel, and a second instance
    let body = "rack = [\"eq#2\", \"mixer\"]\n[\"eq#2\"]\noutput_db = -40\n\
                [mixer.ch2]\npan = 2\n";
    assert_eq!(counts(&rbr(4, body)).0, 2);
}

#[test]
fn values_of_the_wrong_type_are_counted_and_keep_the_default() {
    let body = "active = 1\ninput_pad = \"yes\"\ncv = 3\ncv_trim = 4\n\
                [eq]\nenabled = \"off\"\noutput_db = \"loud\"\nbands = [1, { freq = true }]\n\
                sub_clean = 5\n[vinyl]\ncartridge = 3\nhiss = nan\n[lfo.lfo1]\nwaveform = 2\n\
                [limiter]\nboost_db = inf\n[stereo]\n[mixer]\n";
    let text = rbr(4, body);
    // `mixer` is not in the default patch: an unknown table there
    assert_eq!(counts(&text), (0, 13, 1));
    let (s, _) = read(&text);
    assert_eq!(s.banks[0], {
        let mut b = read(&rbr(4, "")).0.banks[0];
        b.active = s.banks[0].active;
        // the file has an `lfo` table, so the LFOs are the default ones
        b.lfo = MasterRackSettings::default().lfo;
        b
    });
    assert_eq!(counts(&rbr(4, "eq = 3\n")), (0, 1, 0));
    assert_eq!(counts(&rbr(4, "[eq]\nbands = 3\n")), (0, 1, 0));
    // a seventh band
    let seven = "[[eq.bands]]\n".repeat(7);
    assert_eq!(counts(&rbr(4, &seven)), (0, 1, 0));
}

#[test]
fn unknown_keys_are_counted() {
    let body = "rack = [\"eq\"]\nbogus = 1\n[\"eq#5\"]\nenabled = true\n[\"eq#1\"]\n\
                [splitter]\n[eq]\noutput = 1\n[eq.sub_clean]\ncutof_hz = 30\n\
                [[eq.bands]]\ngain = 1\n[[audio]]\nfrom = \"master_in.mix\"\nto = \"eq.in\"\n\
                gain = 1\n[fixed_cable_colors]\nnowhere = \"blue\"\n";
    // bogus, eq#5, eq#1, splitter, output, cutof_hz, gain, the cable's gain, nowhere
    assert_eq!(counts(&rbr(4, body)), (0, 0, 9));
    // a CV cable's, and a SUB CLEAN table that version 4 does not have
    let body = "[sub_clean]\nenabled = true\n[[cv]]\nfrom = \"lfo1.out1\"\n\
                to = \"eq.band3.freq\"\ndepth = 1\n";
    assert_eq!(counts(&rbr(4, body)), (0, 0, 2));
    // without `rack`, a table of a copy is not read
    assert_eq!(counts(&rbr(2, "[\"eq#2\"]\noutput_db = 1\n")), (0, 0, 1));
    // with `rack`, it is a module dropped, as before
    let (_, r) = read(&rbr(4, "rack = [\"eq\"]\n[\"eq#2\"]\noutput_db = 1\n"));
    assert_eq!((r.modules_dropped, r.unknown_keys), (1, 0));
}

#[test]
fn an_unknown_cable_color_is_automatic_and_counted() {
    let body = "[[audio]]\nfrom = \"master_in.mix\"\nto = \"eq.in\"\ncolor = \"mauve\"\n\
                [[cv]]\nfrom = \"lfo1.out1\"\nto = \"eq.band3.freq\"\ncolor = 3\n\
                [fixed_cable_colors]\nrebirth = \"teal\"\naudio_out = \"blue\"\n";
    let text = rbr(4, &format!("rack = [\"lfo\", \"eq\"]\n{body}"));
    assert_eq!(counts(&text), (0, 3, 0));
}

/// Review of task-221: without `rack` the `audio` tables are not read, so nothing in them is
/// counted.
#[test]
fn audio_tables_of_a_file_without_rack_are_not_counted() {
    let body = "[[audio]]\nfrom = \"master_in.mix\"\nto = \"eq.in\"\ngain = 1\n\
                color = \"mauve\"\n[[audio]]\nfrom = \"nowhere\"\ncolor = 3\n";
    for version in [1, 2, 3, 4] {
        assert_eq!(counts(&rbr(version, body)), (0, 0, 0), "version {version}");
    }
}

/// Review of task-221: a color is counted with a plugged cable only, so a dropped cable is
/// counted once.
#[test]
fn a_dropped_cable_with_a_bad_color_is_counted_once() {
    let cv = "[[cv]]\nfrom = \"lfo1.out1\"\nto = \"eq.band3.freq\"\ncolor = \"mauve\"\n";
    // no such output; the same cable again; a trim that is no number
    let body = format!(
        "rack = [\"lfo\", \"eq\"]\n{cv}{cv}\
         [[cv]]\nfrom = \"lfo1.out9\"\nto = \"eq.band3.q\"\ncolor = \"mauve\"\n\
         [[cv]]\nfrom = \"lfo1.out2\"\nto = \"eq.band3.q\"\ntrim = \"x\"\ncolor = \"mauve\"\n\
         [[audio]]\nfrom = \"master_in.mix\"\nto = \"eq.in\"\ncolor = \"mauve\"\n\
         [[audio]]\nfrom = \"master_in.mix\"\nto = \"eq.in\"\ncolor = \"mauve\"\n\
         [[audio]]\nfrom = \"eq.nope\"\nto = \"master_out.in\"\ncolor = \"mauve\"\n"
    );
    let (_, report) = read(&rbr(4, &body));
    assert_eq!(
        report,
        CableReport {
            dropped: 3,
            audio_dropped: 2,
            // the two cables that are plugged
            values_ignored: 2,
            ..Default::default()
        }
    );
}

#[test]
fn the_status_line_names_what_was_changed_once() {
    let text = rbr(
        4,
        "input_trim_db = 12\ninput_pad = 1\ntypo = 1\n[eq]\nother = 2\n",
    );
    let (_, report) = read(&text);
    assert_eq!(
        loaded_message(Path::new("a.rbr"), &report, true),
        "Master Rack preset loaded: a.rbr (1 value clamped, 1 invalid value ignored, \
         2 unknown keys ignored)"
    );
    let all = CableReport {
        dropped: 1,
        clamped: 1,
        values_clamped: 2,
        values_ignored: 2,
        unknown_keys: 1,
        ..Default::default()
    };
    assert_eq!(
        all.note(),
        "1 CV cable dropped, 1 trim clamped, 2 values clamped, 2 invalid values ignored, \
         1 unknown key ignored"
    );
}

/// Every control of every instance at each end of its range, as the app writes it.
#[test]
fn nothing_is_counted_for_any_control_at_the_ends_of_its_range() {
    let mut rack = default_rack();
    for kind in ModuleKind::MOVABLE {
        for _ in 0..MAX_COPIES {
            // the rack holds 24: the rest is covered by the second pass
            let end = rack.patch.len();
            let _ = rack.insert(kind, end);
        }
    }
    let mut other = default_rack();
    for kind in ModuleKind::MOVABLE.into_iter().rev() {
        for _ in 0..MAX_COPIES {
            let end = other.patch.len();
            let _ = other.insert(kind, end);
        }
    }
    for mut rack in [rack, other] {
        for end in [false, true] {
            for r in params::refs() {
                let p = r.param();
                r.set(&mut rack.banks, if end { p.max } else { p.min });
            }
            let text = to_text_rack(&rack, &RackCvTrims::default());
            let (_, report) = read(&text);
            assert_eq!(report, CableReport::default(), "{end}: {text}");
        }
    }
}

/// Files written by the writers of earlier commits (and the factory presets of each): the
/// fixtures in `fixtures/`, named after the commit.
#[test]
fn nothing_is_counted_for_the_files_of_older_versions() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/rack_file/check/fixtures");
    let mut versions = [0; 5];
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        let (_, report) = read(&text);
        assert_eq!(report, CableReport::default(), "{}", path.display());
        // by lines: a checkout may end them with CR LF
        let version = (1..=4).find(|v| text.lines().any(|l| l == format!("version = {v}")));
        versions[version.expect("a version")] += 1;
    }
    assert!(versions[1..].iter().all(|&n| n > 0), "{versions:?}");
}

#[test]
fn nothing_is_counted_for_the_factory_presets() {
    for p in crate::masterrack::factory_presets() {
        let rack = RackSettings::from_panel(&p.settings);
        let (_, report) = read(&to_text_rack(&rack, &RackCvTrims::default()));
        assert_eq!(report, CableReport::default(), "{}", p.name);
    }
}
