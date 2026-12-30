//! The module column and the dragging in a headless egui context: the whole window (`show`)
//! with real pointer events.

use eframe::egui::{Color32, Key, Modifiers};
use orb_engine::master_rack::params::{self, ParamRef};
use orb_engine::master_rack::{
    CvMeter, CvOutput, CvSource, MASTER_IN_MIX, PortRef, RackCvCable, RackSettings,
};

use super::super::arrows::arrow_id;
use super::super::edge_scroll;
use super::super::lfo_skin;
use super::super::plate::{module_name, plates};
use super::super::tests::{texts, textured};
use super::super::{RackTrims, ScrewTurn, fmt_db, patch, show};
use super::*;
use crate::art;
use crate::rack_file;
use crate::settings::RackTexture;

/// A screen tall enough for the whole rack at 1.5x, with room at its left for the column.
const SCREEN: egui::Vec2 = vec2(2300.0, 5200.0);
const ZOOMS: [f32; 4] = [0.75, 1.0, 1.25, 1.5];

fn eq(inst: u8) -> ModuleRef {
    ModuleRef::new(ModuleKind::Eq, inst)
}

/// The rack's window in a context of its own.
struct Win {
    ctx: egui::Context,
    rack: MasterRack,
    shapes: Vec<egui::epaint::ClippedShape>,
    /// The time between two frames, seconds.
    dt: f32,
    /// Whether the program's window has the focus.
    focused: bool,
}

impl Win {
    /// The window at `zoom`, pulled to nearly the screen's height by its bottom edge.
    fn new(zoom: f32, texture: RackTexture) -> Self {
        let mut w = Win {
            ctx: egui::Context::default(),
            rack: MasterRack {
                open: true,
                zoom,
                texture,
                ..Default::default()
            },
            shapes: vec![],
            dt: 1.0 / 60.0,
            focused: true,
        };
        w.rack.settings.active = true;
        w.frames(3);
        let r = w.rect();
        let edge = pos2(r.center().x, r.bottom());
        w.drag(edge, pos2(edge.x, SCREEN.y - 10.0));
        w.frames(3);
        assert!(w.rect().height() > 4000.0, "{:?}", w.rect());
        w
    }

    /// One frame; whether the rack changed (the app then sends it to the player).
    fn frame(&mut self, events: Vec<egui::Event>) -> bool {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)),
            max_texture_side: Some(1 << 14),
            events,
            predicted_dt: self.dt,
            focused: self.focused,
            ..Default::default()
        };
        crate::app::no_previews(&self.ctx);
        let mut changed = false;
        let panel = Rect::from_min_size(Pos2::ZERO, vec2(SCREEN.x, 900.0));
        let mut out = self.ctx.run_ui(input, |ui| {
            changed = show(ui.ctx(), &mut self.rack, panel);
        });
        out.textures_delta.clear();
        crate::app::flush_part_textures(&self.ctx);
        self.shapes = out.shapes;
        changed
    }

    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.frame(vec![]);
        }
    }

    /// The window's rectangle on the screen.
    fn rect(&self) -> Rect {
        let id = Id::unique("master_rack_window");
        self.ctx.memory(|m| m.area_rect(id)).expect("the window")
    }

    fn button(pos: Pos2, button: PointerButton, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: Default::default(),
        }
    }

    /// Presses at `from` and moves to `to`, the button still down.
    fn pick(&mut self, from: Pos2, to: Pos2) -> bool {
        let mut changed = false;
        for events in [
            vec![egui::Event::PointerMoved(from)],
            vec![Self::button(from, PointerButton::Primary, true)],
            vec![egui::Event::PointerMoved(from + vec2(0.0, 12.0))],
            vec![egui::Event::PointerMoved(to)],
            vec![],
        ] {
            changed |= self.frame(events);
        }
        changed
    }

    /// Drags from `from` to `to`; whether the rack changed.
    fn drag(&mut self, from: Pos2, to: Pos2) -> bool {
        let mut changed = self.pick(from, to);
        changed |= self.frame(vec![Self::button(to, PointerButton::Primary, false)]);
        // twice: outside a frame egui gives the widgets' places of the one before the last
        changed |= self.frame(vec![]);
        changed | self.frame(vec![])
    }

    fn click(&mut self, at: Pos2, b: PointerButton) -> bool {
        let mut changed = self.frame(vec![egui::Event::PointerMoved(at)]);
        changed |= self.frame(vec![Self::button(at, b, true)]);
        changed |= self.frame(vec![Self::button(at, b, false)]);
        changed | self.frame(vec![])
    }

    /// The middle of the highest text `text` on the screen.
    fn text(&self, text: &str) -> Option<Pos2> {
        texts(&self.shapes)
            .iter()
            .filter(|t| t.galley.text() == text)
            .map(|t| t.pos + t.galley.rect.center().to_vec2())
            .min_by(|a, b| a.y.total_cmp(&b.y))
    }

    /// Whether the rack changed with the second click.
    fn double_click(&mut self, at: Pos2) -> bool {
        let mut changed = false;
        // long enough after the last press that the two are no third and fourth click
        self.frames(60);
        self.frame(vec![egui::Event::PointerMoved(at)]);
        for pressed in [true, false, true, false] {
            changed |= self.frame(vec![Self::button(at, PointerButton::Primary, pressed)]);
        }
        changed
    }

    /// The middle of the text `text` on `plate`.
    fn text_in(&self, plate: Plate, text: &str) -> Option<Pos2> {
        let r = self.plate(plate);
        texts(&self.shapes)
            .iter()
            .filter(|t| t.galley.text() == text)
            .map(|t| t.pos + t.galley.rect.center().to_vec2())
            .find(|p| r.contains(*p))
    }

    /// Picks `name` in the header's preset list, which shows `now`.
    fn pick_preset(&mut self, now: &str, name: &str) {
        let list = self.text_in(Plate::Header, now).expect("the list");
        self.click(list, PointerButton::Primary);
        self.frames(2);
        let item = self.text(name).expect("the preset");
        assert!(self.click(item, PointerButton::Primary), "{name}");
        self.frames(2);
    }

    /// How many modulation rings (their dots) are drawn in `r`, at zoom 1.
    fn rings(&self, r: Rect) -> usize {
        self.rings_in(r, live::RING) + self.rings_in(r, lfo_skin::RING)
    }

    /// The live rings in `r` whose dot is `color`.
    fn rings_in(&self, r: Rect, color: Color32) -> usize {
        fn walk(s: &egui::Shape, r: Rect, color: Color32) -> usize {
            match s {
                egui::Shape::Vec(v) => v.iter().map(|s| walk(s, r, color)).sum(),
                egui::Shape::Circle(c) => {
                    let dot = c.radius == live::DOT_RADIUS && c.fill == color;
                    usize::from(dot && r.contains(c.center))
                }
                _ => 0,
            }
        }
        self.shapes.iter().map(|c| walk(&c.shape, r, color)).sum()
    }

    /// Shows or hides the column with the top bar's MODULES switch.
    fn toggle(&mut self) {
        let at = self.text("MODULES").expect("the switch");
        self.click(at, PointerButton::Primary);
        self.frames(2);
    }

    /// The middle of the widget `id` on the screen.
    fn widget(&self, id: Id) -> Pos2 {
        let r = self.ctx.read_response(id).expect("the widget is drawn");
        let c = r.rect.center();
        self.ctx
            .layer_transform_to_global(r.layer_id)
            .map_or(c, |t| t * c)
    }

    /// The handle of module `m`.
    fn handle(&self, m: ModuleRef) -> Pos2 {
        self.widget(Id::unique(("master_rack_module", m)))
    }

    /// Where `plate` is on the screen.
    fn plate(&self, plate: Plate) -> Rect {
        let at = self.rack.plates.iter().find(|(p, _)| *p == plate);
        self.rack.column.to_window * at.expect("the plate is drawn").1
    }

    /// A place over the top edge of `plate`.
    fn above(&self, plate: Plate) -> Pos2 {
        let r = self.plate(plate);
        pos2(r.center().x, r.top() + 4.0)
    }

    fn modules(&self) -> Vec<ModuleRef> {
        self.rack.settings.patch.modules().to_vec()
    }
}

/// AC #1: the MODULES switch shows the column and hides it; the window is wider by the column
/// while it is shown, to the left, and every plate of the rack stays where it was on the
/// screen, at its size.
#[test]
fn the_column_widens_the_window_to_the_left_and_leaves_the_rack() {
    for zoom in ZOOMS {
        let mut w = Win::new(zoom, RackTexture::Off);
        let before = w.rect();
        let on_screen = |w: &Win| -> Vec<Rect> {
            w.rack
                .plates
                .iter()
                .map(|(_, r)| w.rack.column.to_window * *r)
                .collect()
        };
        let plates = on_screen(&w);
        let near = |a: Rect, b: Rect| {
            (a.min - b.min).length() < 1.01 && (a.size() - b.size()).length() < 0.01
        };
        assert!(!w.rack.column.shown(), "hidden at first");
        w.toggle();
        assert!(w.rack.column.shown());
        let shown = w.rect();
        assert!((shown.width() - before.width() - COLUMN_W).abs() < 0.01);
        assert!(
            (shown.right() - before.right()).abs() < 1.01,
            "zoom {zoom}: {shown:?} was {before:?}"
        );
        assert_eq!(shown.height(), before.height());
        for (a, b) in on_screen(&w).into_iter().zip(&plates) {
            assert!(near(a, *b), "zoom {zoom}: {a:?} was {b:?}");
        }
        assert!(w.rack.column.rect.right() < w.rack.column.view.left());
        w.toggle();
        assert!(near(w.rect(), before), "{:?} was {before:?}", w.rect());
        for (a, b) in on_screen(&w).into_iter().zip(&plates) {
            assert!(near(a, *b), "zoom {zoom}: {a:?} was {b:?}");
        }
    }
}

/// AC #2: each kind has its name, its count and its front, small, in the skin of the rack.
#[test]
fn every_kind_has_its_name_and_its_front_in_the_skin() {
    // the parts' files depend on the look, which other tests change
    let _look = art::LookGuard::take();
    for texture in [RackTexture::Off, RackTexture::Grain] {
        let mut w = Win::new(1.0, texture);
        w.toggle();
        w.frames(2);
        let column = w.rack.column.rect;
        let all = texts(&w.shapes);
        let inside = |p: Pos2| column.contains(p);
        for kind in ModuleKind::MOVABLE {
            let name = kind_name(kind);
            let named = all.iter().any(|t| inside(t.pos) && t.galley.text() == name);
            assert!(named, "{name}");
            // the front's own title, at about a quarter of its size
            let title = all.iter().find(|t| {
                let small = t.galley.rect.height() < 6.0;
                small && inside(t.pos) && t.galley.text().starts_with(name)
            });
            assert!(title.is_some(), "{texture:?}: the front of {name}");
            assert!(w.rack.column.heights[&kind] > 40.0, "{name}");
        }
        let plates = |name| {
            let part = art::part(name).expect(name);
            let ids = crate::app::part_texture_ids(&w.ctx, part.uri);
            textured(&w.shapes)
                .into_iter()
                .filter(|(id, r, _)| inside(r.center()) && ids.iter().any(|(g, _)| g == id))
                .count()
        };
        // ORB-LFO2000 has its own aluminum at every SKIN, the other kinds the grain of SKIN 2
        let want = if texture == RackTexture::Grain { 11 } else { 0 };
        assert_eq!(plates("rack_grain"), want, "{texture:?}");
        assert_eq!(plates("rack_face_lfo"), 1, "{texture:?}");
    }
}

/// AC #2: a kind with its four copies in the rack cannot be dragged, and no kind when the
/// rack holds 24 modules.
#[test]
fn a_kind_at_its_limit_cannot_be_dragged() {
    let mut w = Win::new(0.75, RackTexture::Off);
    w.toggle();
    while w.rack.settings.patch.count(ModuleKind::Eq) < MAX_COPIES {
        assert!(w.rack.insert_module(ModuleKind::Eq, 0));
    }
    w.frames(2);
    assert!(w.text("4 / 4").is_some());
    let to = w.above(Plate::MasterOut);
    let before = w.rack.settings;
    let from = w.widget(cell_id(ModuleKind::Eq));
    assert!(!w.pick(from, to));
    assert_eq!(w.rack.column.held, None, "it is not taken");
    w.frame(vec![Win::button(to, PointerButton::Primary, false)]);
    assert_eq!(w.rack.settings, before);
    // another kind still can
    let from = w.widget(cell_id(ModuleKind::Vinyl));
    assert!(w.drag(from, to));
    for kind in [ModuleKind::Splitter, ModuleKind::Mixer, ModuleKind::Lfo] {
        while w.rack.settings.patch.len() < MAX_MODULES
            && w.rack.settings.patch.count(kind) < MAX_COPIES
        {
            assert!(w.rack.insert_module(kind, 0));
        }
    }
    assert_eq!(w.rack.settings.patch.len(), MAX_MODULES);
    w.frames(2);
    let before = w.rack.settings;
    let from = w.widget(cell_id(ModuleKind::Rotary));
    let to = w.above(Plate::MasterIn);
    assert!(!w.drag(from, to));
    assert_eq!(w.rack.settings, before, "the rack is full");
}

