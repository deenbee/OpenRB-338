//! The four machine plates (task-275) in the whole app: the panel, the rack's window and a real
//! player, headless, with real pointer events.

use std::sync::Arc;

use eframe::egui::epaint::ClippedShape;
use eframe::egui::{Event, Modifiers, Shape};
use orb_engine::master_rack::{ModuleKind, RackPatch};
use orb_player::{Audio, CALL_FRAMES};

use super::super::zoomed_rack_ui;
use super::*;
use crate::app::{AUTOMATED, App};
use crate::link::{Link, Msg};
use crate::rack_file::{self, RackCvTrims};
use crate::settings::{RackTexture, Settings};

const SCREEN: Vec2 = vec2(1800.0, 1200.0);
const NONE: Modifiers = Modifiers::NONE;

struct Harness {
    ctx: egui::Context,
    app: App,
    audio: Audio,
    time: f64,
    /// The keys held.
    keys: Modifiers,
    shapes: Vec<ClippedShape>,
}

impl Harness {
    /// The app on a new song with the rack open.
    fn new() -> Self {
        let tables = Arc::new(orb_engine::tables::Tables::new());
        let (mut link, audio) = Link::new(tables, Some(rbm::standard::builtin_samples()));
        link.log = Some(vec![]);
        let mut app = App::with_settings(Panel::new(), None, Settings::default());
        app.link = Some(link);
        app.master_rack.open = true;
        let mut h = Self {
            ctx: egui::Context::default(),
            app,
            audio,
            time: 0.0,
            keys: NONE,
            shapes: vec![],
        };
        for _ in 0..3 {
            h.calls(1);
        }
        h.log();
        h
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time += 0.016;
        let mut all = vec![Event::ModifiersChanged(self.keys)];
        all.extend(events);
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)),
            time: Some(self.time),
            events: all,
            ..Default::default()
        };
        let app = &mut self.app;
        let mut out = self.ctx.run_ui(input, |ui| app.show(ui));
        out.textures_delta.clear();
        self.shapes = out.shapes;
    }

    /// Runs `n` engine calls, then a frame that takes the snapshot.
    fn calls(&mut self, n: usize) {
        let mut out = vec![0i16; 2 * CALL_FRAMES];
        for _ in 0..n {
            self.audio.render_i16(&mut out);
        }
        self.frame(vec![]);
    }

    fn log(&mut self) -> Vec<Msg> {
        std::mem::take(self.app.link.as_mut().unwrap().log.as_mut().unwrap())
    }

    /// Where the widget `id` is on the screen.
    fn widget(&self, id: egui::Id) -> Rect {
        let r = self.ctx.read_response(id).expect("the widget is drawn");
        let t = self.ctx.layer_transform_to_global(r.layer_id);
        t.map_or(r.rect, |t| t * r.rect)
    }

    fn plate(&self, k: usize, c: Control) -> Rect {
        self.widget(control_id(k, c))
    }

    fn press(&mut self, at: Pos2, button: PointerButton, pressed: bool) {
        self.frame(vec![Event::PointerButton {
            pos: at,
            button,
            pressed,
            modifiers: self.keys,
        }]);
    }

    /// A click with `keys` held, then what it did.
    fn click(&mut self, at: Pos2, button: PointerButton, keys: Modifiers) {
        self.keys = keys;
        self.frame(vec![Event::PointerMoved(at)]);
        self.press(at, button, true);
        self.press(at, button, false);
        self.keys = NONE;
        self.settle();
    }

    /// The frames in which a window that opens is measured and fades in.
    fn settle(&mut self) {
        for _ in 0..20 {
            self.frame(vec![]);
        }
    }

    /// Whether a green frame of an automated control is around `r`.
    fn framed(&self, r: Rect) -> bool {
        fn go(s: &Shape, r: Rect) -> bool {
            match s {
                Shape::Vec(all) => all.iter().any(|s| go(s, r)),
                Shape::Rect(f) => {
                    f.stroke.color == AUTOMATED
                        && f.rect.contains_rect(r)
                        && f.rect.center().distance(r.center()) < 1.0
                        && (f.rect.size() - r.size()).max_elem() < 30.0
                }
                _ => false,
            }
        }
        self.shapes.iter().any(|c| go(&c.shape, r))
    }

    /// Which LEVEL and PAN have the frame: on the plates, and on the panel's mixer.
    fn frames(&self) -> [[[bool; 2]; MACHINES]; 2] {
        let both = [Control::Level, Control::Pan];
        let ctls = crate::layout::controls_for(self.app.settings.ui_variant);
        let panel = |id: String| {
            let c = ctls.iter().find(|c| c.id == id).expect("on the panel");
            self.widget(egui::Id::unique(("hit", &c.kind, &c.id)))
        };
        [
            std::array::from_fn(|k| both.map(|c| self.framed(self.plate(k, c)))),
            std::array::from_fn(|k| both.map(|c| self.framed(panel(c.id(k))))),
        ]
    }

    /// Puts an event of LEVEL or PAN of machine `k` in the song.
    fn automate(&mut self, k: usize, c: Control, tick: i32) {
        let link = self.app.link.as_mut().unwrap();
        let (device, ctrl) = link.resolve_control(&c.id(k)).unwrap();
        let e = orb_engine::seq::Event {
            tick,
            ctrl,
            value: 90,
        };
        link.insert_track_events(device.id() as usize, vec![e]);
    }

    /// The ticks after 0 of the events of LEVEL or PAN of machine `k`.
    fn events(&self, k: usize, c: Control) -> Vec<i32> {
        let link = self.app.link.as_ref().unwrap();
        let (device, ctrl) = link.resolve_control(&c.id(k)).unwrap();
        link.loaded_tracks()[device.id() as usize]
            .iter()
            .filter(|e| e.ctrl == ctrl && e.tick > 0)
            .map(|e| e.tick)
            .collect()
    }

    /// The window `id` is seen, whole on the screen and in front of the rack's: a point of it over
    /// the rack is its own. Its rectangle.
    fn in_front(&self, id: egui::Id) -> Rect {
        let area = |id| self.ctx.memory(|m| m.area_rect(id)).expect("the window");
        let (r, rack) = (area(id), area(super::super::window_id()));
        assert!(Rect::from_min_size(Pos2::ZERO, SCREEN).contains_rect(r));
        let over = r.intersect(rack);
        assert!(over.is_positive(), "{r:?} {rack:?}");
        for at in [over.center(), over.lerp_inside(vec2(0.1, 0.9))] {
            let top = self.ctx.layer_id_at(at).expect("a window there");
            assert_eq!(top.id, id, "{at:?}");
        }
        r
    }

    fn drag(&mut self, from: Pos2, to: Pos2) {
        self.frame(vec![Event::PointerMoved(from)]);
        self.press(from, PointerButton::Primary, true);
        self.frame(vec![Event::PointerMoved(from.lerp(to, 0.5))]);
        self.frame(vec![Event::PointerMoved(to)]);
        self.press(to, PointerButton::Primary, false);
        // the frame that sends what the last one moved
        self.frame(vec![]);
    }

    fn value(&self, k: usize, c: Control) -> i32 {
        i32::from(self.app.panel.value(&c.id(k)).unwrap())
    }

    /// The value the plate of `k` shows.
    fn shown(&self, k: usize, c: Control) -> i32 {
        let s = &self.app.master_rack.machines;
        match c {
            Control::Level => behavior::fader_send(s.level[k]),
            Control::Pan => behavior::knob_send(s.pan[k]),
        }
    }
}

