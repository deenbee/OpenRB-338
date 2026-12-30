//! Finding a song in the file browser (task-273), headless: search, subfolders, order, filters,
//! recent files, the rack of a song and the threads that read.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Weak;
use std::time::{Duration, Instant, SystemTime};

use eframe::egui::{self, Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, Vec2};
use orb_ui::browser::{Browser, DateFilter, Mode, Poll, RackFilter, RackLine, SongLine, SortKey};
use orb_ui::rack_file;
use orb_ui::settings::Settings;

struct Harness {
    ctx: egui::Context,
    time: f64,
    size: Vec2,
}

impl Harness {
    fn new() -> Self {
        Self {
            ctx: egui::Context::default(),
            time: 0.0,
            size: Vec2::new(800.0, 600.0),
        }
    }

    fn frame(&mut self, b: &mut Browser, s: &mut Settings, events: Vec<Event>) -> Poll {
        self.time += 0.016;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let mut poll = Poll::Open;
        let ctx = self.ctx.clone();
        let mut out = self.ctx.run_ui(input, |_| poll = b.show(&ctx, s));
        out.textures_delta.clear();
        poll
    }

    fn key_mods(&mut self, b: &mut Browser, s: &mut Settings, k: Key, m: Modifiers) -> Poll {
        let key = |pressed| Event::Key {
            key: k,
            physical_key: Some(k),
            pressed,
            repeat: false,
            modifiers: m,
        };
        let p = self.frame(
            b,
            s,
            vec![Event::ModifiersChanged(m), key(true), key(false)],
        );
        self.frame(b, s, vec![Event::ModifiersChanged(Modifiers::NONE)]);
        p
    }

    fn key(&mut self, b: &mut Browser, s: &mut Settings, k: Key) -> Poll {
        self.key_mods(b, s, k, Modifiers::NONE)
    }

    fn text(&mut self, b: &mut Browser, s: &mut Settings, t: &str) {
        self.frame(b, s, vec![Event::Text(t.to_string())]);
    }

    /// A click on the widget `name`; `times` 2 is a double click.
    fn click(&mut self, b: &mut Browser, s: &mut Settings, name: &str, times: usize) -> Poll {
        self.time += 2.0;
        self.frame(b, s, vec![]);
        self.frame(b, s, vec![]);
        let pos = b.hit(name).unwrap_or_else(|| panic!("no {name}")).center();
        let button = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(b, s, vec![Event::PointerMoved(pos)]);
        let mut poll = Poll::Open;
        for _ in 0..times {
            for pressed in [true, false] {
                let p = self.frame(b, s, vec![button(pressed)]);
                if p != Poll::Open {
                    poll = p;
                }
            }
        }
        poll
    }