/// AC #3: a kind dragged from the column is inserted between the two modules where it is let
/// go, with its default settings, cabled into the chain, at every zoom.
#[test]
fn a_module_dragged_from_the_column_goes_between_two() {
    for zoom in ZOOMS {
        let mut w = Win::new(zoom, RackTexture::Off);
        w.toggle();
        w.rack.settings.banks[1].eq.output_db = 5.0;
        // the module under the new one: ORB-EQ1 #1, second in the rack
        let below = eq(0);
        let from = w.widget(cell_id(ModuleKind::Eq));
        let to = w.above(Plate::Module(below));
        assert!(w.drag(from, to), "zoom {zoom}: the player gets it");
        let m = w.modules();
        assert_eq!(m.len(), 11);
        assert_eq!(m[1..3], [eq(1), below], "zoom {zoom}");
        let patch = &w.rack.settings.patch;
        let mix = ModuleRef::MASTER_IN.output(MASTER_IN_MIX);
        assert_eq!(patch.source(eq(1).input(0)), Some(mix));
        assert_eq!(patch.source(below.input(0)), Some(eq(1).output(0)));
        let default = MasterRackSettings::default().eq;
        assert_eq!(w.rack.settings.banks[1].eq, default);
        assert_eq!(w.rack.selected_preset, CUSTOM);
        // its plate is drawn there, with its number, and its knobs are its own bank's
        assert!(w.plate(Plate::Module(eq(1))).top() < w.plate(Plate::Module(below)).top());
        let handle = Id::unique(("eq_handle", 1usize, 1usize));
        let p = w.widget(handle);
        let first = w.rack.settings.banks[0].eq;
        assert!(w.drag(p, p + vec2(30.0, 18.0)));
        assert_eq!(w.rack.settings.banks[0].eq, first);
        assert_ne!(w.rack.settings.banks[1].eq, default, "zoom {zoom}");
    }
}

/// AC #3: every kind can be dragged in, first and last.
#[test]
fn every_kind_is_dragged_in() {
    let mut w = Win::new(0.75, RackTexture::Off);
    w.toggle();
    for (i, kind) in ModuleKind::MOVABLE.into_iter().enumerate() {
        let n = w.rack.settings.patch.count(kind);
        let from = w.widget(cell_id(kind));
        // over MASTER IN is the first place, over MASTER OUT the last
        let end = if i % 2 == 0 {
            Plate::MasterIn
        } else {
            Plate::MasterOut
        };
        let to = w.above(end);
        if !w.rack.column.view.contains(to) {
            panic!("{end:?} is out of the view: {to:?}");
        }
        if w.rack.settings.patch.len() == MAX_MODULES {
            break;
        }
        assert!(w.drag(from, to), "{kind:?}");
        assert_eq!(w.rack.settings.patch.count(kind), n + 1);
        let m = w.modules();
        let at = if i % 2 == 0 { m[0] } else { m[m.len() - 1] };
        assert_eq!(at.kind, kind);
        w.frames(1);
    }
}

/// AC #3: a module dragged by its title moves, with its settings; let go where it was, or with
/// Escape, nothing changes.
#[test]
fn a_module_dragged_in_the_rack_moves() {
    for zoom in ZOOMS {
        let mut w = Win::new(zoom, RackTexture::Off);
        let first = eq(0);
        let start = w.modules();
        w.rack.settings.banks[0].eq.output_db = 3.0;
        // above ORB-LFO2000
        let to = w.above(Plate::Module(ModuleRef::new(ModuleKind::Lfo, 0)));
        assert!(w.drag(w.handle(first), to), "zoom {zoom}");
        assert_eq!(w.modules()[0], first);
        assert_eq!(w.modules().len(), start.len());
        assert_eq!(w.rack.settings.banks[0].eq.output_db, 3.0);
        // down again, over ORB-LIMAX's lower half: last
        let last = w.plate(Plate::Module(ModuleRef::new(ModuleKind::Limiter, 0)));
        let to = pos2(last.center().x, last.bottom() - 4.0);
        assert!(w.drag(w.handle(first), to));
        assert_eq!(w.modules().last(), Some(&first), "zoom {zoom}");
        // where it was: the patch keeps even a cable taken out by hand
        w.rack.settings.patch.disconnect(first.input(0));
        w.frames(1);
        let before = w.rack.settings;
        let at = w.handle(first);
        assert!(!w.drag(at, at + vec2(40.0, 3.0)));
        assert_eq!(w.rack.settings, before);
        // Escape
        let to = w.above(Plate::MasterIn);
        w.pick(at, to);
        assert_eq!(w.rack.column.held, Some(Held::Module(first)));
        let escape = egui::Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        assert!(!w.frame(vec![escape]));
        assert!(!w.frame(vec![Win::button(to, PointerButton::Primary, false)]));
        assert_eq!(w.rack.settings, before);
        // outside the window
        assert!(!w.drag(at, pos2(2.0, 2.0)));
        assert_eq!(w.rack.settings, before);
    }
}

/// AC #3: dragged to the column, or with Remove of the right click, a module is taken out with
/// its CV cables, and the gap is cabled.
#[test]
fn a_module_goes_out_by_the_column_or_remove() {
    use orb_engine::master_rack::params::ParamRef;
    use orb_engine::master_rack::{CvOutput, RackCvCable};
    for zoom in ZOOMS {
        let mut w = Win::new(zoom, RackTexture::Off);
        w.toggle();
        let freq = ParamRef::from_key("eq.band3.freq").unwrap();
        let cable = RackCvCable {
            from: CvOutput::SUM.into(),
            to: freq.into(),
            trim: 0.9,
        };
        w.rack.settings.cv.plug(cable).unwrap();
        let to = w.rack.column.rect.center();
        assert!(w.drag(w.handle(eq(0)), to), "zoom {zoom}");
        let patch = &w.rack.settings.patch;
        assert!(!patch.contains(eq(0)));
        let stereo = ModuleRef::new(ModuleKind::Stereo, 0);
        let vinyl = ModuleRef::new(ModuleKind::Vinyl, 0);
        let mix = ModuleRef::MASTER_IN.output(MASTER_IN_MIX);
        assert_eq!(patch.source(stereo.input(0)), Some(mix));
        assert!(w.rack.settings.cv.is_empty(), "its CV cable comes off");
        assert_eq!(w.rack.cv.trim(&w.rack.settings.cv, freq), 0.5);
        // Remove
        w.frames(2);
        let at = w.handle(stereo);
        w.click(at, PointerButton::Secondary);
        let remove = w.text("Remove").expect("the menu");
        assert!(w.click(remove, PointerButton::Primary), "zoom {zoom}");
        assert!(!w.rack.settings.patch.contains(stereo));
        assert_eq!(w.rack.settings.patch.source(vinyl.input(0)), Some(mix));
        assert_eq!(w.modules().len(), 8);
    }
}

/// AC #3: the header, the meters, MASTER IN, the machines (task-275) and MASTER OUT cannot be
/// taken.
#[test]
fn the_fixed_plates_stay() {
    let mut w = Win::new(1.0, RackTexture::Off);
    w.toggle();
    let before = w.rack.settings;
    for plate in [
        Plate::Header,
        Plate::Meters,
        Plate::MasterIn,
        Plate::Machine(0),
        Plate::Machine(1),
        Plate::Machine(2),
        Plate::Machine(3),
        Plate::MasterOut,
    ] {
        let from = w.plate(plate).left_top() + vec2(60.0, 18.0);
        for to in [w.rack.column.rect.center(), w.above(Plate::Module(eq(0)))] {
            assert!(!w.pick(from, to), "{plate:?}");
            assert_eq!(w.rack.column.held, None, "{plate:?}");
            w.frame(vec![Win::button(to, PointerButton::Primary, false)]);
            assert_eq!(w.rack.settings, before, "{plate:?}");
        }
        w.click(from, PointerButton::Secondary);
        assert!(w.text("Remove").is_none(), "{plate:?}");
    }
    let fixed = ModuleRef::MASTER_OUT;
    assert!(!w.rack.remove_module(fixed) && !w.rack.move_module(fixed, 0));
    assert_eq!(w.rack.settings, before);
}

/// AC #4: for any patch the back draws the plates of the front, each at the front's place and
/// height, at every zoom; every copy has its jacks.
#[test]
fn the_back_is_aligned_with_the_front_for_any_patch() {
    for zoom in ZOOMS {
        for n in 0..3 {
            let mut w = Win::new(zoom, RackTexture::Off);
            let r = &mut w.rack;
            match n {
                0 => {}
                1 => {
                    for kind in [
                        ModuleKind::Eq,
                        ModuleKind::Splitter,
                        ModuleKind::Mixer,
                        ModuleKind::Lfo,
                        ModuleKind::Limiter,
                    ] {
                        assert!(r.insert_module(kind, 3));
                    }
                    assert!(r.move_module(ModuleRef::new(ModuleKind::Lfo, 0), 9));
                    assert!(r.remove_module(ModuleRef::new(ModuleKind::Stereo, 0)));
                }
                _ => {
                    for m in r.settings.patch.modules().to_vec() {
                        assert!(r.remove_module(m));
                    }
                }
            }
            w.frames(3);
            let front = w.rack.plates.clone();
            let listed: Vec<Plate> = front.iter().map(|&(p, _)| p).collect();
            assert_eq!(listed, plates(&w.rack.settings.patch));
            w.rack.flip();
            w.frames(3);
            assert!(w.rack.flipped);
            let back = &w.rack.plates;
            assert_eq!(back.len(), front.len());
            for (f, b) in front.iter().zip(back) {
                assert_eq!(f.0, b.0);
                assert!(
                    (f.1.min - b.1.min).length() < 0.01,
                    "{zoom} {n}: {f:?} {b:?}"
                );
                assert!(
                    (f.1.max - b.1.max).length() < 0.01,
                    "{zoom} {n}: {f:?} {b:?}"
                );
                for id in patch::plate_inputs(b.0) {
                    let at = w.rack.cv.pos(patch::Jack::In(id));
                    assert!(b.1.contains(at.expect("a jack")), "{}", id.key());
                }
            }
        }
    }
}

/// A module held near the edge of the rack's view scrolls it, so it can go to a place out of
/// sight.
#[test]
fn a_held_module_scrolls_the_rack_at_its_edge() {
    let mut w = Win::new(1.5, RackTexture::Off);
    // the window 1400 points high: the first modules show under the machines, and the rack is
    // still longer than the view, so there is somewhere to scroll
    let r = w.rect();
    let edge = pos2(r.center().x, r.bottom());
    w.drag(edge, pos2(edge.x, r.top() + 1400.0));
    w.frames(3);
    let view = w.rack.column.view;
    assert!(w.plate(Plate::MasterOut).bottom() > view.bottom() + 100.0);
    let top = w.plate(Plate::Header).top();
    let lfo = ModuleRef::new(ModuleKind::Lfo, 0);
    w.pick(w.handle(lfo), pos2(view.center().x, view.bottom() - 5.0));
    w.frames(30);
    let now = w.plate(Plate::Header).top();
    assert!(now < top - 100.0, "{now} {top}");
    // the cables' rule (task-282): a second beyond the edge is its maximum
    w.move_to(pos2(view.center().x, view.bottom() + 20.0));
    w.frames(1);
    let from = w.plate(Plate::Header).top();
    w.frames(60);
    let went = from - w.plate(Plate::Header).top();
    assert!((went - edge_scroll::MAX_SPEED).abs() < 8.0, "{went}");
    w.frame(vec![egui::Event::PointerMoved(view.center())]);
    w.frames(1);
    let held = w.plate(Plate::Header).top();
    w.frames(5);
    assert_eq!(w.plate(Plate::Header).top(), held, "it stops");
}

/// The back of the rack at `zoom` at its top, in a window 900 points high (higher when
/// zoomed in, so that the LFO's outputs are in the view).
fn short_back(zoom: f32) -> Win {
    let mut w = back(zoom, RackTexture::Off);
    let r = w.rect();
    let edge = pos2(r.center().x, r.bottom());
    w.drag(edge, pos2(edge.x, r.top() + 900.0 * zoom.max(1.0)));
    w.frames(3);
    w
}

impl Win {
    /// How far down the rack is scrolled, from where the header was.
    fn scrolled(&self, top: f32) -> f32 {
        top - self.plate(Plate::Header).top()
    }

    fn jack(&self, jack: patch::Jack) -> Pos2 {
        self.rack.column.to_window * self.rack.cv.pos(jack).expect("the jack is drawn")
    }

    fn move_to(&mut self, at: Pos2) {
        self.frame(vec![egui::Event::PointerMoved(at)]);
    }

