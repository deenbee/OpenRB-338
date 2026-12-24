//! The repaint rule (task-153, docs/ui_spec.md section 16): the window repaints at the meter
//! rate while the engine's side of the panel moves (`Link::moving`) and not at all otherwise.

use std::sync::Arc;
use std::time::Duration;

use eframe::egui::{self, Pos2, RawInput, Rect, Vec2};
use orb_engine::tables::Tables;
use orb_player::output::Health;
use orb_player::{Audio, CALL_FRAMES};
use orb_ui::app::App;
use orb_ui::layout::{PANEL_H, PANEL_W};
use orb_ui::link::Link;
use orb_ui::menu::MENU_H;
use orb_ui::model::Panel;

/// Runs `n` engine calls of the audio callback.
fn calls(audio: &mut Audio, n: usize) {
    let mut out = vec![0i16; 2 * CALL_FRAMES];
    for _ in 0..n {
        audio.render_i16(&mut out);
    }
}

/// A link on the new empty song with the built-in kit, as File > New makes it, after two
/// engine calls.
fn new_song() -> (Link, Audio, Panel) {
    let samples = Some(rbm::standard::builtin_samples());
    let (mut link, mut audio) = Link::new(Arc::new(Tables::new()), samples.clone());
    let mut panel = Panel::new();
    link.load_new(samples, &mut panel);
    calls(&mut audio, 2);
    (link, audio, panel)
}

#[test]
fn the_link_moves_while_playing_and_until_the_engine_took_the_commands() {
    let (mut link, mut audio, mut panel) = new_song();
    link.sync(&mut panel);
    // the first look at the gain-reduction LEDs counts as a change
    link.moving(&panel);
    assert!(!link.moving(&panel), "stopped, silent, nothing sent");

    panel.press("transport.play", 0.0);
    link.sync(&mut panel);
    assert!(link.moving(&panel), "Play sent, not yet in the snapshot");
    calls(&mut audio, 2);
    link.sync(&mut panel);
    assert!(panel.transport.playing);
    assert!(link.moving(&panel), "playing");

    panel.press("transport.stop", 0.0);
    link.sync(&mut panel);
    calls(&mut audio, 2);
    link.sync(&mut panel);
    assert!(!panel.transport.playing);
    // the empty song is silent: no meter is lit once stopped
    link.moving(&panel);
    assert!(!link.moving(&panel), "stopped again");
}

/// The repaint the app asks for after a frame (Duration::MAX: none).
fn repaint_after(ctx: &egui::Context, app: &mut App, t: f64) -> Duration {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(PANEL_W, PANEL_H))),
        time: Some(t),
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |ui| app.show(ui));
    out.textures_delta.clear();
    out.viewport_output
        .get(&egui::ViewportId::ROOT)
        .map_or(Duration::MAX, |v| v.repaint_delay)
}

#[test]
fn a_still_panel_asks_for_no_repaint() {
    let ctx = egui::Context::default();
    egui_extras::install_image_loaders(&ctx);
    let (link, _audio, panel) = new_song();
    // no audio stream (`App::audio_health` None): the snapshot never moves, so the panel
    // does not wait for it
    let mut app = App::with_link(panel, link, None);
    let mut last = Duration::ZERO;
    for i in 0..6 {
        last = repaint_after(&ctx, &mut app, i as f64);
    }
    assert!(last > Duration::from_secs(60), "{last:?}");
}

#[test]
fn a_full_queue_that_nobody_drains_lets_the_window_go_idle() {
    let ctx = egui::Context::default();
    egui_extras::install_image_loaders(&ctx);
    // no audio stream, and the callback never runs again: the player's queue fills up and
    // the rest of the commands wait in the link's backlog (task-186)
    let (mut link, _audio, panel) = new_song();
    let pattern = link.pattern_bytes(0, 0).expect("the first pattern");
    for _ in 0..orb_player::COMMANDS + 10 {
        link.set_pattern(0, 0, &pattern);
    }
    let mut app = App::with_link(panel, link, None);
    let mut last = Duration::ZERO;
    for i in 0..10 {
        last = repaint_after(&ctx, &mut app, i as f64);
    }
    assert!(last > Duration::from_secs(60), "{last:?}");
}

/// An app on `link` with a working audio stream (a healthy `Health`), whose callback the test
/// runs itself.
fn sounding(link: Link, panel: Panel) -> App {
    let mut app = App::with_link(panel, link, None);
    app.audio_health = Some(Health::started());
    app
}