fn to_text(s: &RackSettings) -> String {
    rack_file::to_text_rack(s, &RackCvTrims::default())
}

/// The places of the plate are the art's.
#[test]
fn the_places_are_the_arts() {
    use orb_ui_art::parts::machines as art;
    assert_eq!((SCALE, ART), (art::SCALE, vec2(art::W, art::H)));
    assert_eq!(PRINT, vec2(art::W, art::ART_H));
    assert_eq!((LIGHT_X, LIGHT_Y), (art::LIGHT_X, art::LIGHT_Y));
    assert_eq!((FADER_X, ROW_Y), (art::FADER_X, art::ROW_Y));
    assert_eq!((KNOB_X, METER), (art::KNOB_X, art::METER));
    // the plate is as high as MASTER IN's
    assert_eq!(ART.y * SCALE + PLATE_GAP, HEIGHT);
    assert_eq!(HEIGHT, Plate::MasterIn.default_height());
}

/// AC #9: the plate's LEVEL and PAN are the panel's, of the same machine only: a drag of either
/// moves both, sends the panel's message and marks the song; the rack's file does not change.
/// The same with the machine cabled out of the mix, POWER on, and in bypass.
#[test]
fn a_move_on_the_plate_is_the_panels() {
    let mut h = Harness::new();
    let mixer = |m: &Msg| match m {
        Msg::Device { dev, sub, data } => (*dev, *sub, data[0]),
        m => panic!("{m:?}"),
    };
    for (k, power, cabled) in [
        (0, false, false),
        (1, true, false),
        (2, true, true),
        (3, false, true),
    ] {
        let run = format!("{k} power {power} cabled {cabled}");
        let rack = &mut h.app.master_rack;
        rack.settings.active = power;
        rack.bypass = !power;
        if cabled {
            let mut patch = RackPatch::empty();
            let mix = patch.insert(ModuleKind::Mixer, 0).unwrap().module;
            let from = ModuleRef::machine(k).output(0);
            patch.connect(from, mix.input(1)).unwrap();
            rack.settings.patch = patch;
        }
        h.frame(vec![]);
        h.frame(vec![]);
        let file = to_text(&h.app.master_rack.settings);
        for (c, d) in [
            (Control::Level, vec2(-60.0, 0.0)),
            (Control::Pan, vec2(0.0, -30.0)),
        ] {
            h.app.doc.modified = false;
            let before: Vec<i32> = (0..4).map(|k| h.value(k, c)).collect();
            assert_eq!(before[k], h.shown(k, c), "{run}");
            h.log();
            let r = h.plate(k, c);
            // on the fader's cap, where it does not jump
            let from = match c {
                Control::Pan => r.center(),
                Control::Level => {
                    let cap = CAP.x / (FADER_X[1] - FADER_X[0] + CAP.x);
                    let t = before[k] as f32 / 127.0;
                    let x = r.left() + r.width() * (cap / 2.0 + t * (1.0 - cap));
                    pos2(x, r.center().y)
                }
            };
            h.drag(from, from + d);
            let v = h.value(k, c);
            assert_eq!(v, h.shown(k, c), "{run} {c:?}");
            let up = c == Control::Pan;
            assert!(
                if up { v > before[k] } else { v < before[k] },
                "{run} {c:?}"
            );
            for other in (0..4).filter(|&o| o != k) {
                assert_eq!(h.value(other, c), before[other], "{run} {c:?}");
            }
            let sent = h.log();
            assert!(!sent.is_empty(), "{run} {c:?}");
            assert!(h.app.doc.modified, "{run} {c:?}: the song is modified");
            let Some(Msg::Device { data, .. }) = sent.last() else {
                panic!("{sent:?}");
            };
            assert_eq!(i32::from(*data.last().unwrap()), v, "{run} {c:?}");
            // the message a move on the panel sends
            let id = c.id(k);
            match c {
                Control::Level => h.app.panel.set_fader(&id, 300),
                Control::Pan => h.app.panel.set_knob(&id, 300),
            }
            h.frame(vec![]);
            let panels = h.log();
            assert_eq!(panels.len(), 1);
            assert_eq!(mixer(&panels[0]), mixer(&sent[0]), "{run} {c:?}");
            // and the plate follows it, and the engine has it
            assert_eq!(h.shown(k, c), 38, "{run} {c:?}");
            h.calls(2);
            let s = *h.app.link.as_mut().unwrap().player().snapshot();
            let ch = s.mixer.channels[k];
            let live = [ch.level, ch.pan][usize::from(up)];
            assert_eq!(live, 38, "{run} {c:?}");
        }
        assert_eq!(to_text(&h.app.master_rack.settings), file);
    }
}