    fn release_at(&mut self, at: Pos2) {
        self.frame(vec![Self::button(at, PointerButton::Primary, false)]);
    }

    fn escape(&mut self) {
        self.frame(vec![egui::Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]);
    }

    /// Whether a circle is drawn at `at` (a cable's plug).
    fn plug_at(&self, at: Pos2) -> bool {
        fn walk(s: &egui::Shape, at: Pos2) -> bool {
            match s {
                egui::Shape::Vec(v) => v.iter().any(|s| walk(s, at)),
                egui::Shape::Circle(c) => c.center.distance(at) < 0.5,
                _ => false,
            }
        }
        self.shapes.iter().any(|c| walk(&c.shape, at))
    }
}

/// The two cables of the tests: a CV one from LFO 1's first output, an audio one from MASTER
/// IN's mix.
fn held_jacks() -> [patch::Jack; 2] {
    let mix = PortRef {
        module: ModuleRef::MASTER_IN,
        port: MASTER_IN_MIX,
    };
    [
        patch::Jack::Out(CvSource::from_index(0).unwrap()),
        patch::Jack::AudioOut(mix),
    ]
}

/// AC #1, #4 (task-282): a CV and an audio cable held near the bottom or the top of the view
/// scroll the back that way; out of the bands, let go or with Escape it stays.
#[test]
fn a_held_cable_scrolls_the_rack_at_its_edges() {
    for jack in held_jacks() {
        for escape in [false, true] {
            let mut w = short_back(1.0);
            let top = w.plate(Plate::Header).top();
            let view = w.rack.column.view;
            let low = pos2(view.center().x, view.bottom() - 2.0);
            w.pick(w.jack(jack), low);
            assert!(w.rack.cv.grab.is_some(), "{jack:?}");
            w.frames(60);
            let down = w.scrolled(top);
            assert!(down > 300.0, "{jack:?}: {down}");
            w.move_to(view.center());
            w.frames(1);
            let held = w.scrolled(top);
            w.frames(5);
            assert_eq!(w.scrolled(top), held, "out of the bands it stops");
            // the top band: back up
            let high = pos2(view.center().x, view.top() + 2.0);
            w.move_to(high);
            w.frames(20);
            let up = w.scrolled(top);
            assert!(up < held - 80.0 && up > 0.0, "{up} {held}");
            if escape {
                w.escape();
            } else {
                w.release_at(high);
            }
            assert!(w.rack.cv.grab.is_none());
            w.frames(1);
            let still = w.scrolled(top);
            w.frames(10);
            assert_eq!(w.scrolled(top), still, "let go it stops, escape: {escape}");
        }
    }
}

/// AC #2: the speed is in points per second, the same at 30, 60 and 144 frames per second and
/// at every zoom.
#[test]
fn the_scroll_speed_does_not_depend_on_the_frame_rate() {
    let max = edge_scroll::MAX_SPEED;
    for zoom in [1.0, 1.5] {
        for fps in [30, 60, 144] {
            let mut w = short_back(zoom);
            w.dt = 1.0 / fps as f32;
            let view = w.rack.column.view;
            let x = view.center().x;
            let mid = view.center();
            w.pick(w.jack(held_jacks()[0]), mid);
            let top = w.plate(Plate::Header).top();
            // a second beyond the edge, then one halfway into the band: a quarter the speed
            for (y, speed) in [
                (view.bottom() + 40.0, max),
                (view.bottom() - edge_scroll::BAND / 2.0, max / 4.0),
            ] {
                let before = w.scrolled(top);
                w.move_to(pos2(x, y));
                w.frames(fps - 1);
                w.move_to(mid);
                w.frames(1);
                let went = w.scrolled(top) - before;
                assert!((went - speed).abs() < 8.0, "{zoom}x {fps} fps: {went}");
            }
        }
    }
}

/// AC #3: the end of the held cable stays under the pointer while the rack scrolls, and it is
/// dropped on a jack that was out of view.
#[test]
fn a_cable_is_dropped_on_a_jack_that_was_out_of_view() {
    for zoom in [1.0, 1.5] {
        let mut w = short_back(zoom);
        let view = w.rack.column.view;
        let from = patch::Jack::Out(CvSource::from_index(0).unwrap());
        let to = param("limiter.ceiling_db");
        assert!(w.jack(patch::Jack::In(to)).y > view.bottom() + 100.0);
        let low = pos2(view.center().x, view.bottom() - 2.0);
        w.pick(w.jack(from), low);
        // in view and clear of the band, where the rack stays still
        let seen = view.bottom() - edge_scroll::BAND - 12.0;
        for n in 0.. {
            let before = w.jack(patch::Jack::In(to)).y;
            if before < seen {
                break;
            }
            w.frame(vec![]);
            assert!(w.plug_at(low), "{zoom}: the end is at the pointer");
            assert!(
                n < 2 || w.jack(patch::Jack::In(to)).y < before,
                "{zoom}: it moves"
            );
        }
        w.move_to(view.center());
        w.frames(2);
        let at = w.jack(patch::Jack::In(to));
        assert!(view.contains(at), "{at:?}");
        w.move_to(at);
        w.release_at(at);
        let c = w.rack.settings.cv.cable_into(to).expect("plugged");
        assert_eq!(patch::Jack::Out(c.from), from, "{zoom}");
    }
}

/// A cable let go outside the view changes nothing, CV and audio, a picked-up end and a new
/// cable alike: over a jack out of sight that would take it, and over the top bar. On an empty
/// place of the rack in the view a picked-up end is still pulled out.
#[test]
fn a_cable_let_go_outside_the_view_changes_nothing() {
    let [out, mix] = held_jacks();
    let ceiling = param("limiter.ceiling_db");
    let patch::Jack::AudioOut(mix_port) = mix else {
        unreachable!()
    };
    for audio in [false, true] {
        for plugged in [false, true] {
            let what = format!("audio {audio}, plugged {plugged}");
            let mut w = short_back(1.0);
            let end = PortRef {
                module: ModuleRef::MASTER_OUT,
                port: 0,
            };
            // the jack to start on, and the one out of sight that would take the cable
            let (from, hidden) = if audio {
                let patch = &mut w.rack.settings.patch;
                let last = patch.source(end).expect("cabled");
                assert!(patch.disconnect(end).is_some());
                assert!(patch.disconnect_output(mix_port).is_some());
                if plugged {
                    patch.connect(mix_port, end).unwrap();
                    (mix, patch::Jack::AudioOut(last))
                } else {
                    (mix, patch::Jack::AudioIn(end))
                }
            } else {
                if plugged {
                    let cable = RackCvCable {
                        from: CvSource::from_index(0).unwrap(),
                        to: param("eq.output_db").into(),
                        trim: 0.5,
                    };
                    w.rack.settings.cv.plug(cable).unwrap();
                }
                (out, patch::Jack::In(ceiling))
            };
            w.frames(2);
            let view = w.rack.column.view;
            let below = w.jack(hidden);
            assert!(below.y > view.bottom() + 20.0, "{what}: {below:?}");
            let bar = w.text("FLIP RACK").expect("the top bar");
            assert!(bar.y < view.top() && view.x_range().contains(bar.x));
            let before = w.rack.settings;
            for at in [below, bar] {
                w.pick(w.jack(from), view.center());
                assert!(w.rack.cv.grab.is_some(), "{what}");
                // moved and let go in one frame: nothing scrolls first
                w.frame(vec![
                    egui::Event::PointerMoved(at),
                    Win::button(at, PointerButton::Primary, false),
                ]);
                w.frames(2);
                assert!(w.rack.cv.grab.is_none(), "{what}");
                assert_eq!(w.rack.settings, before, "{what}: {at:?}");
            }
            // inside the view, on nothing
            let empty = pos2(view.left() + 4.0, view.center().y);
            w.drag(w.jack(from), empty);
            assert_eq!(w.rack.settings != before, plugged, "{what}");
        }
    }
}

/// The scroll stops while the window has no focus, and an offset of a frame that drew no
/// scroll area is not kept.
#[test]
fn the_edge_scroll_needs_the_focus_and_keeps_no_stale_offset() {
    let mut w = short_back(1.0);
    let top = w.plate(Plate::Header).top();
    let view = w.rack.column.view;
    let low = pos2(view.center().x, view.bottom() - 2.0);
    w.pick(w.jack(held_jacks()[0]), low);
    w.frames(10);
    w.focused = false;
    w.frames(2);
    let still = w.scrolled(top);
    w.frames(10);
    assert_eq!(w.scrolled(top), still);
    w.focused = true;
    w.frames(10);
    assert!(w.scrolled(top) > still);
    assert!(w.rack.edge_scroll.is_some());
    w.rack.open = false;
    w.frame(vec![]);
    assert!(w.rack.edge_scroll.is_none());
}

/// AC #4: it stops at the ends of the rack, and nothing scrolls while nothing is held.
#[test]
fn the_edge_scroll_stops_at_the_ends_and_needs_a_held_thing() {
    let mut w = short_back(1.0);
    let top = w.plate(Plate::Header).top();
    let view = w.rack.column.view;
    let low = pos2(view.center().x, view.bottom() - 2.0);
    let high = pos2(view.center().x, view.top() + 2.0);
    // nothing held: the pointer resting or dragged in a band
    w.move_to(low);
    w.frames(30);
    assert_eq!(w.scrolled(top), 0.0);
    let empty = pos2(view.left() + 4.0, view.center().y);
    w.drag(empty, pos2(empty.x, low.y));
    assert_eq!(w.scrolled(top), 0.0);
    // at the top there is nowhere to go
    let jack = held_jacks()[0];
    w.pick(w.jack(jack), high);
    w.frames(20);
    assert_eq!(w.scrolled(top), 0.0);
    // to the end and no further
    w.move_to(low);
    w.frames(600);
    let end = w.scrolled(top);
    assert!(w.plate(Plate::MasterOut).bottom() <= view.bottom() + 1.0);
    for _ in 0..5 {
        w.frame(vec![]);
        assert_eq!(w.scrolled(top), end, "still at the end");
    }
    w.move_to(high);
    w.frames(600);
    assert_eq!(w.scrolled(top), 0.0);
}

/// What the engine could not cable is said, and the limits too.
#[test]
fn the_notices_say_what_happened() {
    let mut rack = MasterRack::default();
    assert!(rack.insert_module(ModuleKind::Eq, 0));
    assert_eq!(rack.notice, None);
    let done = Ok(Routed {
        module: eq(1),
        skipped_in: true,
        skipped_out: false,
        skipped_key: false,
        no_output: false,
        opened: None,
    });
    assert!(rack.routed(done));
    let text = rack.notice.take().unwrap();
    assert!(
        text.starts_with("ORB-EQ1 #2: its input is not connected"),
        "{text}"
    );
    let done = Ok(Routed {
        module: ModuleRef::new(ModuleKind::ClassComp, 0),
        skipped_in: false,
        skipped_out: false,
        skipped_key: true,
        no_output: false,
        opened: None,
    });
    assert!(rack.routed(done));
    let text = rack.notice.take().unwrap();
    assert!(text.contains(": its KEY IN is not connected"), "{text}");
    while rack.insert_module(ModuleKind::Eq, 0) {}
    let text = rack.notice.take().unwrap();
    assert!(text.contains("already holds 4"), "{text}");
}

/// Beside key cables (task-283): a module that finds no output free, and what a splitter or a
/// mixer that goes or moves leaves without a cable or silent, are said.
#[test]
fn the_notices_say_what_the_key_cables_leave_unconnected() {
    let mut rack = MasterRack::default();
    rack.settings.patch = RackPatch::empty();
    rack.insert_module(ModuleKind::Splitter, 0);
    rack.insert_module(ModuleKind::ClassComp, 1);
    rack.insert_module(ModuleKind::Stereo, 2);
    let [sp, cc, st] = [
        ModuleKind::Splitter,
        ModuleKind::ClassComp,
        ModuleKind::Stereo,
    ]
    .map(|k| ModuleRef::new(k, 0));
    let p = &mut rack.settings.patch;
    p.disconnect(cc.input(0));
    p.disconnect(st.input(0));
    p.connect(sp.output(0), cc.key_in().unwrap()).unwrap();
    p.connect(sp.output(1), st.input(0)).unwrap();
    rack.notice = None;
    let was = rack.settings;

    assert!(rack.insert_module(ModuleKind::Vinyl, 1));
    let text = rack.notice.take().unwrap();
    assert!(text.contains("not connected"), "{text}");
    assert!(text.contains("no output free"), "{text}");

    for moved in [false, true] {
        rack.settings = was;
        if moved {
            assert!(rack.move_module(sp, 2));
        } else {
            assert!(rack.remove_module(sp));
        }
        let text = rack.notice.take().unwrap();
        assert!(text.contains("KEY IN has no cable now"), "{text}");
        assert!(rack.settings.patch.is_heard(ModuleRef::MASTER_IN));
    }

    // the mix leads to a KEY IN only: the machines of a mixer that goes are not heard
    rack.settings.patch = RackPatch::empty();
    rack.insert_module(ModuleKind::ClassComp, 0);
    rack.insert_module(ModuleKind::Mixer, 1);
    let mx = ModuleRef::new(ModuleKind::Mixer, 0);
    let p = &mut rack.settings.patch;
    p.disconnect(cc.input(0));
    p.disconnect(mx.input(0));
    let mix = ModuleRef::MASTER_IN.output(0);
    p.connect(mix, cc.key_in().unwrap()).unwrap();
    for k in 0..2 {
        let from = ModuleRef::machine(k).output(0);
        p.connect(from, mx.input(k as u8)).unwrap();
    }
    rack.notice = None;
    assert!(rack.remove_module(mx));
    let text = rack.notice.take().unwrap();
    assert!(text.ends_with("303 B is not heard now"), "{text}");
    // nothing lost, nothing said
    rack.apply_rack(rack_file::default_rack());
    rack.notice = None;
    assert!(rack.move_module(cc, 0) && rack.remove_module(cc));
    assert_eq!(rack.notice, None);
}