#[test]
fn a_stopped_sounding_panel_asks_for_no_repaint_and_a_playing_one_does() {
    let ctx = egui::Context::default();
    egui_extras::install_image_loaders(&ctx);
    let (link, mut audio, panel) = new_song();
    let mut app = sounding(link, panel);
    let mut last = Duration::ZERO;
    for i in 0..6 {
        calls(&mut audio, 1);
        last = repaint_after(&ctx, &mut app, i as f64);
    }
    assert!(last > Duration::from_secs(60), "stopped: {last:?}");

    app.panel.press("transport.play", 6.0);
    // Play sent: the frame waits for the snapshot to show it
    let d = repaint_after(&ctx, &mut app, 6.0);
    assert_eq!(d, orb_ui::app::METER_FRAME, "sent");
    for i in 0..4 {
        calls(&mut audio, 1);
        let d = repaint_after(&ctx, &mut app, 7.0 + i as f64);
        assert_eq!(d, orb_ui::app::METER_FRAME, "playing");
    }
    assert!(app.panel.transport.playing);
}

#[test]
fn the_panel_follows_a_playing_song_frame_by_frame() {
    let ctx = egui::Context::default();
    egui_extras::install_image_loaders(&ctx);
    let (mut link, mut audio, mut panel) = new_song();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let song = orb_ui::session::load_song(&root.join("tests/songs/shipped/Trakka Rekka.rbs"))
        .expect("the song opens");
    link.load(&song, Some(rbm::standard::builtin_samples()), &mut panel)
        .unwrap();
    calls(&mut audio, 2);
    let mut app = sounding(link, panel);
    repaint_after(&ctx, &mut app, 0.0);
    app.panel.press("transport.play", 0.0);
    // a frame each 33 ms of audio (about 1.4 engine calls of 1024 frames), for 3 s
    let (mut positions, mut steps, mut lit) = (vec![], vec![], 0);
    let mut sent = 0.0;
    for f in 0..90 {
        let due = (f as f64 + 1.0) * 0.033 * 44100.0 / CALL_FRAMES as f64;
        while sent < due {
            calls(&mut audio, 1);
            sent += 1.0;
        }
        let d = repaint_after(&ctx, &mut app, f as f64 * 0.033);
        // (the first frames of a loaded song may ask egui for more: a new texture, the title)
        assert!(d <= orb_ui::app::METER_FRAME, "{d:?}");
        positions.push(app.panel.transport.position);
        steps.push(app.panel.playing_step909);
        lit += app.panel.meters.values().any(|&m| m > 0) as usize;
    }
    // the song position moves forward (song mode, no loop back in 3 s)
    assert!(positions.windows(2).all(|w| w[0] <= w[1]), "{positions:?}");
    assert!(positions.last() > positions.first());
    // the 909's running light takes each sixteenth: at 139 BPM, 9.3 a second
    let changes = steps.windows(2).filter(|w| w[0] != w[1]).count();
    assert!(changes >= 20, "{changes} changes: {steps:?}");
    assert!(lit > 60, "the meters show the sound in {lit} of 90 frames");
}

#[test]
fn a_lit_303_note_repaints_when_it_goes_out() {
    let ctx = egui::Context::default();
    egui_extras::install_image_loaders(&ctx);
    let mut app = App::new(Panel::new(), None);
    for i in 0..4 {
        repaint_after(&ctx, &mut app, i as f64);
    }
    // pitch mode on, then a key: the note's LED is lit for a moment
    app.panel.press("tb303_1.pitch_button", 4.0);
    app.panel.press("tb303_1.key4", 4.0);
    let t = app.panel.next_change(4.0).expect("the flash ends");
    assert!(t > 4.0);
    let d = repaint_after(&ctx, &mut app, 4.0);
    assert!(
        d <= Duration::from_secs_f64(t - 4.0) + Duration::from_millis(1),
        "{d:?}"
    );
}

// ---- a replaced song is drawn without any input (task-186) ----------------------------------

/// The app driven as eframe drives it: after the frame that had the input, a frame runs only
/// when the last one asked for it, and the audio callback runs for the time that passed.
struct Screen {
    ctx: egui::Context,
    app: App,
    audio: Audio,
    time: f64,
    /// Seconds of audio due and not rendered yet.
    due: f64,
    /// The shapes of the last frame: what is on the screen.
    shown: Vec<egui::epaint::ClippedShape>,
    wait: Duration,
}

impl Screen {
    /// An app with the menu bar on a shipped song, so that a new song moves the controls, its
    /// window settled.
    fn new() -> Self {
        let ctx = egui::Context::default();
        egui_extras::install_image_loaders(&ctx);
        let (mut link, mut audio, mut panel) = new_song();
        link.load(
            &shipped_song(),
            Some(rbm::standard::builtin_samples()),
            &mut panel,
        )
        .unwrap();
        calls(&mut audio, 2);
        let mut app = sounding(link, panel);
        app.menu = true;
        app.samples = Some(rbm::standard::builtin_samples());
        let mut s = Self {
            ctx,
            app,
            audio,
            time: 0.0,
            due: 0.0,
            shown: Vec::new(),
            wait: Duration::ZERO,
        };
        s.frame(vec![]);
        s.settle();
        s
    }