/// The panel's other gestures: a press on the track jumps there, a double click puts PAN back
/// in the middle, a right click opens the control's automation.
#[test]
fn the_plate_has_the_panels_gestures() {
    let mut h = Harness::new();
    let r = h.plate(1, Control::Level);
    let at = pos2(r.left() + r.width() * 0.25, r.center().y);
    h.drag(at, at);
    let v = h.value(1, Control::Level);
    assert!((26..=33).contains(&v), "{v}");
    let p = h.plate(1, Control::Pan).center();
    h.drag(p, p + vec2(0.0, 40.0));
    assert!(h.value(1, Control::Pan) < 40);
    // past the double click's time
    for _ in 0..40 {
        h.frame(vec![]);
    }
    for _ in 0..2 {
        h.press(p, PointerButton::Primary, true);
        h.press(p, PointerButton::Primary, false);
    }
    h.frame(vec![]);
    assert_eq!(h.value(1, Control::Pan), 64);
    assert!(h.app.auto_editor.is_none());
    h.press(p, PointerButton::Secondary, true);
    h.press(p, PointerButton::Secondary, false);
    let editor = h.app.auto_editor.as_ref().expect("the automation editor");
    assert!(format!("{editor:?}").contains("mixer2.pan"), "{editor:?}");
}