/// A factory preset (one bank) is the default patch with it in bank 1: the copies and their
/// cables go.
#[test]
fn a_factory_preset_is_the_default_patch() {
    let mut rack = MasterRack::default();
    rack.insert_module(ModuleKind::Eq, 0);
    let cable = RackCvCable {
        from: CvSource::from_index(1).unwrap(),
        to: param("eq#2.output_db").into(),
        trim: 0.25,
    };
    rack.settings.cv.plug(cable).unwrap();
    let preset = super::super::factory_presets()[1].settings;
    rack.apply(preset);
    assert_eq!(rack.settings, RackSettings::from_panel(&preset));
    assert!(!rack.settings.patch.contains(eq(1)) && rack.settings.cv.is_empty());
}

fn param(key: &str) -> ParamRef {
    ParamRef::from_key(key).unwrap()
}

/// A cable from the first LFO's sum into `to`, plugged by hand, takes its input's trim.
fn plugged_trim(rack: &mut MasterRack, to: ParamRef) -> f32 {
    let s = &mut rack.settings;
    let g = patch::grab(s, patch::Jack::Out(CvOutput::SUM.into()));
    assert!(rack.cv.drop(s, g, Some(patch::Jack::In(to))));
    s.cv.cable_into(to).unwrap().trim
}

/// Review 1: a module put in with the number of one of before does not get its trims, by
/// whichever way that one went: a new rack, a factory preset picked in the list, or Remove.
#[test]
fn a_new_copy_starts_with_the_default_trims() {
    let to = param("eq#2.output_db");
    let name = super::super::factory_presets()[0].name;
    for way in 0..4 {
        let mut w = Win::new(1.0, RackTexture::Off);
        assert!(w.rack.insert_module(ModuleKind::Eq, 0));
        let cv = &mut w.rack.settings.cv;
        w.rack.cv.set_trim(cv, to, -0.8);
        assert_eq!(w.rack.rack_trims().get(to), -0.8);
        w.frames(2);
        match way {
            0 => w.rack.apply_rack(RackSettings::default()),
            1 => w.rack.apply(MasterRackSettings::default()),
            2 => w.pick_preset("(custom)", name),
            _ => assert!(w.rack.remove_module(eq(1))),
        }
        assert!(!w.rack.settings.patch.contains(eq(1)), "way {way}");
        assert_eq!(w.rack.rack_trims().get(to), 0.5, "way {way}");
        // even a trim left behind is not the new module's
        w.rack.cv.trims.set(to, 0.9);
        assert!(w.rack.insert_module(ModuleKind::Eq, 0));
        assert_eq!(plugged_trim(&mut w.rack, to), 0.5, "way {way}");
    }
}

/// The trims of every instance go out and come back, and a plugged cable's wins.
#[test]
fn the_trims_of_every_instance_are_set_and_read() {
    let mut rack = MasterRack::default();
    for _ in 1..MAX_COPIES {
        assert!(rack.insert_module(ModuleKind::Eq, 0));
    }
    let mut trims = RackTrims::default();
    let id = param("eq.output_db").id();
    for i in 0..MAX_COPIES {
        trims.set(ParamRef::new(id, i as u8).unwrap(), 0.1 * (i + 1) as f32);
    }
    let to = param("eq#3.output_db");
    let cable = RackCvCable {
        from: CvOutput::SUM.into(),
        to: to.into(),
        trim: -0.25,
    };
    rack.settings.cv.plug(cable).unwrap();
    rack.set_rack_trims(trims.clone());
    trims.set(to, -0.25);
    assert_eq!(*rack.rack_trims(), trims);
}

/// Review 1: a song or a rack file opened while a module or a cable is in the hand lets it go:
/// the button's release does nothing to the new rack.
#[test]
fn a_new_rack_lets_go_what_is_in_the_hand() {
    let mut w = Win::new(1.0, RackTexture::Off);
    w.toggle();
    let column = w.rack.column.rect.center();
    let into = w.above(Plate::MasterOut);
    let held = [
        (Held::Module(eq(0)), w.handle(eq(0)), column),
        (
            Held::New(ModuleKind::Eq),
            w.widget(cell_id(ModuleKind::Eq)),
            into,
        ),
    ];
    for (what, from, to) in held {
        w.pick(from, to);
        assert_eq!(w.rack.column.held, Some(what));
        w.rack.apply_rack(RackSettings::default());
        assert_eq!(w.rack.column.held, None);
        assert!(!w.frame(vec![]), "{what:?}: the button is still down");
        assert!(!w.frame(vec![Win::button(to, PointerButton::Primary, false)]));
        w.frames(2);
        assert_eq!(w.rack.settings, RackSettings::default(), "{what:?}");
    }
    let s = &w.rack.settings;
    w.rack.cv.grab = Some(patch::grab(s, patch::Jack::In(param("eq.output_db"))));
    w.rack.apply_rack(RackSettings::default());
    assert!(w.rack.cv.grab.is_none());
}

/// A knob on the front of ORB-EQ1 #2 turns, shows and resets its own bank only.
#[test]
fn a_knob_of_the_second_eq_is_its_own() {
    for zoom in ZOOMS {
        let mut w = Win::new(zoom, RackTexture::Off);
        assert!(w.rack.insert_module(ModuleKind::Eq, 0));
        w.rack.settings.banks[0].eq.output_db = 3.0;
        w.frames(3);
        let first = w.rack.settings.banks[0];
        let (one, two) = (Plate::Module(eq(0)), Plate::Module(eq(1)));
        let value = |w: &Win, plate, db: f32| w.text_in(plate, &fmt_db(db)).is_some();
        let label = w.text_in(two, "OUTPUT").expect("its label");
        // the knob is over its label
        let knob = label - vec2(0.0, 40.0 * zoom);
        assert!(w.drag(knob, knob - vec2(0.0, 60.0)), "zoom {zoom}");
        let db = w.rack.settings.banks[1].eq.output_db;
        assert!(db > 1.0, "zoom {zoom}: {db}");
        assert_eq!(w.rack.settings.banks[0], first, "zoom {zoom}");
        assert!(value(&w, two, db) && !value(&w, one, db), "zoom {zoom}");
        assert!(value(&w, one, 3.0) && !value(&w, two, 3.0), "zoom {zoom}");
        assert!(w.double_click(knob), "zoom {zoom}");
        assert_eq!(w.rack.settings.banks[1].eq.output_db, 0.0);
        assert_eq!(w.rack.settings.banks[0], first, "zoom {zoom}");
    }
}

/// STORE keeps the whole rack (its copies, their settings, cables and trims), and picking it
/// in the list gives it back after a factory preset. (The rack has no undo.)
#[test]
fn store_keeps_the_copies() {
    let mut w = Win::new(1.0, RackTexture::Off);
    assert!(w.rack.insert_module(ModuleKind::Eq, 3));
    assert!(w.rack.insert_module(ModuleKind::Lfo, 0));
    w.rack.settings.banks[1].eq.output_db = -4.0;
    w.rack.settings.banks[1].lfo.cross = 0.5;
    let (plugged, free) = (param("eq#2.output_db"), param("eq#2.band3.freq"));
    let cable = RackCvCable {
        from: CvSource::new(1, CvOutput::SUM).unwrap(),
        to: plugged.into(),
        trim: 0.25,
    };
    w.rack.settings.cv.plug(cable).unwrap();
    let cv = &mut w.rack.settings.cv;
    w.rack.cv.set_trim(cv, free, -0.6);
    w.rack.new_preset_name = "two".into();
    w.frames(3);
    let kept = w.rack.settings;
    let keep = w.text("Keep in list").expect("the button");
    w.click(keep, PointerButton::Primary);
    w.frames(2);
    let name = super::super::factory_presets()[0].name;
    w.pick_preset("two", name);
    assert!(!w.rack.settings.patch.contains(eq(1)));
    assert_eq!(w.rack.cv.trim(&w.rack.settings.cv, free), 0.5);
    w.pick_preset(name, "two");
    assert_eq!(w.rack.settings, kept);
    assert_eq!(w.rack.cv.trim(&w.rack.settings.cv, free), -0.6);
    assert_eq!(w.rack.cv.trim(&w.rack.settings.cv, plugged), 0.25);
}

/// The rings of a modulation by ORB-LFO2000 #2 are on the knobs of the cables' own instances.
#[test]
fn the_second_lfos_rings_are_on_their_own_plates() {
    let mut w = Win::new(1.0, RackTexture::Off);
    w.toggle();
    assert!(w.rack.insert_module(ModuleKind::Eq, 0));
    assert!(w.rack.insert_module(ModuleKind::Lfo, 0));
    w.frames(3);
    let lfo = |inst| Plate::Module(ModuleRef::new(ModuleKind::Lfo, inst));
    let plates = [lfo(0), lfo(1), Plate::Module(eq(0)), Plate::Module(eq(1))];
    // each plate's rings are in its own color: ORB-LFO2000's on its aluminum, the rack's teal
    // on the others, and none in the other one
    let (own, teal) = (lfo_skin::RING, live::RING);
    let dots = |w: &Win| {
        let colors = [(own, teal), (own, teal), (teal, own), (teal, own)];
        std::array::from_fn(|i| {
            let (color, wrong) = colors[i];
            let r = w.plate(plates[i]);
            assert_eq!(w.rings_in(r, wrong), 0, "plate {i}");
            w.rings_in(r, color)
        })
    };
    assert_eq!(dots(&w), [0; 4]);
    let meter = |key| {
        Some(CvMeter {
            to: param(key).into(),
            norm: 0.75,
        })
    };
    let cv = &mut w.rack.meters.modules.lfo[1].cv;
    cv[CvOutput::SUM.index()] = meter("lfo#2.cross");
    cv[CvOutput::normal(0, 0).index()] = meter("eq#2.output_db");
    w.frames(2);
    assert_eq!(dots(&w), [0, 1, 0, 1]);
    assert_eq!(w.rings(w.rack.column.rect), 0, "the pictures show none");
    // and into the first instances
    let cv = &mut w.rack.meters.modules.lfo[1].cv;
    cv[CvOutput::SUM.index()] = meter("lfo.cross");
    cv[CvOutput::normal(0, 0).index()] = meter("eq.output_db");
    w.frames(2);
    assert_eq!(dots(&w), [1, 0, 1, 0]);
}

/// A copy taken out and put in again (the same number) is new: default settings, no CV
/// cables, default trims; the first one is left as it was.
#[test]
fn a_copy_put_in_again_is_new() {
    for kind in ModuleKind::MOVABLE {
        let mut rack = MasterRack::default();
        // the Splitter and the Mixer have no first copy in the default rack
        while rack.settings.patch.count(kind) < 2 {
            assert!(rack.insert_module(kind, 0));
        }
        let m = ModuleRef::new(kind, 1);
        let fresh = rack.settings.banks[1];
        assert_eq!(fresh, MasterRackSettings::default(), "{kind:?}");
        let bank = &mut rack.settings.banks[1];
        let inputs: Vec<ParamRef> = kind
            .unit()
            .map(|u| params::refs_of(u, 1).collect())
            .unwrap_or_default();
        for r in &inputs {
            let p = r.param();
            // the end of its range its default is not at
            let before = *bank;
            p.set(bank, p.from_norm(1.0));
            if *bank == before {
                p.set(bank, p.from_norm(0.0));
            }
        }
        if let Some(&to) = inputs.first() {
            assert_ne!(rack.settings.banks[1], fresh, "{kind:?}");
            rack.cv.set_trim(&mut rack.settings.cv, to, 0.9);
            assert_eq!(plugged_trim(&mut rack, to), 0.9);
        }
        let first = rack.settings.banks[0];
        assert!(rack.remove_module(m));
        assert!(rack.settings.cv.is_empty(), "{kind:?}");
        assert!(rack.insert_module(kind, 0));
        assert!(rack.settings.patch.contains(m), "{kind:?}: the same number");
        assert_eq!(rack.settings.banks[1], fresh, "{kind:?}");
        assert_eq!(rack.settings.banks[0], first, "{kind:?}");
        assert!(rack.settings.cv.is_empty(), "{kind:?}");
        assert_eq!(*rack.rack_trims(), RackTrims::default(), "{kind:?}");
    }
}