    fn frame(&mut self, events: Vec<egui::Event>) {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(
                Pos2::ZERO,
                Vec2::new(PANEL_W, PANEL_H + MENU_H),
            )),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        let mut out = self.ctx.run_ui(input, |ui| app.show(ui));
        out.textures_delta.clear();
        self.wait = out
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .map_or(Duration::MAX, |v| v.repaint_delay);
        self.shown = out.shapes;
    }

    /// `dt` seconds pass: the audio callback runs as often as it would.
    fn pass(&mut self, dt: f64) {
        self.time += dt;
        self.due += dt;
        let call = CALL_FRAMES as f64 / 44100.0;
        while self.due >= call {
            self.due -= call;
            calls(&mut self.audio, 1);
        }
    }

    /// The frames the app asks for by itself, with no input, until it asks for none.
    fn settle(&mut self) {
        for _ in 0..1000 {
            if self.wait > Duration::from_secs(10) {
                return;
            }
            self.pass(self.wait.as_secs_f64().max(0.016));
            self.frame(vec![]);
        }
        panic!("the window never went idle: {:?}", self.wait);
    }

    /// After [`Screen::settle`]: a frame forced now must paint what is already on the screen.
    fn assert_up_to_date(&mut self, what: &str) {
        self.settle();
        let shown = std::mem::take(&mut self.shown);
        self.pass(0.016);
        self.frame(vec![]);
        assert!(shown == self.shown, "{what}: the screen is stale");
    }

    /// Clicks the middle of the label `text`, a frame for each input event.
    fn click_label(&mut self, text: &str) {
        fn find(shape: &egui::Shape, text: &str) -> Option<Pos2> {
            match shape {
                egui::Shape::Text(t) if t.galley.text() == text => {
                    Some(t.visual_bounding_rect().center())
                }
                egui::Shape::Vec(v) => v.iter().find_map(|s| find(s, text)),
                _ => None,
            }
        }
        // (a menu just opened is sized in its first frame, painted in the next)
        self.pass(0.2);
        self.frame(vec![]);
        let at = self
            .shown
            .iter()
            .find_map(|s| find(&s.shape, text))
            .unwrap_or_else(|| panic!("no label {text:?}"));
        self.click(at);
    }

    fn click(&mut self, pos: Pos2) {
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        for ev in [egui::Event::PointerMoved(pos), button(true), button(false)] {
            self.pass(0.016);
            self.frame(vec![ev]);
        }
    }
}

fn shipped_song() -> orb_engine::song::Song {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    orb_ui::session::load_song(&root.join("tests/songs/shipped/Trakka Rekka.rbs"))
        .expect("the song opens")
}

#[test]
fn file_new_is_drawn_without_more_input() {
    let mut s = Screen::new();
    let old = s.app.panel.transport.tempo;
    s.click_label("File");
    s.click_label("New");
    assert_ne!(s.app.panel.transport.tempo, old, "New did not run");
    s.assert_up_to_date("File > New");
}

#[test]
fn ctrl_n_is_drawn_without_more_input() {
    let mut s = Screen::new();
    let old = s.app.panel.transport.tempo;
    let modifiers = egui::Modifiers::COMMAND;
    s.pass(0.016);
    s.frame(vec![
        egui::Event::ModifiersChanged(modifiers),
        egui::Event::Key {
            key: egui::Key::N,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        },
    ]);
    assert_ne!(s.app.panel.transport.tempo, old, "New did not run");
    s.assert_up_to_date("Ctrl+N");
}

#[test]
fn open_after_the_unsaved_prompt_is_drawn_without_more_input() {
    let mut s = Screen::new();
    let old = s.app.panel.transport.tempo;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    s.app.doc.modified = true;
    s.app.open_song(&root.join("tests/songs/shipped/Calm.rbs"));
    s.pass(0.016);
    s.frame(vec![]);
    s.click_label("Don't Save");
    assert!(s.app.errors.is_empty(), "{:?}", s.app.errors);
    assert_ne!(s.app.panel.transport.tempo, old, "Open did not run");
    s.assert_up_to_date("Open");
}

#[test]
fn an_ai_song_import_is_drawn_without_more_input() {
    let mut s = Screen::new();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    s.app.ai.answer =
        std::fs::read_to_string(root.join("tests/ai_song/acid_loop.orb.json")).unwrap();
    s.app.ai_import();
    assert!(s.app.errors.is_empty(), "{:?}", s.app.errors);
    s.pass(0.016);
    s.frame(vec![]);
    s.assert_up_to_date("AI song");
}

#[test]
fn a_mod_change_is_drawn_without_more_input() {
    let mut s = Screen::new();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let kit = orb_cli::mods::Kit::Mod(root.join("assets/Standard.rbm"));
    s.app.use_kit(kit.clone());
    assert!(s.app.errors.is_empty(), "{:?}", s.app.errors);
    assert_eq!(s.app.doc.kit, kit);
    s.pass(0.016);
    s.frame(vec![]);
    s.assert_up_to_date("mod change");
}
