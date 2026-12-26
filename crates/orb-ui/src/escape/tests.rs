//! Escape goes to the window on top and no other (task-243): the whole app in a headless egui
//! context, with real pointer and key events.

use std::sync::{Arc, OnceLock};

use eframe::egui::{self, Event, Id, Key, Modifiers, PointerButton, Pos2, Rect, Shape, Vec2, pos2};
use orb_engine::master_rack::params::ParamRef;
use orb_engine::master_rack::{CvOutput, ModuleKind, ModuleRef, RackCvCable};
use orb_engine::tables::Tables;
use orb_player::Audio;

use crate::app::App;
use crate::link::Link;
use crate::menu::Cmd;
use crate::model::Panel;

const SCREEN: Vec2 = egui::vec2(2300.0, 1800.0);

struct Harness {
    ctx: egui::Context,
    app: App,
    _audio: Audio,
    time: f64,
    shapes: Vec<egui::epaint::ClippedShape>,
}

impl Harness {
    fn new() -> Self {
        static TABLES: OnceLock<Arc<Tables>> = OnceLock::new();
        let tables = TABLES.get_or_init(|| Arc::new(Tables::new())).clone();
        let samples = rbm::standard::builtin_samples();
        let ctx = egui::Context::default();
        egui_extras::install_image_loaders(&ctx);
        let (link, audio) = Link::new(tables, Some(samples.clone()));
        let mut app = App::with_link(Panel::new(), link, None);
        app.samples = Some(samples);
        app.menu = true;
        app.capture_clipboard();
        let mut h = Self {
            ctx,
            app,
            _audio: audio,
            time: 0.0,
            shapes: vec![],
        };
        h.frames(2);
        h
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time += 0.05;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)),
            max_texture_side: Some(1 << 14),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        crate::app::no_previews(&self.ctx);
        let app = &mut self.app;
        let mut out = self.ctx.run_ui(input, |ui| app.show(ui));
        out.textures_delta.clear();
        crate::app::flush_part_textures(&self.ctx);
        self.shapes = out.shapes;
    }

    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.frame(vec![]);
        }
    }

    fn open(&mut self, cmd: Cmd) {
        self.app.command(cmd);
        self.frames(3);
    }

    fn escape(&mut self) {
        for pressed in [true, false] {
            self.frame(vec![Event::Key {
                key: Key::Escape,
                physical_key: Some(Key::Escape),
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            }]);
        }
        self.frames(2);
    }

    fn button(pos: Pos2, pressed: bool) -> Event {
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }

    fn click(&mut self, at: Pos2) {
        self.frame(vec![Event::PointerMoved(at)]);
        self.frame(vec![Self::button(at, true)]);
        self.frame(vec![Self::button(at, false)]);
        self.frames(3);
    }

    /// Presses at `from` and moves, the button still down.
    fn pick(&mut self, from: Pos2) {
        self.frame(vec![Event::PointerMoved(from)]);
        self.frame(vec![Self::button(from, true)]);
        for d in [14.0, 30.0] {
            self.frame(vec![Event::PointerMoved(from + egui::vec2(0.0, d))]);
        }
        self.frames(1);
    }

    fn release(&mut self, at: Pos2) {
        self.frame(vec![Self::button(at, false)]);
        self.frames(2);
    }

    /// The middle of the first text drawn that starts with `text`.
    fn text(&self, text: &str) -> Pos2 {
        fn walk(s: &Shape, text: &str) -> Option<Pos2> {
            match s {
                Shape::Vec(v) => v.iter().find_map(|s| walk(s, text)),
                Shape::Text(t) if t.galley.text().starts_with(text) => {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            }
        }
        self.shapes
            .iter()
            .find_map(|c| walk(&c.shape, text))
            .unwrap_or_else(|| panic!("no text {text:?}"))
    }

    /// Clicks the title bar of the window `id`, at its left, to raise it.
    fn raise(&mut self, id: Id) {
        let r = self.ctx.memory(|m| m.area_rect(id)).expect("the window");
        self.click(pos2(r.left() + 40.0, r.top() + 14.0));
    }

    fn widget(&self, id: Id) -> Pos2 {
        let r = self.ctx.read_response(id).expect("the widget is drawn");
        let c = r.rect.center();
        self.ctx
            .layer_transform_to_global(r.layer_id)
            .map_or(c, |t| t * c)
    }

    fn is_open(&self, cmd: Cmd) -> bool {
        match cmd {
            Cmd::AiSong => self.app.ai.open,
            Cmd::About => self.app.about_open,
            Cmd::Info => self.app.info_open,
            Cmd::KeyHelp => self.app.key_help_open,
            Cmd::ModInfo => self.app.mod_info_open,
            _ => unreachable!(),
        }
    }
}