/// Review 1: the pictures are kept and painted again as they were drawn (the same shapes, in a
/// scrolled column too), and drawn anew when the skin or the density changes, or in time. At
/// every SKIN of the rack, and at zoom 0.75, 1 and 1.5 (task-221).
#[test]
fn the_pictures_are_kept_between_frames() {
    // the shapes on the screen depend on the look, which other tests change
    let _look = art::LookGuard::take();
    for texture in [RackTexture::Off, RackTexture::Grain, RackTexture::Desk] {
        for zoom in [0.75, 1.0, 1.5] {
            pictures_are_kept(texture, zoom);
        }
    }
    // in time, well before their textures are dropped: it does not depend on skin or zoom
    let mut w = Win::new(1.0, RackTexture::Grain);
    w.toggle();
    w.frames(5);
    let first = drawn_until(&w);
    w.frames(PICTURE_FRAMES as usize + 14);
    assert!(drawn_until(&w).iter().zip(first).all(|(a, b)| *a > b));
}

/// The pass each kind's picture is drawn anew in.
fn drawn_until(w: &Win) -> [u64; ModuleKind::MOVABLE.len()] {
    ModuleKind::MOVABLE.map(|k| w.rack.column.drawn[&k].until)
}

fn pictures_are_kept(texture: RackTexture, zoom: f32) {
    let at = format!("{texture:?} {zoom}");
    let mut w = Win::new(zoom, texture);
    w.toggle();
    w.frames(5);
    let before = drawn_until(&w);
    let kept = w.shapes.clone();
    w.frames(3);
    assert_eq!(drawn_until(&w), before, "{at}: no front is drawn");
    // painted from what was kept, and drawn anew: the same
    assert_eq!(w.shapes.len(), kept.len(), "{at}");
    w.rack.column.drawn.clear();
    w.frame(vec![]);
    assert!(
        drawn_until(&w).iter().zip(before).all(|(a, b)| *a > b),
        "{at}"
    );
    assert!(w.shapes == kept, "{at}: the same picture");
    // the skin
    let before = drawn_until(&w);
    w.rack.texture = texture.next();
    w.frame(vec![]);
    assert!(
        drawn_until(&w).iter().zip(before).all(|(a, b)| *a > b),
        "{at}"
    );
    // an emptied glyph atlas
    let mut full = w.rack.column.look.unwrap();
    let now = full;
    full.atlas += 0.1;
    assert!(now.atlas_reset_since(Some(&full)) && !full.atlas_reset_since(Some(&now)));
}

/// What the column costs (review 1): a frame of the window with the column hidden and shown,
/// the drawing and the tessellation. Run in release:
/// `cargo test --release -p orb-ui --lib -- --ignored --nocapture column_cost`.
#[test]
#[ignore = "a measurement, not a check"]
fn column_cost() {
    use std::time::{Duration, Instant};
    const N: u32 = 300;
    for (zoom, height) in [(1.0, 1000.0), (1.25, 1000.0), (1.0, SCREEN.y - 20.0)] {
        let mut w = Win::new(zoom, RackTexture::Grain);
        let r = w.rect();
        let edge = pos2(r.center().x, r.bottom());
        w.drag(edge, pos2(edge.x, r.top() + height));
        for what in ["hidden", "shown", "shown, nothing kept"] {
            if what == "shown" {
                // the measured frames' shapes went to the tessellator
                w.frames(1);
                w.toggle();
            }
            w.frames(20);
            let (mut draw, mut tessellate) = (Duration::ZERO, Duration::ZERO);
            for _ in 0..N {
                if what == "shown, nothing kept" {
                    w.rack.column.drawn.clear();
                }
                let t = Instant::now();
                w.frame(vec![]);
                draw += t.elapsed();
                let shapes = std::mem::take(&mut w.shapes);
                let t = Instant::now();
                std::hint::black_box(w.ctx.tessellate(shapes, 1.0));
                tessellate += t.elapsed();
            }
            let ms = |d: Duration| d.as_secs_f64() * 1e3 / f64::from(N);
            eprintln!(
                "zoom {zoom}, {:.0} points high, column {what}: {:.3} ms to draw, {:.3} ms to \
                 tessellate",
                w.rect().height(),
                ms(draw),
                ms(tessellate)
            );
        }
    }
}

// ---- the arrows on the back (task-258) ------------------------------------------------------

/// The window turned to its back.
fn back(zoom: f32, texture: RackTexture) -> Win {
    let mut w = Win::new(zoom, texture);
    w.rack.flip();
    w.frames(3);
    w
}

impl Win {
    /// The arrow of `m` on the screen, if it is drawn.
    fn arrow(&self, m: ModuleRef, up: bool) -> Option<Rect> {
        let r = self.ctx.read_response(arrow_id(m, up))?;
        let t = self.ctx.layer_transform_to_global(r.layer_id);
        Some(t.map_or(r.rect, |t| t * r.rect))
    }

    /// Where the arrow of `m` is.
    fn arrow_at(&self, m: ModuleRef, up: bool) -> Pos2 {
        self.arrow(m, up).expect("the arrow is drawn").center()
    }

    /// The number of shapes drawn in `r` in the color of a lit arrow.
    fn lit(&self, r: Rect) -> usize {
        self.shapes
            .iter()
            .filter(|c| {
                let amber = match &c.shape {
                    egui::Shape::Path(p) => p.fill == AMBER,
                    egui::Shape::Rect(s) => s.stroke.color == AMBER,
                    _ => false,
                };
                amber && r.expand(1.0).contains_rect(c.shape.visual_bounding_rect())
            })
            .count()
    }
}

/// Every circle and filled rectangle of `shapes` smaller than a plate, and every text: what the
/// arrows must not cover.
fn furniture(shapes: &[egui::epaint::ClippedShape]) -> Vec<Rect> {
    let mut v: Vec<Rect> = texts(shapes)
        .iter()
        .map(|t| t.galley.rect.translate(t.pos.to_vec2()))
        .collect();
    fn walk(s: &egui::Shape, v: &mut Vec<Rect>) {
        match s {
            egui::Shape::Vec(s) => s.iter().for_each(|s| walk(s, v)),
            egui::Shape::Circle(c) => v.push(s.visual_bounding_rect().shrink(c.stroke.width)),
            egui::Shape::Rect(r) if r.fill == back_sticker() => v.push(r.rect),
            _ => {}
        }
    }
    shapes.iter().for_each(|c| walk(&c.shape, &mut v));
    v
}

fn back_sticker() -> Color32 {
    Color32::from_rgb(0xd8, 0xd2, 0xc0)
}

/// A rack with every kind of module, and two ORB-EQ1.
fn every_kind_on_its_back(zoom: f32, texture: RackTexture) -> Win {
    let mut w = back(zoom, texture);
    for kind in [ModuleKind::Splitter, ModuleKind::Mixer, ModuleKind::Eq] {
        assert!(w.rack.insert_module(kind, 3));
    }
    w.frames(3);
    w
}

/// AC #1: every module's back has its two arrows, small and centered at the top edge, over no
/// text, jack, screw, sticker or trim, at every skin and zoom; the fixed plates have none.
#[test]
fn every_module_has_its_arrows_clear_of_the_rest() {
    let _look = art::LookGuard::take();
    for texture in [RackTexture::Off, RackTexture::Grain, RackTexture::Desk] {
        for zoom in [0.75, 1.0, 1.5] {
            let w = every_kind_on_its_back(zoom, texture);
            let furniture = furniture(&w.shapes);
            assert!(furniture.len() > 200, "the back is drawn");
            let mut kinds = vec![];
            let mut arrows = 0;
            for m in w.modules() {
                kinds.push(m.kind);
                let plate = w.plate(Plate::Module(m));
                let up = w.arrow(m, true).expect("up");
                let down = w.arrow(m, false).expect("down");
                let both = up.union(down);
                let run = format!("{texture:?} {zoom} {m:?} {both:?}");
                assert!((both.center().x - plate.center().x).abs() < 1.0, "{run}");
                assert!(up.right() < down.left(), "{run}");
                assert!(plate.contains_rect(both), "{run}");
                assert!(both.top() - plate.top() < 3.0 * zoom, "{run}");
                assert!(
                    both.height() < 12.0 * zoom && both.width() < 52.0 * zoom,
                    "{run}"
                );
                for f in &furniture {
                    // the arrows' own rectangles have another fill
                    assert!(!f.intersects(both), "{run} covers {f:?}");
                }
                for &(p, r) in &w.rack.plates {
                    // the CV strips, where the trims are
                    let strip = w.rack.column.to_window * patch::strip_rect(p, r);
                    assert!(!strip.intersects(both), "{run} {p:?}");
                    for id in patch::plate_inputs(p) {
                        let at = w.rack.cv.pos(patch::Jack::In(id)).expect("a jack");
                        let at = w.rack.column.to_window * at;
                        assert!(both.distance_to_pos(at) > 15.0 * zoom, "{run} {r:?}");
                    }
                }
                arrows += 2;
            }
            for kind in ModuleKind::MOVABLE {
                assert!(kinds.contains(&kind), "{kind:?}");
            }
            assert_eq!(arrows, 2 * w.rack.settings.patch.len());
            for fixed in [ModuleRef::MASTER_IN, ModuleRef::MASTER_OUT] {
                assert!(w.arrow(fixed, true).is_none() && w.arrow(fixed, false).is_none());
            }
        }
    }
}

/// The front has no arrows.
#[test]
fn the_front_has_no_arrows() {
    let w = Win::new(1.0, RackTexture::Off);
    for m in w.modules() {
        assert!(w.arrow(m, true).is_none() && w.arrow(m, false).is_none());
    }
}

/// AC #2: a click moves the module exactly one place and touches no cable, setting or trim;
/// the preset is Custom and the player gets it. The arrows are painted over the cables.
#[test]
fn an_arrow_moves_its_module_one_place() {
    for zoom in [0.75, 1.0, 1.5] {
        let mut w = back(zoom, RackTexture::Off);
        let m = eq(0);
        w.rack.settings.banks[0].eq.output_db = 3.0;
        let cable = RackCvCable {
            from: CvOutput::SUM.into(),
            to: param("eq.band3.freq").into(),
            trim: 0.9,
        };
        w.rack.settings.cv.plug(cable).unwrap();
        // a cable patched by hand, too
        let limiter = ModuleRef::new(ModuleKind::Limiter, 0);
        let patch = &mut w.rack.settings.patch;
        patch.disconnect(m.input(0)).unwrap();
        patch.disconnect_output(ModuleRef::MASTER_IN.output(MASTER_IN_MIX));
        patch.disconnect(limiter.input(0)).unwrap();
        let mix = ModuleRef::MASTER_IN.output(MASTER_IN_MIX);
        patch.connect(mix, limiter.input(0)).unwrap();
        let cables: Vec<_> = patch.cables().collect();
        w.rack.selected_preset = 0;
        w.frames(2);
        let last_cable = w
            .shapes
            .iter()
            .rposition(|c| matches!(c.shape, egui::Shape::CubicBezier(_)))
            .expect("cables");
        let arrow = w.arrow(m, false).unwrap();
        let first_arrow = w
            .shapes
            .iter()
            .position(|c| {
                matches!(c.shape, egui::Shape::Path(_))
                    && arrow.contains_rect(c.shape.visual_bounding_rect())
            })
            .expect("the arrow's triangle");
        assert!(first_arrow > last_cable, "over the cables");

        let at = w.modules().iter().position(|&x| x == m).unwrap();
        for (up, to) in [(false, at + 1), (true, at)] {
            let mut modules = w.modules();
            modules.retain(|&x| x != m);
            modules.insert(to, m);
            let before = w.rack.settings;
            let point = w.arrow_at(m, up);
            assert!(w.click(point, PointerButton::Primary), "zoom {zoom}");
            assert_eq!(w.modules(), modules, "zoom {zoom} up {up}");
            assert_eq!(w.rack.settings.patch.cables().collect::<Vec<_>>(), cables);
            assert_eq!(w.rack.settings.cv, before.cv);
            assert_eq!(w.rack.settings.banks, before.banks);
            assert!(w.rack.notice.is_none());
            // saved and loaded: the cables are written, not taken from the new order
            let text = rack_file::to_text_rack(&w.rack.settings, w.rack.rack_trims());
            let (read, _, report) = rack_file::from_text_rack(&text).unwrap();
            assert_eq!(report, rack_file::CableReport::default());
            assert_eq!(read.patch, w.rack.settings.patch, "zoom {zoom} up {up}");
            assert_eq!(read.cv, w.rack.settings.cv);
            assert_eq!(w.rack.settings.banks[0].eq.output_db, 3.0);
            assert_eq!(w.rack.settings.cv.cables().count(), 1);
            assert_eq!(w.rack.selected_preset, CUSTOM);
            w.frames(2);
        }
    }
}

