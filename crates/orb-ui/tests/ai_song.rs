//! The AI Song window (task-232), headless: Generate builds the prompt with the idea, a valid
//! answer opens as a new song (after the unsaved-changes prompt), a broken one opens nothing and
//! lists its problems, and the correction prompt holds them. The clipboard is the app's memory
//! sink (`App::capture_clipboard`), so no test touches the system clipboard or opens a window.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use eframe::egui::{self, Event, Key, Modifiers, Pos2, RawInput, Rect, Vec2};
use orb_engine::samples::SampleSet;
use orb_engine::tables::Tables;
use orb_player::Audio;
use orb_ui::ai_song::Outcome;
use orb_ui::app::App;
use orb_ui::browser::Mode;
use orb_ui::layout::{PANEL_H, PANEL_W};
use orb_ui::link::Link;
use orb_ui::menu::{Answer, Cmd, MENU_H};
use orb_ui::model::Panel;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn tables() -> Arc<Tables> {
    static T: OnceLock<Arc<Tables>> = OnceLock::new();
    T.get_or_init(|| Arc::new(Tables::new())).clone()
}

fn samples() -> Arc<SampleSet> {
    rbm::standard::builtin_samples()
}

struct Harness {
    ctx: egui::Context,
    app: App,
    _audio: Audio,
    time: f64,
}

impl Harness {
    fn new() -> Self {
        let ctx = egui::Context::default();
        egui_extras::install_image_loaders(&ctx);
        let (link, audio) = Link::new(tables(), Some(samples()));
        let mut app = App::with_link(Panel::new(), link, None);
        app.samples = Some(samples());
        app.menu = true;
        app.capture_clipboard();
        let mut h = Self {
            ctx,
            app,
            _audio: audio,
            time: 0.0,
        };
        h.frame();
        h
    }

    /// A frame of the window with the menu bar.
    fn frame(&mut self) -> String {
        self.time += 0.016;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(
                Pos2::ZERO,
                Vec2::new(PANEL_W, PANEL_H + MENU_H),
            )),
            time: Some(self.time),
            events: vec![Event::ModifiersChanged(Modifiers::NONE)],
            ..Default::default()
        };
        let app = &mut self.app;
        let mut out = self.ctx.run_ui(input, |ui| app.show(ui));
        out.textures_delta.clear();
        format!("{:?}", out.shapes)
    }

    /// A key press and release with `mods` held, each in a frame of the window.
    fn key(&mut self, key: Key, mods: Modifiers) {
        for pressed in [true, false] {
            self.time += 0.016;
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(
                    Pos2::ZERO,
                    Vec2::new(PANEL_W, PANEL_H + MENU_H),
                )),
                time: Some(self.time),
                events: vec![
                    Event::ModifiersChanged(mods),
                    Event::Key {
                        key,
                        physical_key: Some(key),
                        pressed,
                        repeat: false,
                        modifiers: mods,
                    },
                ],
                ..Default::default()
            };
            let app = &mut self.app;
            let mut out = self.ctx.run_ui(input, |ui| app.show(ui));
            out.textures_delta.clear();
        }
        self.frame();
    }
}

fn example(name: &str) -> String {
    std::fs::read_to_string(root().join("tests/ai_song").join(name)).unwrap()
}

/// A broken answer: a tempo out of range.
fn broken() -> String {
    let text = example("acid_loop.orb.json");
    assert!(text.contains("\"tempo\": 128"));
    text.replace("\"tempo\": 128", "\"tempo\": 900")
}

#[test]
fn the_menu_opens_the_window_and_it_draws() {
    let mut h = Harness::new();
    assert!(!h.app.ai.open);
    h.app.command(Cmd::AiSong);
    assert!(h.app.ai.open);
    h.frame();
    let shapes = h.frame();
    for label in [
        "Your idea",
        "Start from the open song",
        "Generate",
        "Copy",
        "Save...",
        "Import",
        "Open...",
    ] {
        assert!(shapes.contains(label), "the window has no {label:?}");
    }
    // a broken answer draws its problems and the correction button
    h.app.ai.answer = broken();
    h.app.ai_import();
    h.frame();
    let shapes = h.frame();
    assert!(shapes.contains("Copy correction for the AI"));
    assert!(shapes.contains("tempo"));
}