    /// Frames until `done`; the longest of them.
    fn until(
        &mut self,
        b: &mut Browser,
        s: &mut Settings,
        done: impl Fn(&Browser) -> bool,
    ) -> Duration {
        let start = Instant::now();
        let mut longest = Duration::ZERO;
        loop {
            let t = Instant::now();
            self.frame(b, s, vec![]);
            longest = longest.max(t.elapsed());
            if done(b) {
                return longest;
            }
            assert!(start.elapsed() < Duration::from_secs(30), "still waiting");
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

fn browser(mode: Mode, dir: &Path) -> (Browser, Settings) {
    let s = Settings::default();
    // a modules folder of the test's own, empty, whatever the environment names
    let none = dir.join("no-modules");
    let b = Browser::new(mode, &s).with_dir(dir);
    (b.with_modules_dir(&none), s)
}

fn files(dir: &Path, names: &[&str]) {
    for n in names {
        let p = dir.join(n);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, b"x").unwrap();
    }
}

fn set_age(path: &Path, days: u64) {
    let t = SystemTime::now() - Duration::from_secs(days * 86_400);
    let f = fs::File::options().write(true).open(path).unwrap();
    f.set_modified(t).unwrap();
}

/// Waits until every thread of `workers` has ended.
fn ended(workers: &[Weak<()>]) {
    let start = Instant::now();
    while workers.iter().any(|w| w.strong_count() > 0) {
        assert!(start.elapsed() < Duration::from_secs(10), "a thread stayed");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn diag_song() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/songs/diag/songs/303_saw_lowcut.rbs")
}

#[test]
fn typing_in_the_search_box_filters_and_esc_empties_it_first() {
    let d = tempfile::tempdir().unwrap();
    files(
        d.path(),
        &[
            "Canción de Ácido.rbs",
            "acid house.rbs",
            "techno.rbs",
            "Ácidos/x.rbs",
            "other/y.rbs",
        ],
    );
    let (mut b, mut s) = browser(Mode::OpenSong, d.path());
    let mut h = Harness::new();
    h.frame(&mut b, &mut s, vec![]);
    h.key_mods(&mut b, &mut s, Key::F, Modifiers::COMMAND);
    h.text(&mut b, &mut s, "acid");
    assert_eq!(b.search(), "acid");
    // folders are searched by name too, and stay first
    assert_eq!(
        b.names(),
        ["Ácidos", "acid house.rbs", "Canción de Ácido.rbs"]
    );
    h.text(&mut b, &mut s, " cancion");
    assert_eq!(b.names(), ["Canción de Ácido.rbs"]);
    // the first Esc empties the box, the second closes the window
    assert_eq!(h.key(&mut b, &mut s, Key::Escape), Poll::Open);
    assert_eq!(b.search(), "");
    assert_eq!(b.names().len(), 5);
    assert_eq!(h.key(&mut b, &mut s, Key::Escape), Poll::Cancelled);
}

#[test]
fn enter_in_the_search_box_selects_then_opens() {
    let d = tempfile::tempdir().unwrap();
    files(d.path(), &["one.rbs", "two.rbs"]);
    let (mut b, mut s) = browser(Mode::OpenSong, d.path());
    let mut h = Harness::new();
    h.frame(&mut b, &mut s, vec![]);
    h.key_mods(&mut b, &mut s, Key::F, Modifiers::COMMAND);
    h.text(&mut b, &mut s, "two");
    assert_eq!(h.key(&mut b, &mut s, Key::Enter), Poll::Open);
    assert_eq!(b.selected_name(), Some("two.rbs"));
    // Enter took the focus from the box no more than the selection did
    h.key_mods(&mut b, &mut s, Key::F, Modifiers::COMMAND);
    assert_eq!(
        h.key(&mut b, &mut s, Key::Enter),
        Poll::Chosen(d.path().join("two.rbs"))
    );
}

#[test]
fn the_search_never_writes_the_name_or_saves() {
    let d = tempfile::tempdir().unwrap();
    files(d.path(), &["old.rbs", "sub/deep.rbs"]);
    let (mut b, mut s) = browser(Mode::SaveSong, d.path());
    b.set_name("new.rbs");
    // a writing mode has no search of the subfolders
    b.set_include_subfolders(true);
    let mut h = Harness::new();
    h.frame(&mut b, &mut s, vec![]);
    assert!(b.hit("subfolders").is_none());
    h.key_mods(&mut b, &mut s, Key::F, Modifiers::COMMAND);
    h.text(&mut b, &mut s, "o");
    assert!(!b.searching_below());
    assert_eq!(b.names(), ["old.rbs"]);
    assert_eq!(b.name(), "new.rbs");
    assert_eq!(h.key(&mut b, &mut s, Key::Enter), Poll::Open);
    assert_eq!(b.name(), "new.rbs");
    assert!(b.pending_overwrite().is_none());
    // a filtered list does not hide from Save that the file exists
    b.set_name("old.rbs");
    b.set_search("nothing");
    assert_eq!(b.accept(&mut s), Poll::Open);
    assert!(b.pending_overwrite().is_some());
}

#[test]
fn subfolders_are_searched_as_they_are_read_and_stop_at_the_limit() {
    let d = tempfile::tempdir().unwrap();
    let big = d.path().join("big");
    fs::create_dir(&big).unwrap();
    for i in 0..5000 {
        fs::File::create(big.join(format!("take {i:04}.rbs"))).unwrap();
    }
    files(
        d.path(),
        &["top take.rbs", "a/b/c/deep take.rbs", "a/other.rbs"],
    );
    let (mut b, mut s) = browser(Mode::OpenSong, d.path());
    let mut h = Harness::new();
    h.frame(&mut b, &mut s, vec![]);
    b.set_search("take");
    assert_eq!(b.names(), ["top take.rbs"]);
    // turning it on only starts the thread
    let t = Instant::now();
    b.set_include_subfolders(true);
    assert!(
        t.elapsed() < Duration::from_millis(500),
        "{:?}",
        t.elapsed()
    );
    let longest = h.until(&mut b, &mut s, |b| b.search_state().done);
    println!(
        "5000 files: all after {:?}, longest frame {longest:?}",
        t.elapsed()
    );
    assert!(
        longest < Duration::from_millis(500),
        "a frame took {longest:?}"
    );
    assert_eq!(b.names().len(), 5002);
    let deep = b
        .entries()
        .into_iter()
        .find(|e| e.name == "deep take.rbs")
        .unwrap();
    assert_eq!(Path::new(&deep.folder), Path::new("a/b/c"));
    assert!(!b.search_state().limited);
    // another text narrows what was read, without reading again
    b.set_search("deep");
    assert!(b.search_state().done);
    assert_eq!(b.names(), ["deep take.rbs"]);
    // the limit, and it is said
    b.set_search("take");
    b.set_search_limit(100);
    h.until(&mut b, &mut s, |b| b.search_state().done);
    assert!(b.search_state().limited);
    assert!(b.names().len() <= 100);
    // an empty box ends the search
    b.set_search("");
    assert!(!b.searching_below());
    assert_eq!(b.names(), ["a", "big", "top take.rbs"]);
}

#[test]
fn a_change_of_folder_or_closing_stops_the_threads() {
    let d = tempfile::tempdir().unwrap();
    files(d.path(), &["a/one.rbs", "b/two.rbs"]);
    let (mut b, mut s) = browser(Mode::OpenSong, d.path());
    let mut h = Harness::new();
    b.set_include_subfolders(true);
    b.set_search("rbs");
    let search = b.workers();
    assert_eq!(search.len(), 1);
    // the new folder starts with an empty box: nothing of the old search shows
    b.go(d.path().join("a"));
    ended(&search);
    assert_eq!(b.search(), "");
    assert_eq!(b.names(), ["one.rbs"]);
    b.set_search("one");
    h.until(&mut b, &mut s, |b| b.search_state().done);
    b.select(0);
    h.until(&mut b, &mut s, |b| b.facts().is_some());
    let both = b.workers();
    assert_eq!(both.len(), 2);
    drop(b);
    ended(&both);
}

#[test]
fn links_to_folders_are_not_followed() {
    let d = tempfile::tempdir().unwrap();
    files(d.path(), &["a/song.rbs"]);
    // `mklink` reads a forward slash as the start of a switch
    let link = d.path().join("a").join("loop");
    #[cfg(unix)]
    std::os::unix::fs::symlink(d.path(), &link).unwrap();
    // a junction needs no right that a test lacks
    #[cfg(windows)]
    assert!(
        std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(&link)
            .arg(d.path())
            .output()
            .unwrap()
            .status
            .success()
    );
    let (mut b, mut s) = browser(Mode::OpenSong, d.path());
    b.set_include_subfolders(true);
    b.set_search("song");
    Harness::new().until(&mut b, &mut s, |b| b.search_state().done);
    assert_eq!(b.names(), ["song.rbs"]);
    // the link is listed as a folder all the same
    b.go(d.path().join("a"));
    assert_eq!(b.names(), ["loop", "song.rbs"]);
    let _ = fs::remove_dir(&link);
}

#[test]
fn a_folder_that_cannot_be_read_is_noted() {
    let d = tempfile::tempdir().unwrap();
    let gone = d.path().join("gone");
    fs::create_dir(&gone).unwrap();
    let (mut b, mut s) = browser(Mode::OpenSong, &gone);
    fs::remove_dir(&gone).unwrap();
    b.set_include_subfolders(true);
    b.set_search("x");
    Harness::new().until(&mut b, &mut s, |b| b.search_state().done);
    assert_eq!(b.search_state().unreadable, 1);
}

#[test]
fn a_click_on_a_heading_sorts_and_the_order_is_kept() {
    let d = tempfile::tempdir().unwrap();
    files(d.path(), &["a.rbs", "b.rbs", "c.rbs", "z/x.rbs"]);
    fs::write(d.path().join("a.rbs"), [0; 30]).unwrap();
    fs::write(d.path().join("b.rbs"), [0; 10]).unwrap();
    fs::write(d.path().join("c.rbs"), [0; 20]).unwrap();
    for (name, days) in [("a.rbs", 2), ("b.rbs", 1), ("c.rbs", 3)] {
        set_age(&d.path().join(name), days);
    }
    let cfg = d.path().join("cfg.toml");
    let mut s = Settings::load_from(&cfg);
    let mut b = Browser::new(Mode::OpenSong, &s).with_dir(d.path());
    let mut h = Harness::new();
    h.frame(&mut b, &mut s, vec![]);
    for (heading, want) in [
        ("sort:name", ["z", "c.rbs", "b.rbs", "a.rbs"]),
        ("sort:name", ["z", "a.rbs", "b.rbs", "c.rbs"]),
        // the newest first, then the oldest first
        ("sort:date", ["z", "b.rbs", "a.rbs", "c.rbs"]),
        ("sort:date", ["z", "c.rbs", "a.rbs", "b.rbs"]),
        ("sort:size", ["z", "a.rbs", "c.rbs", "b.rbs"]),
        ("sort:size", ["z", "b.rbs", "c.rbs", "a.rbs"]),
    ] {
        h.click(&mut b, &mut s, heading, 1);
        assert_eq!(b.names(), want, "{heading}");
    }
    let t = Settings::load_from(&cfg);
    assert_eq!(
        (t.browser_sort, t.browser_sort_desc),
        (SortKey::Size, false)
    );
    for mode in [Mode::OpenSong, Mode::SaveSong] {
        let b = Browser::new(mode, &t).with_dir(d.path());
        assert_eq!(b.names(), ["z", "b.rbs", "c.rbs", "a.rbs"]);
    }
}

#[test]
fn the_date_filter_narrows_files_of_every_mode() {
    let d = tempfile::tempdir().unwrap();
    files(d.path(), &["new.rbs", "old.rbs", "sub/older.rbs"]);
    set_age(&d.path().join("old.rbs"), 40);
    set_age(&d.path().join("sub/older.rbs"), 400);
    let (mut b, mut s) = browser(Mode::OpenSong, d.path());
    b.set_date_filter(DateFilter::Month);
    assert_eq!(b.names(), ["sub", "new.rbs"]);
    // with subfolders, a filter alone searches below
    b.set_include_subfolders(true);
    Harness::new().until(&mut b, &mut s, |b| b.search_state().done);
    assert_eq!(b.names(), ["new.rbs"]);
    b.set_date_filter(DateFilter::Any);
    assert_eq!(b.names(), ["sub", "new.rbs", "old.rbs"]);
}

#[test]
fn songs_with_a_rack_are_marked_and_filtered() {
    let d = tempfile::tempdir().unwrap();
    files(
        d.path(),
        &[
            "plain.rbs",
            "rack.rbs",
            "rack.rbr",
            "Case.rbs",
            "case.RBR",
            "x.rbr/y",
        ],
    );
    files(d.path(), &["x.rbs"]);
    let (mut b, _) = browser(Mode::OpenSong, d.path());
    let marked: Vec<&str> = b
        .entries()
        .into_iter()
        .filter(|e| e.rack)
        .map(|e| e.name.as_str())
        .collect();
    // the rule of opening: `Case.rbr` is `case.RBR` where the file system says so
    let case = rack_file::beside(&d.path().join("Case.rbs")).is_some();
    let want: &[&str] = if case {
        &["Case.rbs", "rack.rbs"]
    } else {
        &["rack.rbs"]
    };
    assert_eq!(marked, want);
    b.set_rack_filter(RackFilter::With);
    let with: Vec<&str> = b.names().into_iter().filter(|n| *n != "x.rbr").collect();
    assert_eq!(with, want);
    b.set_rack_filter(RackFilter::Without);
    assert!(!b.names().contains(&"rack.rbs"));
    assert!(b.names().contains(&"plain.rbs"));
}

/// The facts of the selected song: no rack, a rack, a rack with a module of a newer app, a
/// broken preset.
#[test]
fn the_selected_song_says_what_its_rack_holds() {
    let d = tempfile::tempdir().unwrap();
    for name in ["a.rbs", "b.rbs", "c.rbs", "d.rbs"] {
        fs::copy(diag_song(), d.path().join(name)).unwrap();
    }
    let mut rack = rack_file::default_rack();
    rack.active = true;
    let trims = Default::default();
    rack_file::write_rack(&d.path().join("b.rbr"), &rack, &trims).unwrap();
    rack.active = false;
    let text = rack_file::to_text_rack(&rack, &trims);
    let text = text.replacen(
        "rack = [",
        "rack = [\"sparkle\", \"sparkle#2\", \"eq\", ",
        1,
    );
    assert!(text.contains("sparkle"), "{text}");
    fs::write(d.path().join("c.rbr"), text).unwrap();
    fs::write(d.path().join("d.rbr"), "this is [ not toml").unwrap();
    fs::write(d.path().join("e.rbs"), "not a song").unwrap();

    let (mut b, mut s) = browser(Mode::OpenSong, d.path());
    let mut h = Harness::new();
    let mut facts = |b: &mut Browser, i: usize| {
        b.select(i);
        h.frame(b, &mut s, vec![]);
        h.until(b, &mut s, |b| b.facts().is_some());
        b.facts().unwrap().clone()
    };
    let a = facts(&mut b, 0);
    assert!(
        matches!(a.song, SongLine::Song { bpm, .. } if bpm > 0.0),
        "{a:?}"
    );
    assert_eq!(a.rack, RackLine::None);
    let RackLine::Rack {
        on,
        modules,
        unknown,
        ..
    } = facts(&mut b, 1).rack
    else {
        panic!("b has a rack");
    };
    assert!(on && unknown.is_empty());
    let count = rack_file::default_rack().patch.modules().len();
    assert_eq!(modules.len(), count);
    assert!(modules.iter().any(|m| m == "ORB-EQ1"), "{modules:?}");
    assert!(!modules.iter().any(|m| m.starts_with("MASTER")));
    let RackLine::Rack {
        on,
        modules,
        unknown,
        note,
        ..
    } = facts(&mut b, 2).rack
    else {
        panic!("c has a rack");
    };
    assert!(!on);
    assert_eq!(modules.len(), count);
    assert_eq!(unknown, ["sparkle"]);
    // the two unknown entries are named apart; the repeated EQ is still in the note
    assert!(note.contains("1 module dropped"), "{note}");
    assert!(matches!(facts(&mut b, 3).rack, RackLine::Unreadable(_)));
    assert!(matches!(facts(&mut b, 4).song, SongLine::Unreadable(_)));
    // the broken preset stops nothing: the song opens
    b.select(3);
    let mut s = Settings::default();
    assert_eq!(b.accept(&mut s), Poll::Chosen(d.path().join("d.rbs")));
}

/// A module folder of `id` at `version`, as much of one as a scan looks at.
fn install(dir: &Path, id: &str, name: &str, version: &str) {
    let folder = dir.join(id);
    fs::create_dir_all(&folder).unwrap();
    let text = format!(
        "format = \"orb-module\"\nmanifest = 1\n[module]\nid = \"{id}\"\nname = \"{name}\"\n\
         version = \"{version}\"\nabi = \"1.0\"\nauthor = \"Acme\"\n\
         license = \"GPL-3.0-only\"\nlatency = 0\n[[input]]\nkey = \"in\"\nlabel = \"IN\"\n\
         [[output]]\nkey = \"out\"\nlabel = \"OUT\"\n"
    );
    fs::write(folder.join("module.toml"), text).unwrap();
    fs::write(folder.join("dsp.wasm"), b"\0asm").unwrap();
    fs::write(folder.join("LICENSE"), "free").unwrap();
}

/// The facts of a song whose rack has the third-party modules `ids`, each saved at 1.2.0 as
/// "Saved <id>", with the modules folder at `modules`.
fn third_party_facts(modules: &Path, ids: &[&str]) -> RackLine {
    let d = tempfile::tempdir().unwrap();
    fs::copy(diag_song(), d.path().join("a.rbs")).unwrap();
    let rack: Vec<String> = ids.iter().map(|id| format!("\"{id}\"")).collect();
    let mut text = format!(
        "format = \"OpenRB-F38 Master Rack\"\nversion = 5\nrack = [{}]\n",
        rack.join(", ")
    );
    for id in ids {
        text += &format!("[\"{id}\"]\nname = \"Saved {id}\"\nmodule_version = \"1.2.0\"\n");
    }
    fs::write(d.path().join("a.rbr"), text).unwrap();
    let (b, mut s) = browser(Mode::OpenSong, d.path());
    let mut b = b.with_modules_dir(modules);
    let mut h = Harness::new();
    b.select(0);
    h.frame(&mut b, &mut s, vec![]);
    h.until(&mut b, &mut s, |b| b.facts().is_some());
    b.facts().unwrap().rack.clone()
}

/// task-276: the third-party modules of a rack that are installed are listed by name, and the
/// others are told apart.
#[test]
fn the_facts_tell_which_third_party_modules_are_installed() {
    let m = tempfile::tempdir().unwrap();
    install(m.path(), "acme.echo", "Tape Echo", "1.4.0");
    install(m.path(), "acme.newer", "Newer", "2.0.1");
    install(m.path(), "acme.broken", "Broken", "1.2.0");
    fs::remove_file(m.path().join("acme.broken/dsp.wasm")).unwrap();
    let ids = ["acme.echo", "acme.newer", "acme.broken", "acme.gone"];
    let RackLine::Rack {
        modules,
        missing,
        folder_error,
        note,
        ..
    } = third_party_facts(m.path(), &ids)
    else {
        panic!("a rack");
    };
    assert_eq!(modules[0], "Tape Echo");
    assert_eq!(modules.len(), 4);
    let got: Vec<_> = missing
        .iter()
        .map(|(name, m)| (name.as_str(), m.id.as_str(), m.installed))
        .collect();
    assert_eq!(
        got,
        [
            ("Saved acme.newer", "acme.newer", Some((2, 0, 1))),
            ("Saved acme.broken", "acme.broken", Some((1, 2, 0))),
            ("Saved acme.gone", "acme.gone", None),
        ]
    );
    assert_eq!(folder_error, None);
    // the warnings say it, so the note does not say it again
    assert_eq!(note, "");
}

/// A modules folder that is not there holds nothing and is not made.
#[test]
fn a_modules_folder_that_is_not_there_is_not_made() {
    let m = tempfile::tempdir().unwrap();
    let at = m.path().join("modules");
    let RackLine::Rack {
        missing,
        folder_error,
        ..
    } = third_party_facts(&at, &["acme.echo"])
    else {
        panic!("a rack");
    };
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0].1.installed, None);
    assert_eq!(folder_error, None);
    assert!(!at.exists());
}

/// A file where the folder should be: the modules are not said to be missing.
#[test]
fn a_modules_folder_that_cannot_be_read_says_nothing_of_the_modules() {
    let m = tempfile::tempdir().unwrap();
    let at = m.path().join("modules");
    fs::write(&at, "a file").unwrap();
    let RackLine::Rack {
        missing,
        folder_error,
        note,
        ..
    } = third_party_facts(&at, &["acme.echo"])
    else {
        panic!("a rack");
    };
    let error = folder_error.expect("the folder's error");
    assert!(error.contains("cannot read the modules folder"), "{error}");
    assert!(missing.is_empty(), "{missing:?}");
    assert_eq!(note, "");
}

#[test]
fn keys_sort_by_each_column_and_reverse_it() {
    let d = tempfile::tempdir().unwrap();
    for (name, len) in [("a.rbs", 30), ("b.rbs", 10), ("c.rbs", 20)] {
        fs::write(d.path().join(name), vec![0; len]).unwrap();
    }
    for (name, age) in [("a.rbs", 2), ("b.rbs", 1), ("c.rbs", 3)] {
        let at = SystemTime::now() - Duration::from_secs(age * 86400);
        let file = fs::File::options().write(true).open(d.path().join(name));
        file.unwrap().set_modified(at).unwrap();
    }
    let mut s = Settings {
        last_song_dir: Some(d.path().to_path_buf()),
        ..Settings::default()
    };
    let mut h = Harness::new();
    let mut b = Browser::new(Mode::OpenSong, &s);
    h.frame(&mut b, &mut s, vec![]);
    assert_eq!(b.names(), ["a.rbs", "b.rbs", "c.rbs"]);
    for (key, by, first, again) in [
        (Key::Num1, SortKey::Name, ["c", "b", "a"], ["a", "b", "c"]),
        (Key::Num2, SortKey::Date, ["b", "a", "c"], ["c", "a", "b"]),
        (Key::Num3, SortKey::Size, ["a", "c", "b"], ["b", "c", "a"]),
    ] {
        for want in [first, again] {
            h.key_mods(&mut b, &mut s, key, Modifiers::COMMAND);
            let want = want.map(|n| format!("{n}.rbs"));
            assert_eq!(b.names(), want, "{by:?}");
            assert_eq!(b.sort().0, by);
            assert_eq!(s.browser_sort, by);
        }
    }
}

#[test]
fn today_follows_the_day_while_the_window_is_open() {
    let d = tempfile::tempdir().unwrap();
    fs::write(d.path().join("new.rbs"), b"x").unwrap();
    let s = Settings {
        last_song_dir: Some(d.path().to_path_buf()),
        ..Settings::default()
    };
    let mut b = Browser::new(Mode::OpenSong, &s);
    b.set_date_filter(DateFilter::Today);
    assert_eq!(b.names(), ["new.rbs"]);
    let today = chrono::Local::now().date_naive();
    b.follow_date(today.succ_opt().unwrap());
    assert!(b.names().is_empty());
    b.follow_date(today);
    assert_eq!(b.names(), ["new.rbs"]);
}

#[test]
fn type_ahead_ignores_accents() {
    let d = tempfile::tempdir().unwrap();
    for name in ["alpha.rbs", "Éclair.rbs", "zulu.rbs"] {
        fs::write(d.path().join(name), b"x").unwrap();
    }
    let s = Settings {
        last_song_dir: Some(d.path().to_path_buf()),
        ..Settings::default()
    };
    let mut b = Browser::new(Mode::OpenSong, &s);
    b.type_ahead("ec");
    assert_eq!(b.selected_name(), Some("Éclair.rbs"));
}

/// The app the tests build reads and writes no settings file: nothing reaches the user's.
#[test]
fn the_app_of_the_tests_has_no_settings_file() {
    let app = orb_ui::app::App::new(orb_ui::model::Panel::new(), None);
    assert!(app.settings.file.is_none());
}

#[test]
fn walking_the_list_reads_the_song_it_stops_on() {
    let d = tempfile::tempdir().unwrap();
    for i in 0..30 {
        fs::copy(diag_song(), d.path().join(format!("{i:02}.rbs"))).unwrap();
    }
    fs::write(d.path().join("29.rbs"), "not a song").unwrap();
    let (mut b, mut s) = browser(Mode::OpenSong, d.path());
    let mut h = Harness::new();
    h.frame(&mut b, &mut s, vec![]);
    for _ in 0..30 {
        h.key(&mut b, &mut s, Key::ArrowDown);
    }
    assert_eq!(b.selected_name(), Some("29.rbs"));
    h.until(&mut b, &mut s, |b| b.facts().is_some());
    // only the last one's facts are taken
    assert!(matches!(b.facts().unwrap().song, SongLine::Unreadable(_)));
}

#[test]
fn recent_files_are_listed_when_they_are_still_there() {
    let d = tempfile::tempdir().unwrap();
    files(d.path(), &["here/kept.rbs", "start/other.rbs"]);
    let mut s = Settings::default();
    let kept = d.path().join("here/kept.rbs");
    s.note_recent_file(&d.path().join("here/gone.rbs"));
    s.note_recent_file(&kept);
    let start = d.path().join("start");
    let mut b = Browser::new(Mode::OpenSong, &s).with_dir(&start);
    let mut h = Harness::new();
    h.frame(&mut b, &mut s, vec![]);
    assert!(b.hit("recent_file:gone.rbs").is_none());
    // a click shows it in its folder, a filter that would hide it is lifted
    b.set_date_filter(DateFilter::Today);
    set_age(&kept, 10);
    h.click(&mut b, &mut s, "recent_file:kept.rbs", 1);
    assert_eq!(b.dir(), d.path().join("here"));
    assert_eq!(b.selected_name(), Some("kept.rbs"));
    // a double click opens it
    b.go(start.clone());
    assert_eq!(
        h.click(&mut b, &mut s, "recent_file:kept.rbs", 2),
        Poll::Chosen(kept.clone())
    );
    // gone while the window is open: no harm
    let mut b = Browser::new(Mode::OpenSong, &s).with_dir(&start);
    h.frame(&mut b, &mut s, vec![]);
    fs::remove_file(&kept).unwrap();
    assert_eq!(
        h.click(&mut b, &mut s, "recent_file:kept.rbs", 2),
        Poll::Open
    );
    // only File > Open lists them
    let mut b = Browser::new(Mode::SaveSong, &s).with_dir(&start);
    h.frame(&mut b, &mut s, vec![]);
    assert!(b.hit("recent_file:kept.rbs").is_none());
}

#[test]
fn the_window_fits_the_smallest_size_and_long_names_push_no_column() {
    let d = tempfile::tempdir().unwrap();
    files(d.path(), &["short.rbs"]);
    let long = format!("{}.rbs", "a very long song name ".repeat(8));
    let e = tempfile::tempdir().unwrap();
    files(e.path(), &[&long]);
    // half the panel, the menu bar above it
    let smallest = Vec2::new(312.0, 277.0);
    for mode in [
        Mode::OpenSong,
        Mode::SaveSong,
        Mode::Export,
        Mode::ChooseMod,
    ] {
        for size in [smallest, Vec2::new(624.0, 532.0), Vec2::new(1400.0, 900.0)] {
            let columns = |dir: &Path| {
                let (mut b, mut s) = browser(mode, dir);
                let mut h = Harness::new();
                h.size = size;
                for _ in 0..4 {
                    h.frame(&mut b, &mut s, vec![]);
                }
                let dialog = b.hit("dialog").unwrap();
                let screen = Rect::from_min_size(Pos2::ZERO, size);
                assert!(screen.contains_rect(dialog), "{mode:?} {size} {dialog}");
                let ok = b.hit("button:accept").unwrap();
                assert!(dialog.contains_rect(ok), "{mode:?} {size} {ok}");
                ["sort:name", "sort:date", "sort:size"].map(|h| b.hit(h).unwrap())
            };
            assert_eq!(columns(d.path()), columns(e.path()), "{mode:?} {size}");
        }
    }
}

#[test]
fn the_grip_resizes_and_the_size_is_kept() {
    let d = tempfile::tempdir().unwrap();
    files(d.path(), &["a.rbs"]);
    let cfg = d.path().join("cfg.toml");
    let mut s = Settings::load_from(&cfg);
    let mut b = Browser::new(Mode::OpenSong, &s).with_dir(d.path());
    let mut h = Harness::new();
    h.size = Vec2::new(1200.0, 900.0);
    for _ in 0..3 {
        h.frame(&mut b, &mut s, vec![]);
    }
    let before = b.hit("dialog").unwrap();
    let from = b.hit("grip").unwrap().center();
    let to = from + Vec2::new(60.0, 40.0);
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    h.frame(&mut b, &mut s, vec![Event::PointerMoved(from)]);
    h.frame(&mut b, &mut s, vec![button(from, true)]);
    h.frame(&mut b, &mut s, vec![Event::PointerMoved(to)]);
    h.frame(&mut b, &mut s, vec![button(to, false)]);
    for _ in 0..3 {
        h.frame(&mut b, &mut s, vec![]);
    }
    let after = b.hit("dialog").unwrap();
    assert!(after.width() > before.width() + 60.0, "{before} {after}");
    assert!(after.height() > before.height() + 40.0, "{before} {after}");
    let t = Settings::load_from(&cfg);
    assert_eq!(t.browser_width, s.browser_width);
    assert!(t.browser_width.is_some() && t.browser_height.is_some());
}