/// AC #10: a move on the plate is recorded as one of the panel is, and the song's automation
/// then moves the plate's control.
#[test]
fn a_move_is_recorded_and_the_automation_moves_the_plate() {
    let mut h = Harness::new();
    let start = h.value(2, Control::Pan);
    for id in ["transport.mode", "transport.record", "transport.play"] {
        h.app.panel.press(id, 0.0);
        h.calls(1);
    }
    h.calls(20);
    assert!(h.app.panel.transport.recording);
    let p = h.plate(2, Control::Pan).center();
    h.drag(p, p + vec2(0.0, -40.0));
    let moved = h.value(2, Control::Pan);
    assert!(moved > start + 20, "{start} {moved}");
    h.calls(10);
    assert_eq!(
        h.value(2, Control::Pan),
        moved,
        "it stays where it was let go"
    );
    h.app.panel.press("transport.record", 0.0);
    h.frame(vec![]);
    h.calls(3);
    let link = h.app.link.as_ref().unwrap();
    // channel 3's pan is the mixer track's controller 5 + 6 * 2 + 2
    let recorded: Vec<u8> = link.recorded_tracks().expect("the merge's tracks")[0]
        .iter()
        .filter(|e| e.tick > 0 && e.ctrl == 19)
        .map(|e| e.value)
        .collect();
    assert!(recorded.contains(&(moved as u8)), "{recorded:?}");
    // from the start again: the plate goes where the song puts it
    h.app.panel.press("transport.stop", 0.0);
    h.calls(2);
    h.app.panel.press("transport.stop", 0.0);
    h.calls(2);
    h.app.panel.press("transport.play", 0.0);
    let mut seen = vec![];
    for _ in 0..60 {
        h.calls(1);
        let v = h.shown(2, Control::Pan);
        assert_eq!(v, h.value(2, Control::Pan));
        if seen.last() != Some(&v) {
            seen.push(v);
        }
    }
    // where it was, the move, and back where the recording stopped or the song started over
    assert_eq!(seen[..2], [start, moved], "{seen:?}");
}

/// task-279 AC #1: LEVEL and PAN of a plate have the green frame exactly when the panel's have:
/// with the option on and an event after the start, as the song changes.
#[test]
fn an_automated_control_has_the_panels_frame() {
    const OFF: [[bool; 2]; MACHINES] = [[false; 2]; MACHINES];
    let mut h = Harness::new();
    h.settle();
    let check = |h: &mut Harness, want: [[bool; 2]; MACHINES], what: &str| {
        h.frame(vec![]);
        assert_eq!(h.frames(), [want; 2], "{what}: the plates, the panel");
    };
    h.app.settings.show_automation = true;
    // the song's starting values are no automation
    for k in 0..MACHINES {
        h.automate(k, Control::Level, 0);
    }
    check(&mut h, OFF, "a new song");
    let mut want = OFF;
    for (k, c) in [
        (0, Control::Level),
        (1, Control::Pan),
        (3, Control::Level),
        (3, Control::Pan),
        (2, Control::Pan),
    ] {
        h.automate(k, c, 480);
        want[k][usize::from(c == Control::Pan)] = true;
        check(&mut h, want, &format!("{k} {c:?}"));
    }
    h.app.settings.show_automation = false;
    check(&mut h, OFF, "the option off");
    h.app.settings.show_automation = true;
    check(&mut h, want, "the option on");
    // in bypass and at another zoom too
    h.app.master_rack.bypass = !h.app.master_rack.bypass;
    h.app.master_rack.zoom = 0.75;
    h.frame(vec![]);
    check(&mut h, want, "zoom 0.75");
    // another song: ReBirth's own files with a sweep of a level or a pan
    let songs = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/songs/diag/songs/mixer_"
    );
    for (song, k, c) in [
        ("level_sweep_808", 2, Control::Level),
        ("pan_sweep_909", 3, Control::Pan),
    ] {
        h.app.doc.modified = false;
        h.app
            .open_song(std::path::Path::new(&format!("{songs}{song}.rbs")));
        assert!(h.app.errors.is_empty(), "{:?}", h.app.errors);
        h.app.master_rack.open = true;
        h.calls(2);
        h.settle();
        let mut want = OFF;
        want[k][usize::from(c == Control::Pan)] = true;
        check(&mut h, want, song);
    }
}