#[test]
fn generate_builds_the_prompt_with_the_idea() {
    let mut h = Harness::new();
    h.app.ai.idea = "Slow dub techno, 90 BPM, 303 with long filter sweeps".into();
    h.app.ai_generate();
    let p = h.app.ai.prompt.clone().expect("a prompt");
    assert!(p.contains("<<<IDEA\nSlow dub techno, 90 BPM, 303 with long filter sweeps\nIDEA>>>"));
    assert!(!p.contains("<<<SONG"));
    // Copy and Save... give that text
    h.app.ai_copy_prompt();
    assert_eq!(h.app.copied_texts(), std::slice::from_ref(&p));
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("prompt.txt");
    h.app.ai_save_prompt(&file);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), p);
    // "Start from the open song" adds the open song
    h.app.ai.use_current = true;
    h.app.ai_generate();
    let p = h.app.ai.prompt.clone().unwrap();
    assert!(p.contains("<<<SONG\n") && p.contains("\nSONG>>>"));
    assert!(p.contains("\"format\": \"orb-song\""));
}

#[test]
fn a_valid_answer_opens_as_a_new_song() {
    let dir = tempfile::tempdir().unwrap();
    let mut h = Harness::new();
    h.app.ai.answer = example("acid_loop.orb.json");
    h.app.ai_import();
    assert!(h.app.errors.is_empty(), "{:?}", h.app.errors);
    assert_eq!(h.app.ai.outcome, Outcome::Opened);
    assert_eq!(h.app.ai.errors(), 0);
    // a song nobody saved: no file, modified, and no rack file written anywhere
    assert!(h.app.doc.path.is_none());
    assert!(h.app.doc.modified);
    assert_eq!(h.app.doc.source.glob.tempo, 128_000);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    h.app.command(Cmd::AiSong);
    h.frame();
}

#[test]
fn a_fenced_answer_with_text_around_it_imports() {
    let mut h = Harness::new();
    h.app.ai.answer = format!(
        "Sure! Here is your song:\n\n```json\n{}\n```\n\nHave fun, and tell me what to change.",
        example("acid_loop.orb.json")
    );
    h.app.ai_import();
    assert_eq!(h.app.ai.outcome, Outcome::Opened);
    assert_eq!(h.app.doc.source.glob.tempo, 128_000);
}

#[test]
fn a_modified_song_asks_before_the_import_opens() {
    let mut h = Harness::new();
    h.app.doc.modified = true;
    h.app.ai.answer = example("acid_loop.orb.json");
    h.app.ai_import();
    // nothing opened yet: the prompt waits
    assert!(h.app.prompting());
    assert_eq!(h.app.doc.source.glob.tempo, rbs::Song::empty().glob.tempo);
    h.frame();
    h.app.answer(Answer::Cancel);
    assert_eq!(h.app.ai.outcome, Outcome::Cancelled);
    assert_eq!(h.app.doc.source.glob.tempo, rbs::Song::empty().glob.tempo);
    assert!(h.app.doc.modified);
    // again, and Don't Save opens it
    h.app.ai_import();
    assert!(h.app.prompting());
    h.app.answer(Answer::DontSave);
    assert_eq!(h.app.ai.outcome, Outcome::Opened);
    assert_eq!(h.app.doc.source.glob.tempo, 128_000);
}

#[test]
fn a_broken_answer_opens_nothing_and_lists_its_problems() {
    let mut h = Harness::new();
    let before = h.app.doc.source.glob.tempo;
    let answer = broken();
    h.app.ai.answer = answer.clone();
    h.app.ai_import();
    assert_eq!(h.app.ai.outcome, Outcome::Failed);
    assert!(!h.app.prompting());
    assert_eq!(h.app.doc.source.glob.tempo, before);
    assert!(!h.app.doc.modified);
    assert!(h.app.ai.errors() >= 1);
    let p = h.app.ai.problems[0].clone();
    assert_eq!(p.path, "tempo");
    // the correction prompt holds the problems and the answer
    h.app.ai_copy_correction();
    let text = h.app.copied_texts().last().cloned().expect("a correction");
    assert!(text.contains(&format!("- [error] {}", p.path)), "{text}");
    assert!(text.contains(&p.expected), "{text}");
    assert!(text.contains("\"tempo\": 900"));
    assert!(text.contains(answer.trim()));
    // the answer stays in the box for the next try
    assert_eq!(h.app.ai.answer, answer);
    // a malformed answer is one error too
    h.app.ai.answer = "{ \"format\": ".into();
    h.app.ai_import();
    assert_eq!(h.app.ai.outcome, Outcome::Failed);
    assert_eq!(h.app.ai.problems.len(), 1);
    assert_eq!(h.app.ai.problems[0].path, "$");
}