/// AC #3: the first up arrow and the last down arrow do nothing.
#[test]
fn the_end_arrows_do_nothing() {
    let mut w = back(1.0, RackTexture::Off);
    let m = w.modules();
    let before = w.rack.settings;
    for (m, up) in [(m[0], true), (m[m.len() - 1], false)] {
        let at = w.arrow_at(m, up);
        assert!(!w.click(at, PointerButton::Primary), "{m:?}");
        assert_eq!(w.rack.settings, before);
        assert_eq!(w.lit(w.arrow(m, up).unwrap()), 0, "it does not light");
    }
}

/// AC #3: with a cable or a module in the hand the arrows neither light nor move anything.
#[test]
fn the_arrows_are_off_while_something_is_held() {
    let mut w = back(1.0, RackTexture::Off);
    let m = eq(0);
    let arrow = w.arrow(m, false).unwrap();
    let at = arrow.center();
    w.frame(vec![egui::Event::PointerMoved(at)]);
    w.frame(vec![]);
    assert_eq!(
        w.lit(arrow),
        2,
        "lit under the pointer: its edge and its triangle"
    );

    // a cable end dragged over the arrow and let go there
    let jack = patch::Jack::Out(CvSource::from_index(0).unwrap());
    let from = w.rack.column.to_window * w.rack.cv.pos(jack).unwrap();
    let before = w.rack.settings;
    assert!(!w.pick(from, at));
    assert!(w.rack.cv.grab.is_some(), "in the hand");
    assert_eq!(w.lit(arrow), 0);
    assert!(!w.frame(vec![Win::button(at, PointerButton::Primary, false)]));
    w.frames(2);
    assert_eq!(w.rack.settings, before);

    // a module in the hand
    w.frame(vec![Win::button(at, PointerButton::Primary, true)]);
    w.rack.take_in_hand(m);
    w.rack.cv.grab = None;
    w.frame(vec![]);
    w.frame(vec![]);
    assert!(w.rack.column.holds());
    assert_eq!(w.lit(arrow), 0);
}

/// AC #4: clicks without moving the pointer keep moving the same module, the view following it.
#[test]
fn repeated_clicks_keep_moving_the_same_module() {
    for zoom in [1.0, 1.5] {
        let mut w = back(zoom, RackTexture::Off);
        // the window 1400 points high: the first module's arrows show under the machines, and
        // the rack is still longer than the view, so it scrolls
        let r = w.rect();
        let edge = pos2(r.center().x, r.bottom());
        w.drag(edge, pos2(edge.x, r.top() + 1400.0));
        w.frames(3);
        let end = w.plate(Plate::MasterOut).bottom();
        assert!(end > w.rack.column.view.bottom() + 100.0, "zoom {zoom}");
        let m = w.modules()[0];
        let top = w.plate(Plate::Header).top();
        for (up, places) in [(false, [1, 2, 3]), (true, [2, 1, 0])] {
            let at = w.arrow_at(m, up);
            assert!(w.rack.column.view.contains(at), "zoom {zoom}: {at:?}");
            for to in places {
                assert!(w.click(at, PointerButton::Primary), "zoom {zoom} {to}");
                assert_eq!(w.modules()[to], m, "zoom {zoom}");
                w.frames(2);
                let now = w.arrow_at(m, up);
                assert!((now - at).length() < 2.0, "zoom {zoom}: {now:?} was {at:?}");
            }
        }
        assert!(
            (w.plate(Plate::Header).top() - top).abs() < 3.0,
            "back again"
        );
    }
}

/// Where the rack cannot scroll, another module's arrow ends up under the pointer: it does
/// nothing until the pointer moves.
#[test]
fn a_click_at_the_same_spot_never_moves_another_module() {
    let mut w = back(1.0, RackTexture::Off);
    let (first, second) = (w.modules()[0], w.modules()[1]);
    let at = w.arrow_at(first, false);
    assert!(w.click(at, PointerButton::Primary));
    w.frames(2);
    assert_eq!(w.modules()[..2], [second, first]);
    assert!(
        w.arrow(second, false).unwrap().contains(at),
        "the other's arrow is there"
    );
    let before = w.rack.settings;
    assert!(!w.click(at, PointerButton::Primary));
    assert_eq!(w.rack.settings, before);
    // moved away and back
    w.frame(vec![egui::Event::PointerMoved(at + vec2(40.0, 40.0))]);
    assert!(w.click(at, PointerButton::Primary));
    assert_eq!(w.modules()[..2], [first, second]);
}

// ---- the fans on the back (task-262) --------------------------------------------------------

/// The fill of a fan's housing and of its blades.
const FAN_HOUSING: Color32 = Color32::from_rgb(0x15, 0x16, 0x18);
const FAN_BLADE: Color32 = Color32::from_rgb(0x24, 0x25, 0x28);

impl Win {
    /// The fans' housings drawn on the plate of `m` (screen).
    fn fans(&self, m: ModuleRef) -> Vec<Rect> {
        let plate = self.plate(Plate::Module(m));
        self.shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Rect(r) if r.fill == FAN_HOUSING => Some(r.rect),
                _ => None,
            })
            .filter(|r| plate.contains(r.center()))
            .collect()
    }

    /// The corners of the blades of the fan in `r`, from its middle.
    fn blades(&self, r: Rect) -> Vec<egui::Vec2> {
        self.shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Path(p) if p.fill == FAN_BLADE => Some(&p.points),
                _ => None,
            })
            .flatten()
            .filter(|p| r.contains(**p))
            .map(|p| *p - r.center())
            .collect()
    }
}

/// A rack on its back with every kind of module, two ORB-EQ1 and two ORB-Vinyl, all on.
fn with_fans(zoom: f32, texture: RackTexture) -> Win {
    let mut w = every_kind_on_its_back(zoom, texture);
    assert!(w.rack.insert_module(ModuleKind::Vinyl, 5));
    for bank in &mut w.rack.settings.banks {
        bank.eq.enabled = true;
        bank.vinyl.enabled = true;
    }
    w.frames(3);
    w
}

/// AC #1 of task-262: ORB-EQ1 and ORB-Vinyl have one fan each, on every copy, skin and zoom,
/// at the left and sized by the plate's height, clear of the texts, jacks, serial plates,
/// arrows and CV strips; no other back has one.
#[test]
fn the_fans_are_clear_of_the_rest() {
    let _look = art::LookGuard::take();
    for texture in [RackTexture::Off, RackTexture::Grain, RackTexture::Desk] {
        for zoom in [0.75, 1.0, 1.5] {
            let w = with_fans(zoom, texture);
            let mut taken: Vec<Rect> = texts(&w.shapes)
                .iter()
                .map(|t| t.galley.rect.translate(t.pos.to_vec2()))
                .collect();
            let (mut wells, mut serials) = (0, 0);
            for c in &w.shapes {
                if let egui::Shape::Rect(r) = &c.shape {
                    let size = r.rect.size() / zoom;
                    if (size - vec2(64.0, 40.0)).length() < 0.5 {
                        wells += 1;
                        taken.push(r.rect);
                    } else if r.fill == back_sticker() || (size - vec2(360.0, 66.0)).length() < 0.5
                    {
                        serials += 1;
                        taken.push(r.rect);
                    }
                }
            }
            assert!(wells > 20 && serials > 10, "{wells} {serials}");
            let (mut eqs, mut vinyls) = (0, 0);
            for m in w.modules() {
                let fans = w.fans(m);
                let run = format!("{texture:?} {zoom} {m:?} {fans:?}");
                let want = usize::from(matches!(m.kind, ModuleKind::Eq | ModuleKind::Vinyl));
                assert_eq!(fans.len(), want, "{run}");
                match m.kind {
                    ModuleKind::Eq => eqs += 1,
                    ModuleKind::Vinyl => vinyls += 1,
                    _ => continue,
                }
                let plate = w.plate(Plate::Module(m));
                // the plate's part above its CV strip, in the rack's coordinates
                let &(p, r) = w
                    .rack
                    .plates
                    .iter()
                    .find(|(p, _)| *p == Plate::Module(m))
                    .unwrap();
                let size = (patch::upper_rect(p, r).height() - 36.0).clamp(80.0, 170.0) * zoom;
                for f in &fans {
                    assert!((f.width() - size).abs() < 0.5, "{run} {size}");
                    assert!((f.height() - size).abs() < 0.5, "{run} {size}");
                    assert!((f.left() - plate.left() - 30.0 * zoom).abs() < 0.5, "{run}");
                    assert!(plate.contains_rect(*f), "{run}");
                    for t in &taken {
                        assert!(!f.intersects(*t), "{run} covers {t:?}");
                    }
                    for up in [true, false] {
                        assert!(!f.intersects(w.arrow(m, up).unwrap()), "{run}");
                    }
                    for &(p, r) in &w.rack.plates {
                        let strip = w.rack.column.to_window * patch::strip_rect(p, r);
                        assert!(!strip.intersects(*f), "{run} {p:?}");
                    }
                }
            }
            assert_eq!((eqs, vinyls), (2, 2));
        }
    }
}

/// AC #2 of task-262: every fan turns while its unit runs and rests when it is bypassed.
#[test]
fn the_fans_turn_until_bypassed() {
    let mut w = with_fans(1.0, RackTexture::Off);
    let fans: Vec<(ModuleRef, Rect)> = w
        .modules()
        .into_iter()
        .flat_map(|m| w.fans(m).into_iter().map(move |f| (m, f)))
        .collect();
    assert_eq!(fans.len(), 4);
    let looks = |w: &Win| fans.iter().map(|&(_, f)| w.blades(f)).collect::<Vec<_>>();
    let before = looks(&w);
    w.frames(5);
    for (a, b) in before.iter().zip(looks(&w)) {
        assert!(a.len() == 28 && *a != b, "turning");
    }
    for bank in &mut w.rack.settings.banks {
        bank.eq.enabled = false;
        bank.sub_clean.enabled = false;
        bank.vinyl.enabled = false;
    }
    w.frames(2);
    let resting = looks(&w);
    w.frames(5);
    assert_eq!(resting, looks(&w));
}

/// AC #2 of task-262: each fan's four screws have ids of their own, also between copies, and
/// one turns without the others.
#[test]
fn each_fan_screw_turns_by_itself() {
    let mut w = with_fans(1.0, RackTexture::Off);
    let mut screws = vec![];
    for m in w.modules() {
        let number = Plate::Module(m).number();
        for f in w.fans(m) {
            for k in 0..4 {
                let id = Id::unique(("master_rack_fan_screw", number, k));
                let at = w.ctx.read_response(id).expect("the screw").rect.center();
                let at = w.rack.column.to_window * at;
                assert!(f.contains(at), "{m:?} {k}");
                screws.push((id, at));
            }
        }
    }
    assert_eq!(screws.len(), 16);
    for (i, a) in screws.iter().enumerate() {
        assert!(screws[i + 1..].iter().all(|b| a.0 != b.0 && a.1 != b.1));
    }
    let angles = |w: &Win| {
        let angle = |id| w.ctx.data(|d| d.get_temp::<ScrewTurn>(id)).unwrap().angle();
        screws.iter().map(|&(id, _)| angle(id)).collect::<Vec<_>>()
    };
    // one screw of each of two fans; a screw let go still spins, so it is not
    // compared afterwards
    for k in [1, 5] {
        let before = angles(&w);
        w.drag(screws[k].1, screws[k].1 + vec2(0.0, 40.0));
        let after = angles(&w);
        for (i, (a, b)) in before.iter().zip(&after).enumerate() {
            if k == 1 || i != 1 {
                assert_eq!(a != b, i == k, "screw {i} after dragging {k}");
            }
        }
    }
}

// ---- the sides of the back's jacks (task-267) -----------------------------------------------

/// The labels of the audio jacks, and of ORB-LFO2000's groups of outputs.
const JACK_LABELS: [&str; 19] = [
    "AUDIO IN",
    "KEY IN",
    "AUDIO OUT",
    "METER INPUT",
    "METER OUT",
    "MIX OUT",
    "808 KEY OUT",
    "909 KEY OUT",
    "OUT A",
    "OUT B",
    "IN 1",
    "IN 2",
    "IN 3",
    "IN 4",
    "LFO 1 OUT",
    "LFO 1 INV",
    "LFO 2 OUT",
    "LFO 2 INV",
    "SUM",
];