fn windows() -> [Cmd; 5] {
    [
        Cmd::AiSong,
        Cmd::Info,
        Cmd::About,
        Cmd::KeyHelp,
        Cmd::ModInfo,
    ]
}

#[test]
fn escape_closes_the_window_opened_last_only() {
    for under in windows() {
        for over in windows() {
            if under == over {
                continue;
            }
            let mut h = Harness::new();
            h.open(under.clone());
            h.open(over.clone());
            h.escape();
            assert!(!h.is_open(over.clone()), "{over:?} over {under:?}");
            assert!(h.is_open(under.clone()), "{under:?} under {over:?}");
            h.escape();
            assert!(!h.is_open(under.clone()), "{under:?}, then alone");
        }
    }
}

#[test]
fn a_click_raises_a_window_and_escape_is_then_its() {
    let mut h = Harness::new();
    h.open(Cmd::KeyHelp);
    h.open(Cmd::AiSong);
    // the Keyboard Shortcuts window is the taller of the two: its title bar is free
    h.raise(h.app.key_help_id());
    h.escape();
    assert!(!h.app.key_help_open);
    assert!(h.app.ai.open);
}

#[test]
fn a_focused_text_box_of_the_ai_song_window_does_not_keep_escape() {
    let mut h = Harness::new();
    h.open(Cmd::AiSong);
    h.click(h.text("Style, tempo"));
    h.frame(vec![Event::Text("Dub techno".into())]);
    h.frames(2);
    assert!(h.ctx.text_edit_focused());
    assert_eq!(h.app.ai.idea, "Dub techno");
    h.escape();
    assert!(!h.app.ai.open);
    assert_eq!(h.app.ai.idea, "Dub techno");
}

#[test]
fn a_full_screen_tracker_on_top_leaves_it_and_the_ai_song_window_stays() {
    let mut h = Harness::new();
    h.open(Cmd::AiSong);
    h.open(Cmd::Tracker);
    h.click(h.text("Full screen"));
    assert!(h.app.tracker.fullscreen);
    h.escape();
    assert!(!h.app.tracker.fullscreen);
    assert!(h.app.ai.open);
    assert!(h.app.tracker.open);
}

#[test]
fn a_window_over_a_full_screen_tracker_takes_escape_first() {
    let mut h = Harness::new();
    h.open(Cmd::Tracker);
    h.click(h.text("Full screen"));
    h.open(Cmd::AiSong);
    h.escape();
    assert!(!h.app.ai.open);
    assert!(h.app.tracker.fullscreen);
    h.escape();
    assert!(!h.app.tracker.fullscreen);
}

#[test]
fn a_window_on_top_with_no_use_for_escape_keeps_it_from_the_ones_below() {
    let mut h = Harness::new();
    h.open(Cmd::About);
    h.open(Cmd::Tracker);
    h.escape();
    assert!(h.app.about_open);
    assert!(h.app.tracker.open);
    h.app.tracker.open = false;
    h.frames(2);
    h.open(Cmd::MasterRack);
    h.escape();
    assert!(h.app.about_open);
    // closed, the About window is the one on top again
    h.app.master_rack.open = false;
    h.frames(2);
    h.escape();
    assert!(!h.app.about_open);
}