/// task-279 AC #2: a right click on LEVEL or PAN opens the automation editor of that machine's own
/// parameter in front of the rack at its full height, also with the editor already open behind
/// it, and the mouse is the editor's; Ctrl+right click shows all the automation, and the middle
/// button clears the control's in the bar, or in the song with Ctrl.
#[test]
fn the_automation_editor_opens_in_front_of_the_rack() {
    let (right, middle) = (PointerButton::Secondary, PointerButton::Middle);
    let mut h = Harness::new();
    h.app.panel.press("transport.mode", 0.0);
    h.frame(vec![]);
    assert!(h.app.panel.transport.song_mode);
    h.app.settings.show_automation = true;
    let area = |h: &Harness, id| h.ctx.memory(|m| m.area_rect(id)).unwrap();
    let rack = area(&h, super::super::window_id());
    assert!(rack.height() > 1000.0, "{rack:?}");
    for k in 0..MACHINES {
        for c in [Control::Level, Control::Pan] {
            let run = format!("{k} {c:?}");
            // the last one's editor is still open: a click on the rack puts it behind
            let at = h.plate(k, c).center();
            if h.ctx.layer_id_at(at).unwrap().id != super::super::window_id() {
                h.app.auto_editor = None;
                h.frame(vec![]);
            }
            let before = h.value(k, c);
            h.click(at, right, NONE);
            let editor = h.app.auto_editor.as_ref().expect("the editor");
            assert_eq!(editor.control_id, c.id(k), "{run}");
            // and its title says which machine's
            let machine = ["TB-303 I", "TB-303 II", "TR-808", "TR-909"][k];
            assert_eq!(editor.title, format!("{machine} Mixer {c:?}"));
            let id = egui::Id::unique(("orb_auto_editor", editor.serial));
            let r = h.in_front(id);
            // a click on its curve, over the rack, draws there and does nothing on the rack
            let file = to_text(&h.app.master_rack.settings);
            assert!(h.events(k, c).is_empty(), "{run}");
            h.click(r.center(), PointerButton::Primary, NONE);
            assert_eq!(h.events(k, c).len(), 1, "{run}");
            assert_eq!(h.value(k, c), before, "{run}");
            assert_eq!(to_text(&h.app.master_rack.settings), file, "{run}");
            h.in_front(id);
            let pan = usize::from(c == Control::Pan);
            assert!(h.frames()[0][k][pan], "{run}: the new automation's frame");
        }
    }
    // the rack in front of the editor again, and a right click there
    let old = h.app.auto_editor.as_ref().unwrap().serial;
    let bar = area(&h, super::super::window_id()).center_top() + vec2(0.0, 8.0);
    h.click(bar, PointerButton::Primary, NONE);
    let behind = area(&h, egui::Id::unique(("orb_auto_editor", old))).center();
    let top = h.ctx.layer_id_at(behind).unwrap().id;
    assert_eq!(top, super::super::window_id(), "the rack covers the editor");
    let at = h.plate(1, Control::Pan).center();
    h.click(at, right, NONE);
    let serial = h.app.auto_editor.as_ref().unwrap().serial;
    assert_ne!(serial, old);
    h.in_front(egui::Id::unique(("orb_auto_editor", serial)));
    h.app.auto_editor = None;
    h.frame(vec![]);
    // Ctrl+right click
    assert!(h.app.all_auto_editor.is_none());
    h.click(at, right, Modifiers::CTRL);
    assert!(h.app.auto_editor.is_none());
    let serial = h.app.all_auto_editor.as_ref().expect("all of it").serial;
    h.in_front(egui::Id::unique(("orb_all_automation", serial)));
    h.app.all_auto_editor = None;
    h.frame(vec![]);
    // the middle button, on the panel's rule: this bar, and with Ctrl the song
    let later = 3 * crate::model::BAR;
    h.automate(1, Control::Pan, later);
    h.app.doc.modified = false;
    h.click(at, middle, NONE);
    assert_eq!(h.events(1, Control::Pan), [later]);
    assert!(h.app.doc.modified && h.frames()[0][1][1]);
    h.click(at, middle, Modifiers::CTRL);
    assert!(h.events(1, Control::Pan).is_empty());
    assert!(!h.frames()[0][1][1]);
    assert_eq!(h.events(1, Control::Level).len(), 1, "only that control's");
}