/// The pairs of jacks on the back of `plate`; ORB-LFO2000's groups of outputs.
fn jack_wells(plate: Plate) -> usize {
    match plate {
        Plate::Header => 0,
        Plate::Meters => 1,
        Plate::MasterIn => 4,
        Plate::Machine(_) => 1,
        Plate::MasterOut => 3,
        Plate::Module(m) => match m.kind {
            ModuleKind::Lfo => 5,
            ModuleKind::Splitter | ModuleKind::ClassComp => 3,
            ModuleKind::Mixer => 5,
            _ => 2,
        },
    }
}

/// AC #2 of task-267: every jack's well and label, on every kind and on the copies with the
/// longest names, at every skin and zoom, are in their plate and over no name, light, serial
/// plate, fan, window, vent, arrow, CV strip or other jack. The windows keep their size.
#[test]
fn every_jack_of_the_back_is_clear_of_the_rest() {
    let _look = art::LookGuard::take();
    let edge = Color32::from_rgb(0x4a, 0x4c, 0x50);
    for texture in [RackTexture::Off, RackTexture::Grain, RackTexture::Desk] {
        for zoom in [0.75, 1.0, 1.5] {
            let mut w = with_fans(zoom, texture);
            for kind in [
                ModuleKind::Saturation,
                ModuleKind::Compressor,
                ModuleKind::Rotary,
            ] {
                while w.rack.insert_module(kind, 4) {}
            }
            w.frames(3);
            let all = texts(&w.shapes);
            let ink = |t: &egui::epaint::TextShape| t.galley.mesh_bounds.translate(t.pos.to_vec2());
            let listed = plates(&w.rack.settings.patch);
            let mut windows = 0;
            for &p in &listed[1..] {
                let plate = w.plate(p);
                let run = format!("{texture:?} {zoom} {p:?}");
                let lfo = p.module().is_some_and(|m| m.kind == ModuleKind::Lfo);
                let mut jacks = vec![];
                let mut others = vec![];
                for t in &all {
                    let r = ink(t);
                    if !plate.contains(r.center()) {
                        continue;
                    }
                    match t.galley.text() {
                        // the L and R under a pair are inside its well, as ORB-LFO2000's
                        // numbers are inside its groups
                        "L" | "R" => {}
                        "1" | "2" | "3" | "4" | "1+2" if lfo => {}
                        s if JACK_LABELS.contains(&s) || s == "CV OUTPUT" => {}
                        _ => others.push(r),
                    }
                }
                let mut wells = vec![];
                let mut cv_wells = 0;
                for c in &w.shapes {
                    let r = match &c.shape {
                        egui::Shape::Rect(r) if plate.contains(r.rect.center()) => r,
                        egui::Shape::Circle(c) if plate.contains(c.center) => {
                            if c.fill == AMBER || c.fill == super::super::OFF_LED {
                                others.push(Rect::from_center_size(
                                    c.center,
                                    egui::Vec2::splat(2.0 * c.radius),
                                ));
                            }
                            continue;
                        }
                        _ => continue,
                    };
                    let size = r.rect.size() / zoom;
                    let is = |w: f32, h: f32| (size - vec2(w, h)).length() < 0.5;
                    let stroked = r.stroke.color == super::super::PLATE_EDGE;
                    // MASTER IN's CV inputs are no strip but a recess in the audio jacks' row
                    if p == Plate::MasterIn && stroked && is(96.0, 40.0) {
                        others.push(r.rect);
                        cv_wells += 1;
                        continue;
                    }
                    let pair = !lfo && stroked && is(64.0, 40.0);
                    let group = lfo && stroked && (is(102.0, 32.0) || is(24.0, 32.0));
                    if pair || group {
                        wells.push(r.rect);
                    } else if r.stroke.color == edge && r.stroke.width > 2.0 * zoom {
                        windows += 1;
                        let width = plate.width() / zoom;
                        let right = (width * 0.30 - 59.0).max(180.0);
                        let got = (r.rect.right() - plate.left()) / zoom;
                        assert!((got - right).abs() < 0.5, "{run} {got} {right}");
                        others.push(r.rect);
                    } else if r.fill == back_sticker()
                        || r.fill == FAN_HOUSING
                        || r.fill == super::super::WELL && is(70.0, 4.0)
                        || is(360.0, 66.0)
                    {
                        others.push(r.rect);
                    }
                }
                assert_eq!(wells.len(), jack_wells(p), "{run}");
                jacks.extend(wells.iter().copied());
                for t in &all {
                    let r = ink(t);
                    let s = t.galley.text();
                    if plate.contains(r.center()) && (JACK_LABELS.contains(&s) || s == "CV OUTPUT")
                    {
                        jacks.push(r);
                    }
                }
                if let Some(m) = p.module() {
                    others.extend([true, false].map(|up| w.arrow(m, up).expect("an arrow")));
                }
                let &(_, r) = w.rack.plates.iter().find(|(q, _)| *q == p).unwrap();
                let strip = w.rack.column.to_window * patch::strip_rect(p, r);
                assert_eq!(cv_wells, usize::from(p == Plate::MasterIn), "{run}");
                if !patch::plate_inputs(p).is_empty() && p != Plate::MasterIn {
                    others.push(strip);
                }
                // the name, and the serial sticker or plate, at least
                assert!(others.len() >= 3, "{run}: {others:?}");
                for j in &jacks {
                    assert!(plate.contains_rect(*j), "{run} {j:?}");
                    for o in &others {
                        assert!(!j.intersects(*o), "{run} {j:?} over {o:?}");
                    }
                }
                for (i, a) in wells.iter().enumerate() {
                    assert!(wells[i + 1..].iter().all(|b| !a.intersects(*b)), "{run}");
                }
            }
            assert!(windows >= 5, "{texture:?} {zoom}: {windows} windows");
        }
    }
}

/// task-266 #1: ORB-LFO2000 is on in the new rack, the factory presets and an added one, and
/// with no CV cable that changes nothing, bit for bit.
#[test]
fn the_lfos_are_on_from_the_start_and_change_nothing_without_a_cable() {
    use orb_engine::master_rack::process_interleaved_f32;
    let on = |b: &MasterRackSettings| b.lfo.lfo.iter().all(|l| l.on);
    let new = rack_file::default_rack();
    assert!(new.banks.iter().all(on) && new.cv.is_empty());
    let mut rack = MasterRack::default();
    assert!(rack.insert_module(ModuleKind::Lfo, 3));
    assert_eq!(rack.settings.patch.count(ModuleKind::Lfo), 2);
    assert!(rack.settings.banks[..2].iter().all(on));

    let mut x = 12_345u32;
    let signal: Vec<i16> = (0..2 * 44_100)
        .map(|i| {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = (x >> 17) as i16 as f64 / 32_768.0;
            ((0.5 * (i as f64 * 0.05).sin() + 0.3 * noise) * 24_000.0) as i16
        })
        .collect();
    let dry = process_interleaved_f32(&RackSettings::default(), &signal);
    for preset in crate::masterrack::factory_presets() {
        assert!(on(&preset.settings), "{}", preset.name);
        let mut with = RackSettings::from_panel(&preset.settings);
        assert!(with.cv.is_empty(), "{}", preset.name);
        with.active = true;
        let mut without = with;
        without.banks[0].lfo = rack_file::lfo_off();
        let a = process_interleaved_f32(&with, &signal);
        let b = process_interleaved_f32(&without, &signal);
        assert_eq!(a.len(), b.len());
        let same = a.iter().zip(&b).all(|(p, q)| p.to_bits() == q.to_bits());
        assert!(same, "{}", preset.name);
        // the rack is doing something
        assert!(a.iter().zip(&dry).any(|(p, q)| p.to_bits() != q.to_bits()));
    }

    // a file keeps what it says, and one without an `lfo` table loads with both off
    let text = rack_file::to_text_rack(&new, &Default::default());
    let (back, _, _) = rack_file::from_text_rack(&text).unwrap();
    assert!(on(&back.banks[0]));
    let mut off = new;
    off.banks[0].lfo = rack_file::lfo_off();
    let text = rack_file::to_text_rack(&off, &Default::default());
    let (back, _, _) = rack_file::from_text_rack(&text).unwrap();
    assert_eq!(back.banks[0].lfo, rack_file::lfo_off());
    let none = "format = \"openrb-f38-master-rack\"\nversion = 3\nrack = [\"lfo\"]\n";
    let none = match text.lines().find(|l| l.starts_with("format")) {
        Some(format) => none.replacen(none.lines().next().unwrap(), format, 1),
        None => none.to_string(),
    };
    let (back, _, _) = rack_file::from_text_rack(&none).unwrap();
    assert_eq!(back.banks[0].lfo, rack_file::lfo_off());
}

/// task-266 #2: a double click on a band's FREQ or Q knob sets that band's own default.
#[test]
fn a_double_click_sets_the_bands_own_frequency_and_q() {
    let default = MasterRackSettings::default().eq;
    let mut w = Win::new(1.0, RackTexture::Off);
    let plate = Plate::Module(eq(0));
    for (i, want) in default.bands.iter().enumerate() {
        w.rack.eq_band[0] = i;
        w.rack.settings.banks[0].eq.bands[i].freq = 1500.0;
        w.rack.settings.banks[0].eq.bands[i].q = 3.0;
        w.frames(2);
        // the knobs are 70 points apart, their names under them
        let gain = w.text_in(plate, "GAIN").expect("GAIN");
        for k in [1.0, 2.0] {
            assert!(w.double_click(gain + vec2(70.0 * k, -30.0)), "band {i}");
        }
        let got = w.rack.settings.banks[0].eq.bands[i];
        assert_eq!((got.freq, got.q), (want.freq, want.q), "band {i}");
    }
}

/// task-266 #4: the WORKS ON row clears the values of the knobs above it.
#[test]
fn the_works_on_row_is_clear_of_the_values_above_it() {
    for zoom in [0.75, 1.0, 1.5] {
        let mut w = Win::new(zoom, RackTexture::Off);
        // band 1, a shelf: its values are the ones looked for
        w.rack.eq_band[0] = 0;
        w.frames(2);
        let plate = w.plate(Plate::Module(eq(0)));
        let all: Vec<(String, Rect)> = texts(&w.shapes)
            .iter()
            .map(|t| {
                let r = t.galley.rect.translate(t.pos.to_vec2());
                (t.galley.text().to_string(), r)
            })
            .filter(|(_, r)| plate.contains(r.center()))
            .collect();
        let find = |s: &str| all.iter().find(|(t, _)| t == s).expect("the text").1;
        // the lowest of the values under GAIN, FREQ and Q
        let value_bottom = ["+0.0 dB", "80 Hz", "0.71"]
            .iter()
            .zip(0..)
            .map(|(value, k)| {
                let x = find("GAIN").center().x + 70.0 * zoom * k as f32;
                all.iter()
                    .filter(|(t, r)| t == value && (r.center().x - x).abs() < 2.0 * zoom)
                    .map(|(_, r)| r.bottom())
                    .min_by(f32::total_cmp)
                    .expect("the value")
            })
            .fold(0.0, f32::max);
        // the top of the choice buttons, whose frames hold their names
        let mid = find("MID").center();
        let button_top = w
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Rect(r) if r.rect.contains(mid) => Some(r.rect),
                _ => None,
            })
            .filter(|r| (r.height() - 20.0 * zoom).abs() < 1.0)
            .map(|r| r.top())
            .next()
            .expect("the MID button");
        let gap = (button_top - value_bottom) / zoom;
        eprintln!("zoom {zoom}: WORKS ON is {gap} points under the values");
        assert!(gap > 3.0, "zoom {zoom}: {gap}");
        assert!(find("WORKS ON").top() > value_bottom, "zoom {zoom}");
    }
}

/// task-266 #6: ORB-EQ1's fan and BYPASS light follow ACTIVE and the rack's POWER alone; SUB
/// CLEAN keeps its switch and still filters with ACTIVE off.
#[test]
fn the_eqs_fan_and_light_follow_active_and_power_alone() {
    use orb_engine::master_rack::process_interleaved_f32;
    let mut w = back(1.0, RackTexture::Off);
    let plate = Plate::Module(eq(0));
    for power in [true, false] {
        for active in [true, false] {
            for sub in [true, false] {
                w.rack.settings.active = power;
                w.rack.settings.banks[0].eq.enabled = active;
                w.rack.settings.banks[0].sub_clean.enabled = sub;
                let before = w.rack.settings;
                w.frames(2);
                let fan = w.fans(eq(0))[0];
                let blades = w.blades(fan);
                w.frames(5);
                let run = format!("power {power}, active {active}, sub {sub}");
                let still = blades == w.blades(fan);
                assert_eq!(still, !(power && active), "fan: {run}");
                let r = w.plate(plate);
                let lit = w.shapes.iter().any(|c| match &c.shape {
                    egui::Shape::Circle(c) => {
                        c.radius == 4.0 && c.fill == super::super::AMBER && r.contains(c.center)
                    }
                    _ => false,
                });
                assert_eq!(lit, !(power && active), "BYPASS: {run}");
                assert_eq!(w.rack.settings, before, "only the drawing: {run}");
            }
        }
    }
    let signal: Vec<i16> = (0..2 * 4_410)
        .map(|i| ((i as f64 * 0.001).sin() * 20_000.0) as i16)
        .collect();
    let mut with = w.rack.settings;
    with.active = true;
    with.banks[0].eq.enabled = false;
    with.banks[0].sub_clean.enabled = true;
    let mut without = with;
    without.banks[0].sub_clean.enabled = false;
    assert!(
        process_interleaved_f32(&with, &signal) != process_interleaved_f32(&without, &signal),
        "SUB CLEAN filters with ACTIVE off"
    );
}