#[test]
fn escape_lets_a_dragged_module_go_and_the_ai_song_window_stays() {
    let mut h = Harness::new();
    h.open(Cmd::AiSong);
    h.open(Cmd::MasterRack);
    let eq = ModuleRef::new(ModuleKind::Eq, 0);
    let at = h.widget(Id::unique(("master_rack_module", eq)));
    let before = h.app.master_rack.settings;
    h.pick(at);
    assert!(h.app.master_rack.holding(), "the module is in the hand");
    h.escape();
    assert!(!h.app.master_rack.holding());
    assert!(h.app.ai.open);
    h.release(at + egui::vec2(0.0, 30.0));
    assert_eq!(h.app.master_rack.settings, before);
}

/// The AI Song window and, above it, the Master Rack turned around.
fn rack_from_behind() -> Harness {
    let mut h = Harness::new();
    h.open(Cmd::AiSong);
    h.open(Cmd::MasterRack);
    // the rack pulled tall by its bottom edge, so that the back's jacks are in view
    let id = crate::masterrack::window_id();
    let r = h.ctx.memory(|m| m.area_rect(id)).expect("the rack");
    let edge = pos2(r.center().x, r.bottom());
    h.pick(edge);
    h.frame(vec![Event::PointerMoved(pos2(edge.x, SCREEN.y - 10.0))]);
    h.release(pos2(edge.x, SCREEN.y - 10.0));
    h.click(h.text("FLIP RACK"));
    h.frames(40);
    h
}

/// The rack has no undo (`masterrack/patch.rs`), so its settings and the document's modified
/// mark are all there is to check.
#[test]
fn escape_leaves_a_plugged_cable_picked_up_where_it_was() {
    let mut h = rack_from_behind();
    let cable = RackCvCable {
        from: CvOutput::SUM.into(),
        to: ParamRef::from_key("eq.band3.freq").unwrap().into(),
        trim: 0.9,
    };
    h.app.master_rack.settings.cv.plug(cable).unwrap();
    h.frames(3);
    // the cable plugged above is the test's starting point, not the edit looked for
    h.app.doc.modified = false;
    h.app.rack_mark = crate::masterrack::RackMark::new(&h.app.master_rack);
    let at = h.widget(Id::unique(("master_rack_cv_jack", "eq.band3.freq")));
    let free = h.widget(Id::unique(("master_rack_cv_jack", "eq.band4.gain_db")));
    let before = h.app.master_rack.settings;
    h.pick(at);
    assert!(
        h.app.master_rack.holding(),
        "the plugged end is in the hand"
    );
    h.escape();
    assert!(!h.app.master_rack.holding());
    h.frame(vec![Event::PointerMoved(free)]);
    h.release(free);
    let cv = &h.app.master_rack.settings.cv;
    assert_eq!(cv.cables().copied().collect::<Vec<_>>(), [cable]);
    assert_eq!(h.app.master_rack.settings, before);
    assert!(!h.app.doc.modified);
}

/// Task-260: a cable's new color marks the song modified, as the window reports it.
#[test]
fn a_new_cable_color_marks_the_song_modified() {
    let mut h = rack_from_behind();
    assert!(!h.app.doc.modified);
    let mut colors = crate::rack_file::CableColors::default();
    colors.set(
        crate::rack_file::Cable::Fixed(crate::rack_file::FixedCable::Output),
        Some(crate::rack_file::CableColor::Pink),
    );
    h.app.master_rack.set_cable_colors(colors);
    h.frames(1);
    assert!(h.app.doc.modified);
}

#[test]
fn escape_lets_a_held_cable_go_and_the_ai_song_window_stays() {
    let mut h = rack_from_behind();
    let at = h.widget(Id::unique(("master_rack_cv_jack", "eq.band3.freq")));
    let before = h.app.master_rack.settings;
    h.pick(at);
    assert!(h.app.master_rack.holding(), "the cable is in the hand");
    h.escape();
    assert!(!h.app.master_rack.holding());
    assert!(h.app.ai.open);
    h.release(at + egui::vec2(0.0, 30.0));
    assert_eq!(h.app.master_rack.settings, before);
}