/// The texts of a frame with the rectangles of their ink.
fn texts(shapes: &[ClippedShape]) -> Vec<(String, Rect)> {
    fn go(s: &Shape, v: &mut Vec<(String, Rect)>) {
        match s {
            Shape::Vec(all) => all.iter().for_each(|s| go(s, v)),
            Shape::Text(t) => {
                let r = t.galley.mesh_bounds.translate(t.pos.to_vec2());
                v.push((t.galley.text().to_string(), r));
            }
            _ => {}
        }
    }
    let mut v = vec![];
    shapes.iter().for_each(|c| go(&c.shape, &mut v));
    v
}

/// The rack alone, all of it, at a skin and zoom.
fn rack_frame(ctx: &egui::Context, rack: &mut MasterRack, screen_w: f32) -> Vec<ClippedShape> {
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(screen_w, 5200.0))),
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |ui| {
        let r = Rect::from_min_size(ui.cursor().min, vec2(screen_w, 5200.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
            zoomed_rack_ui(ui, rack);
        });
    });
    out.textures_delta.clear();
    out.shapes
}

/// AC #11: each plate is its machine's own parts whatever TEXTURE says, and the four have the
/// same height, the same places and their values clear of each other at every zoom, also on a
/// rack too narrow for them.
#[test]
fn every_plate_is_its_machines_own_at_every_skin_and_zoom() {
    let mut first: Option<Vec<Vec<Rect>>> = None;
    for texture in [RackTexture::Off, RackTexture::Grain, RackTexture::Desk] {
        for (zoom, width) in [(0.75, 708.0), (1.0, 944.0), (1.5, 1416.0), (1.0, 620.0)] {
            let run = format!("{texture:?} {zoom} {width}");
            let ctx = egui::Context::default();
            let mut rack = MasterRack {
                texture,
                zoom,
                ..Default::default()
            };
            rack.settings.active = true;
            rack.machines.level = [999, 500, 0, 730];
            rack.machines.pan = [500, 0, 1000, 250];
            rack.content_size.x = width / zoom;
            for _ in 0..2 {
                rack_frame(&ctx, &mut rack, width);
            }
            let shapes = rack_frame(&ctx, &mut rack, width);
            for look in &LOOKS {
                for name in [look.face, look.plate] {
                    let part = art::classic_part(name).expect(name);
                    let asked = crate::app::part_texture_ids(&ctx, part.uri);
                    assert_eq!(asked.len(), 1, "{run} {name}");
                }
            }
            let all = texts(&shapes);
            let t = ctx
                .layer_transform_to_global(
                    ctx.read_response(control_id(0, Control::Pan))
                        .unwrap()
                        .layer_id,
                )
                .unwrap_or_default();
            let mut places = vec![];
            for k in 0..MACHINES {
                let &(_, r) = rack
                    .plates
                    .iter()
                    .find(|(p, _)| *p == Plate::Machine(k as u8))
                    .unwrap();
                assert_eq!(r.height(), HEIGHT - PLATE_GAP, "{run}");
                let plate = t * r;
                let level = behavior::fader_send(rack.machines.level[k]).to_string();
                let pan = fmt_pan(behavior::knob_send(rack.machines.pan[k]));
                let ink = |s: &str| {
                    let mut found = all
                        .iter()
                        .filter(|(t, r)| t == s && plate.contains_rect(*r));
                    found
                        .next()
                        .unwrap_or_else(|| panic!("{run} {k}: no {s:?}"))
                        .1
                };
                let wide = |c| {
                    let r = ctx.read_response(control_id(k, c)).unwrap().rect;
                    t * r
                };
                let row = [
                    t * ctx.read_response(light_id(k)).unwrap().rect,
                    wide(Control::Level),
                    ink(&level),
                    wide(Control::Pan),
                    ink(&pan),
                ];
                for pair in row.windows(2) {
                    assert!(pair[0].right() < pair[1].left(), "{run} {k}: {pair:?}");
                }
                assert!(plate.contains_rect(row[1]) && plate.contains_rect(row[3]));
                let at = |r: Rect| r.translate(-plate.min.to_vec2());
                places.push([row[0], row[1], row[3]].map(at).to_vec());
            }
            for p in &places[1..] {
                for (a, b) in p.iter().zip(&places[0]).take(2) {
                    assert!((a.min - b.min).length() < 0.5, "{run}: {a:?} {b:?}");
                }
                // the knobs differ in size, not in their middle
                assert!((p[2].center() - places[0][2].center()).length() < 0.5);
            }
            // TEXTURE moves nothing either
            if zoom == 1.0 && width == 944.0 {
                let f = first.get_or_insert_with(|| places.clone());
                assert_eq!(*f, places, "{run}");
            }
        }
    }
}