/// task-266 #7: each plate's height before its front is drawn is the drawn front's.
#[test]
fn every_default_height_is_the_drawn_fronts() {
    for zoom in [0.75, 1.0, 1.5] {
        let mut w = Win::new(zoom, RackTexture::Off);
        for kind in [ModuleKind::Splitter, ModuleKind::Mixer] {
            assert!(w.rack.insert_module(kind, 3));
        }
        w.frames(3);
        let drawn = &w.rack.unit_heights;
        let kinds = plates(&w.rack.settings.patch);
        assert_eq!(kinds.len(), 20);
        let wrong: Vec<String> = kinds
            .iter()
            .filter(|p| drawn[p] != p.default_height())
            .map(|p| format!("{p:?}: drawn {}, default {}", drawn[p], p.default_height()))
            .collect();
        assert!(wrong.is_empty(), "zoom {zoom}:\n{}", wrong.join("\n"));
    }
}

/// task-266: a row of switches under knobs clears their values as the EQ's WORKS ON does, on
/// the compressor and ORB-ClassComp.
#[test]
fn the_switches_under_knobs_are_clear_of_their_values() {
    let under: [(ModuleKind, &[(&str, &str)]); 2] = [
        (
            ModuleKind::Compressor,
            &[
                ("-12.0 dB", "AUTO RELEASE"),
                ("2.0:1", "AUTO RELEASE"),
                ("2.0:1", "SIDECHAIN HPF"),
                ("10.0 ms", "SIDECHAIN HPF"),
            ],
        ),
        (
            ModuleKind::ClassComp,
            &[("-12.0 dB", "SOFT KNEE"), ("200 ms", "ADAPT")],
        ),
    ];
    for zoom in [0.75, 1.0, 1.5] {
        let w = Win::new(zoom, RackTexture::Off);
        for (kind, pairs) in under {
            let plate = w.plate(Plate::Module(ModuleRef::new(kind, 0)));
            let find = |s: &str| {
                texts(&w.shapes)
                    .iter()
                    .filter(|t| t.galley.text() == s)
                    .map(|t| t.galley.rect.translate(t.pos.to_vec2()))
                    .find(|r| plate.contains(r.center()))
                    .expect("the text")
            };
            for &(value, switch) in pairs {
                // the switch's frame, which holds its name
                let name = find(switch).center();
                let top = w
                    .shapes
                    .iter()
                    .filter_map(|c| match &c.shape {
                        egui::Shape::Rect(r) if r.rect.contains(name) => Some(r.rect),
                        _ => None,
                    })
                    .find(|r| (r.height() - 20.0 * zoom).abs() < 1.0)
                    .expect("the switch")
                    .top();
                let gap = (top - find(value).bottom()) / zoom;
                assert!(gap > 5.5, "zoom {zoom}: {switch} {gap} under {value}");
            }
        }
    }
}

/// A rack cabled by hand: ORB-LIMAX moved up with the arrows, and a splitter and a mixer at
/// the bottom, the splitter's `out_b` into the mixer's `in3`.
fn hand_cabled_rack() -> RackPatch {
    let mut p = RackPatch::default();
    let limiter = ModuleRef::new(ModuleKind::Limiter, 0);
    p.reorder(limiter, 2).unwrap();
    let sp = p.insert(ModuleKind::Splitter, p.len()).unwrap().module;
    let mx = p.insert(ModuleKind::Mixer, p.len()).unwrap().module;
    p.connect(sp.output(1), mx.input(2)).unwrap();
    p
}

/// The chain line a drag card shows, worked out from the cables of the patch after a drop.
fn chain_of(patch: &RackPatch, m: ModuleRef, word: &str) -> String {
    let end = |p: Option<PortRef>, output| match p {
        None => "(no cable)".to_string(),
        Some(p) if p.port == 0 => module_name(p.module),
        Some(p) => format!("{} {}", module_name(p.module), port_label(p, output)),
    };
    let from = end(patch.source(m.input(0)), true);
    let to = end(patch.target(m.output(0)), false);
    format!("{from} > {word} > {to}")
}

impl Win {
    /// A window with the column shown and `patch` in the rack, on its front or its back.
    fn with_rack(patch: RackPatch, flipped: bool) -> Self {
        let mut w = Win::new(0.75, RackTexture::Off);
        w.toggle();
        w.rack.settings.patch = patch;
        w.rack.flipped = flipped;
        w.frames(3);
        w
    }

    /// The chain line of the card in the hand.
    fn chain(&self) -> Option<String> {
        texts(&self.shapes)
            .iter()
            .map(|t| t.galley.text().to_string())
            .find(|t| t.contains(" > ") || t == "no audio cable")
    }

    /// The height of the drop line on the screen.
    fn line(&self) -> Option<f32> {
        self.shapes.iter().find_map(|c| match &c.shape {
            egui::Shape::LineSegment { points, stroke }
                if stroke.width == 5.0 && stroke.color == AMBER =>
            {
                Some(points[0].y)
            }
            _ => None,
        })
    }

    /// The ends of the highlighted leads, on the screen.
    fn glows(&self) -> Vec<[Pos2; 2]> {
        use egui::epaint::ColorMode;
        self.shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::CubicBezier(b)
                    if matches!(b.stroke.color, ColorMode::Solid(s)
                        if s == super::super::back::GLOW) =>
                {
                    Some([b.points[0], b.points[3]])
                }
                _ => None,
            })
            .collect()
    }

    /// Picks up at `from` and holds over the top of `plate`; returns the chain line and the
    /// drop line's height.
    fn hold(&mut self, from: Pos2, plate: Plate) -> (Option<String>, Option<f32>) {
        let to = self.above(plate);
        self.pick(from, to);
        (self.chain(), self.line())
    }

    fn release(&mut self) {
        let at = self.ctx.input(|i| i.pointer.latest_pos()).unwrap();
        self.frame(vec![Self::button(at, PointerButton::Primary, false)]);
        self.frames(2);
    }
}

/// task-259: while a module is held, the card names the chain neighbors and the line the place
/// that the drop then makes, from the column onto the front and the back, on the default rack
/// and on a hand-cabled one; on the back the cable that is opened is highlighted, and nothing
/// of it stays after the drop.
#[test]
fn the_line_and_the_text_say_what_the_drop_does() {
    for (n, rack) in [RackPatch::default(), hand_cabled_rack()]
        .into_iter()
        .enumerate()
    {
        for flipped in [false, true] {
            let mut places: Vec<Plate> = rack.modules().iter().map(|&m| Plate::Module(m)).collect();
            places.push(Plate::MasterOut);
            // the top, between two, by the module moved with the arrows, the last two
            let end = places.len() - 1;
            for pos in [0, 2, 3, end - 1, end] {
                let plate = places[pos];
                let what = format!("rack {n}, back {flipped}, at {pos}");
                let mut w = Win::with_rack(rack, flipped);
                let from = w.widget(cell_id(ModuleKind::Eq));
                let (chain, line) = w.hold(from, plate);
                assert_eq!(w.rack.settings.patch, rack, "{what}: not yet");
                let top = w.plate(plate).top();
                let line = line.expect("the line");
                assert!((line - top).abs() < 10.0, "{what}: {line} {top}");
                // the jacks of the cables as they are now
                let jacks: Vec<(PortRef, Option<Pos2>)> = rack
                    .cables()
                    .map(|(f, _)| (f, w.rack.cv.pos(patch::Jack::AudioOut(f))))
                    .collect();
                let glows = w.glows();
                let to_window = w.rack.column.to_window;
                w.release();
                let after = w.rack.settings.patch;
                let new = after.modules()[pos];
                assert_eq!(new.kind, ModuleKind::Eq, "{what}");
                assert_eq!(chain, Some(chain_of(&after, new, "new")), "{what}");
                assert!(w.glows().is_empty() && w.chain().is_none(), "{what}");
                let opened: Vec<PortRef> = rack
                    .cables()
                    .filter(|&(f, t)| after.source(t) != Some(f))
                    .map(|(f, _)| f)
                    .collect();
                if !flipped || opened.is_empty() {
                    assert!(glows.is_empty(), "{what}");
                    continue;
                }
                // both leads of the one cable opened
                assert_eq!(glows.len(), 2, "{what}");
                let jack = jacks.iter().find(|j| j.0 == opened[0]).unwrap().1;
                let jack = to_window * jack.expect("the jack");
                assert!(glows.iter().any(|g| g[0].distance(jack) < 1.0), "{what}");
            }
        }
    }
}

/// task-259: a module dragged by its title in a hand-cabled rack: the card says the chain the
/// drop makes; over its own place there is no line; Escape leaves nothing.
#[test]
fn a_moved_module_says_where_it_goes_and_escape_leaves_nothing() {
    let rack = hand_cabled_rack();
    let stereo = ModuleRef::new(ModuleKind::Stereo, 0);
    let mut w = Win::with_rack(rack, false);
    let from = w.handle(stereo);
    let (chain, line) = w.hold(from, Plate::MasterOut);
    assert!(line.is_some());
    w.release();
    let after = w.rack.settings.patch;
    assert_eq!(after.modules().last(), Some(&stereo));
    assert_eq!(chain, Some(chain_of(&after, stereo, "here")));

    // over its own place: the card has the name only
    let from = w.handle(stereo);
    let (chain, line) = w.hold(from, Plate::MasterOut);
    assert_eq!((chain, line), (None, None));
    w.release();

    // Escape on the back, with a cable highlighted
    let mut w = Win::with_rack(rack, true);
    let from = w.widget(cell_id(ModuleKind::Eq));
    let (chain, _) = w.hold(from, Plate::MasterOut);
    assert!(chain.is_some() && !w.glows().is_empty());
    w.frame(vec![egui::Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);
    w.frames(2);
    assert!(w.glows().is_empty() && w.chain().is_none() && w.line().is_none());
    assert_eq!(w.rack.settings.patch, rack);

    // an LFO takes no audio cable
    let mut w = Win::with_rack(rack, true);
    let from = w.widget(cell_id(ModuleKind::Lfo));
    let (chain, _) = w.hold(from, Plate::MasterOut);
    assert_eq!(chain.as_deref(), Some("no audio cable"));
    assert!(w.glows().is_empty());
}

/// A preset with third-party modules (task-252): none is installed, so each has a plain plate,
/// front and back, with its name; one can be taken out and the others keep their tables.
#[test]
fn modules_that_are_not_installed_have_plain_plates() {
    let mut text = String::from("format = \"OpenRB-F38 Master Rack\"\nversion = 5\nrack = [");
    // five, so that the last one's slot is past the banks of the built-in modules
    let keys: Vec<String> = (0..5).map(|k| format!("acme.fx{k}")).collect();
    for key in &keys {
        text += &format!("\"{key}\", ");
    }
    text += "]\n";
    for (k, key) in keys.iter().enumerate() {
        text += &format!("[\"{key}\"]\nname = \"Effect {k}\"\nmodule_version = \"1.0.0\"\n");
    }
    text += "[[audio]]\nfrom = \"master_in.mix\"\nto = \"acme.fx4.in\"\n[[audio]]\n\
             from = \"acme.fx4.out\"\nto = \"master_out.in\"\n";
    let mut w = Win::new(1.0, RackTexture::Off);
    w.rack
        .apply_read(rack_file::from_text_colored(&text).unwrap());
    for flipped in [false, true] {
        w.rack.flipped = flipped;
        w.frames(3);
        let said: Vec<String> = texts(&w.shapes)
            .iter()
            .map(|t| t.galley.text().to_string())
            .collect();
        assert!(said.iter().any(|t| t == "Effect 4"), "{flipped}: {said:?}");
        if !flipped {
            assert!(said.iter().any(|t| t == "NOT INSTALLED  (version 1.0.0)"));
        }
    }
    let first = w.rack.settings.patch.modules()[0];
    assert!(w.rack.remove_module(first));
    let saved = rack_file::to_text_with(
        &w.rack.settings,
        w.rack.rack_trims(),
        w.rack.cable_colors(),
        w.rack.third_party(),
    );
    assert!(
        !saved.contains("acme.fx0") && saved.contains("version = 5"),
        "{saved}"
    );
    let read = rack_file::from_text_colored(&saved).unwrap();
    assert_eq!(read.settings.patch.len(), 4);
    assert_eq!(read.report.missing.len(), 4);
}