#[test]
fn open_reads_an_answer_file_and_file_open_takes_an_ai_song() {
    let dir = tempfile::tempdir().unwrap();
    let good = dir.path().join("good.orb.json");
    std::fs::write(&good, example("acid_loop.orb.json")).unwrap();
    let bad = dir.path().join("bad.orb.json");
    std::fs::write(&bad, broken()).unwrap();

    // File > Open of an .orb.json: the same import
    let mut h = Harness::new();
    h.app.open_song(&good);
    assert!(h.app.errors.is_empty(), "{:?}", h.app.errors);
    assert_eq!(h.app.ai.outcome, Outcome::Opened);
    assert!(h.app.doc.path.is_none(), "the song is not the file");
    assert_eq!(h.app.doc.source.glob.tempo, 128_000);

    // a broken one: nothing opens, the window opens with the problems
    let mut h = Harness::new();
    h.app.open_song(&bad);
    assert!(h.app.errors.is_empty(), "{:?}", h.app.errors);
    assert!(h.app.ai.open);
    assert_eq!(h.app.ai.outcome, Outcome::Failed);
    assert_eq!(h.app.ai.problems[0].path, "tempo");
    assert_eq!(h.app.doc.source.glob.tempo, rbs::Song::empty().glob.tempo);

    // the browser lists .orb.json for Open, and .json (not .rbs) for the answer
    std::fs::write(dir.path().join("a.rbs"), b"x").unwrap();
    let settings = orb_ui::settings::Settings::default();
    let b = orb_ui::browser::Browser::new(Mode::OpenSong, &settings).with_dir(dir.path());
    assert_eq!(b.names(), ["a.rbs", "bad.orb.json", "good.orb.json"]);
    let b = orb_ui::browser::Browser::new(Mode::OpenAnswer, &settings).with_dir(dir.path());
    assert_eq!(b.names(), ["bad.orb.json", "good.orb.json"]);
}

#[test]
fn copy_and_clipboard_do_nothing_before_there_is_something_to_copy() {
    // the clipboard sink is memory: copying nothing (no prompt yet) does nothing
    let mut h = Harness::new();
    h.app.ai_copy_prompt();
    h.app.ai_copy_correction();
    assert!(h.app.copied_texts().is_empty());
}

#[test]
fn escape_closes_the_window_and_its_text_stays() {
    let mut h = Harness::new();
    h.app.command(Cmd::AiSong);
    h.frame();
    h.app.ai.idea = "Dub techno".into();
    h.app.ai.answer = broken();
    h.app.ai_import();
    h.frame();
    assert!(h.app.ai.open);
    h.key(Key::Escape, Modifiers::NONE);
    assert!(!h.app.ai.open);
    assert_eq!(h.app.ai.idea, "Dub techno");
    assert_eq!(h.app.ai.answer, broken());
    assert_eq!(h.app.ai.outcome, Outcome::Failed);
    // opened again, it has its text
    h.app.command(Cmd::AiSong);
    h.frame();
    assert!(h.app.ai.open);
    assert_eq!(h.app.ai.idea, "Dub techno");
}

#[test]
fn the_panel_copy_and_paste_shortcuts_work_with_no_text_box_focused() {
    let mut h = Harness::new();
    h.app.command(Cmd::AiSong);
    h.frame();
    assert!(!h.ctx.text_edit_focused());
    assert!(
        h.app
            .status
            .as_deref()
            .is_none_or(|s| !s.starts_with("Copied"))
    );
    h.key(Key::C, Modifiers::COMMAND);
    let status = h.app.status.clone().unwrap_or_default();
    assert!(status.starts_with("Copied Pattern"), "{status:?}");
    // the window's own Copy was not involved
    assert!(h.app.copied_texts().is_empty());
    assert!(!h.app.doc.modified);
    h.key(Key::V, Modifiers::COMMAND);
    assert!(h.app.doc.modified, "Paste did nothing");
    let status = h.app.status.clone().unwrap_or_default();
    assert!(status.starts_with("Pasted"), "{status:?}");
}

#[test]
fn an_import_without_a_player_says_so_and_clears_nothing_half_done() {
    let mut app = App::with_settings(Panel::new(), None, orb_ui::settings::Settings::default());
    app.ai.answer = example("acid_loop.orb.json");
    app.ai_import();
    assert_eq!(app.ai.outcome, Outcome::Failed);
    assert!(
        app.errors.iter().any(|e| e.contains("no player")),
        "{:?}",
        app.errors
    );
    assert!(!app.doc.modified);
}