/// AC #11: what the UI writes on a plate, and its ring, stand off the machine's face.
#[test]
fn the_values_stand_off_every_face() {
    fn luminance(c: Color32) -> f32 {
        let l = egui::Rgba::from(c);
        0.2126 * l.r() + 0.7152 * l.g() + 0.0722 * l.b()
    }
    let contrast = |a, b| {
        let (a, b) = (luminance(a) + 0.05, luminance(b) + 0.05);
        a.max(b) / a.min(b)
    };
    for look in &LOOKS {
        let ink = contrast(look.ink, look.ground);
        assert!(ink > 7.0, "{}: {ink}", look.name);
        let ring = contrast(look.accent, look.ground);
        assert!(ring > 3.0, "{}: {ring}", look.name);
    }
}

/// The light and its words say where the machine is heard: in the mix without a cable or in
/// bypass, clean with one, and that a cable to nowhere is silence.
#[test]
fn the_light_says_where_the_machine_is_heard() {
    let mut s = RackSettings {
        active: true,
        ..Default::default()
    };
    let m = ModuleRef::machine(2);
    assert!(!is_direct(&s, 2) && light_tip(&s, 2).starts_with("MASTER: 808 is in ReBirth's mix"));
    s.patch = RackPatch::empty();
    let mix = s.patch.insert(ModuleKind::Mixer, 0).unwrap().module;
    s.patch.connect(m.output(0), mix.input(2)).unwrap();
    assert!(is_direct(&s, 2) && !is_direct(&s, 3));
    let tip = light_tip(&s, 2);
    assert!(
        tip.contains("goes clean to MIXER IN 3") && !tip.contains("not heard"),
        "{tip}"
    );
    s.active = false;
    assert!(!is_direct(&s, 2));
    assert!(light_tip(&s, 2).contains("in bypass"));
    s.active = true;
    s.patch.disconnect(ModuleRef::MASTER_OUT.input(0));
    assert!(light_tip(&s, 2).contains("it is not heard"));
    // only listened to (task-283): in the mix, whatever is between
    s.patch = RackPatch::empty();
    let comp = s.patch.insert(ModuleKind::ClassComp, 0).unwrap().module;
    let key = comp.key_in().unwrap();
    s.patch.connect(m.output(0), key).unwrap();
    let eq = ModuleRef::new(ModuleKind::Eq, 0);
    for through in [false, true] {
        if through {
            s.patch.place_unrouted(eq).unwrap();
            s.patch.disconnect(key).unwrap();
            s.patch.connect(m.output(0), eq.input(0)).unwrap();
            s.patch.connect(eq.output(0), key).unwrap();
        }
        let tip = light_tip(&s, 2);
        assert!(
            !is_direct(&s, 2) && tip.starts_with("MASTER: 808 is in"),
            "{tip}"
        );
        let to = if through {
            "ORB-EQ1 AUDIO IN"
        } else {
            "ORB-ClassComp KEY IN"
        };
        assert!(
            tip.contains(&format!("to {to} leads only to a KEY IN")),
            "{tip}"
        );
        assert!(!tip.contains("not heard"), "{tip}");
        s.active = false;
        assert!(light_tip(&s, 2).contains("in bypass"));
        s.active = true;
    }
}

/// ORB-ClassComp's KEY (task-283): its four positions, the line under them and what is beside
/// them are whole, in the plate and clear of each other at every skin and zoom, and the line
/// says when IN has no cable.
#[test]
fn the_four_key_positions_are_clear_at_every_skin_and_zoom() {
    let comp = ModuleRef::new(ModuleKind::ClassComp, 0);
    let key = comp.key_in().unwrap();
    for texture in [RackTexture::Off, RackTexture::Grain, RackTexture::Desk] {
        for zoom in [0.75, 1.0, 1.5] {
            for cabled in [false, true] {
                let run = format!("{texture:?} {zoom} {cabled}");
                let ctx = egui::Context::default();
                let mut rack = MasterRack {
                    texture,
                    zoom,
                    ..Default::default()
                };
                rack.settings.active = true;
                rack.settings.banks[0].classcomp.enabled = true;
                rack.settings.banks[0].classcomp.key_in = true;
                if cabled {
                    let from = ModuleRef::machine(0).output(0);
                    rack.settings.patch.connect(from, key).unwrap();
                }
                let width = 944.0 * zoom;
                rack.content_size.x = 944.0;
                rack_frame(&ctx, &mut rack, width);
                rack_frame(&ctx, &mut rack, width);
                let all = texts(&rack_frame(&ctx, &mut rack, width));
                let of = |p| rack.plates.iter().find(|(q, _)| *q == p).unwrap().1;
                let id = control_id(0, Control::Pan);
                let layer = ctx.read_response(id).unwrap().layer_id;
                let t = ctx.layer_transform_to_global(layer).unwrap_or_default();
                let plate = t * of(Plate::Module(comp));
                let ink = |s: &str| {
                    let mut found = all.iter().filter(|(t, r)| t == s && plate.intersects(*r));
                    let r = found.next().unwrap_or_else(|| panic!("{run}: no {s}")).1;
                    assert!(plate.contains_rect(r), "{run}: {s} {r:?} {plate:?}");
                    r
                };
                let row = [
                    "GAIN",
                    "MIX",
                    "808",
                    "909",
                    "IN",
                    "ATTACK",
                    "RELEASE",
                    "OUTPUT GAIN",
                ];
                for w in row.windows(2) {
                    let (a, b) = (ink(w[0]), ink(w[1]));
                    assert!(
                        a.right() + 2.0 * zoom < b.left(),
                        "{run}: {w:?} {a:?} {b:?}"
                    );
                }
                // the line under the selector; the module's own switch says ACTIVE too
                let under = Rect::from_min_max(
                    pos2(ink("MIX").left(), ink("IN").bottom()),
                    pos2(ink("ATTACK").left(), ink("SOLO").top()),
                );
                let says = |s: &str| all.iter().any(|(t, r)| t == s && under.contains_rect(*r));
                assert_eq!(says("ACTIVE"), cabled, "{run}");
                assert_eq!(says("NO CABLE"), !cabled, "{run}");
            }
        }
    }
}

/// AC #1, #8: the machines are in every rack, in their order, without a cable: the default one,
/// New, a factory preset, a file of before.
#[test]
fn the_machines_come_in_every_rack_uncabled() {
    let check = |rack: &MasterRack, what: &str| {
        let plates = super::super::plate::plates(&rack.settings.patch);
        assert_eq!(plates[3..7], [0, 1, 2, 3].map(Plate::Machine), "{what}");
        assert_eq!(rack.settings.patch.machines(), [false; 4], "{what}");
    };
    let mut rack = MasterRack::default();
    check(&rack, "default");
    for p in super::super::factory_presets() {
        rack.apply(p.settings);
        check(&rack, p.name);
    }
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/old_rbr");
    let mut n = 0;
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        if e.path().extension().is_some_and(|x| x == "rbr") {
            let text = std::fs::read_to_string(e.path()).unwrap();
            rack.apply_rack(rack_file::from_text_rack(&text).unwrap().0);
            check(&rack, &e.path().display().to_string());
            n += 1;
        }
    }
    assert!(n > 0);
}

/// The machines' cables are kept in the `.rbr` by their own names; one more end for an input
/// that is taken is dropped and counted.
#[test]
fn the_rbr_keeps_the_machines_cables() {
    let mut s = rack_file::default_rack();
    let end = s.patch.len();
    let mix = s.insert(ModuleKind::Mixer, end).unwrap().module;
    s.patch.disconnect(mix.input(0));
    for k in 0..MACHINES {
        let from = ModuleRef::machine(k).output(0);
        s.patch.connect(from, mix.input(k as u8)).unwrap();
    }
    let text = to_text(&s);
    for name in ["machine_303a", "machine_303b", "machine_808", "machine_909"] {
        assert_eq!(
            text.matches(&format!("\"{name}.out\"")).count(),
            1,
            "{text}"
        );
    }
    let (read, _, _) = rack_file::from_text_rack(&text).unwrap();
    assert_eq!(read, s);
    assert_eq!(read.patch.machines(), [true; 4]);
}
