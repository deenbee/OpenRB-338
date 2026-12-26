//! The cables' colors (task-260), with real pointer events on the rack as the window holds it.

use eframe::egui::epaint::ClippedShape;
use eframe::egui::{self, Event, Modifiers, PointerButton, Pos2, Rect, Shape, Ui, pos2, vec2};
use orb_engine::master_rack::params::ParamRef;
use orb_engine::master_rack::{CvOutput, CvSource, ModuleKind, ModuleRef, RackCvCable};

use super::back::{self, Lead};
use super::patch::Jack;
use super::{MasterRack, WINDOW_W, arrows, zoomed_rack_ui};
use crate::rack_file::{
    Cable, CableColor, CableColors, CableShade, FixedCable, from_text_colored, from_text_rack,
    to_text_colored, to_text_rack,
};

const SCREEN: egui::Vec2 = vec2(1600.0, 5200.0);
const ZOOMS: [f32; 3] = [0.75, 1.0, 1.5];
const CV_JACK: &str = "master_rack_cv_jack";

struct Window {
    ctx: egui::Context,
    rack: MasterRack,
}

impl Window {
    /// The back of the rack at `zoom`, the cables still, with `setup` done to it first.
    fn new(zoom: f32, setup: impl FnOnce(&mut MasterRack)) -> Window {
        let mut rack = MasterRack {
            zoom,
            cable_anim: false,
            ..Default::default()
        };
        rack.settings.active = true;
        setup(&mut rack);
        let ctx = egui::Context::default();
        let mut w = Window { ctx, rack };
        w.run(vec![]);
        w.rack.flip();
        w.run(vec![]);
        w
    }

    fn frame(&mut self, events: Vec<Event>) -> (bool, Vec<ClippedShape>) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)),
            max_texture_side: Some(1 << 14),
            events,
            ..Default::default()
        };
        let mut changed = false;
        let rack = &mut self.rack;
        let mut out = self.ctx.run_ui(input, |ui: &mut Ui| {
            let width = (WINDOW_W - 16.0) * rack.zoom;
            let r = Rect::from_min_size(ui.cursor().min, vec2(width, SCREEN.y));
            ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
                changed = zoomed_rack_ui(ui, rack);
            });
        });
        out.textures_delta.clear();
        (changed, out.shapes)
    }

    /// The frames of `events`, one each, and some more: whether any changed a setting (what
    /// goes to the player), and the last shapes.
    fn run(&mut self, events: Vec<Event>) -> (bool, Vec<ClippedShape>) {
        let mut changed = false;
        for e in events {
            changed |= self.frame(vec![e]).0;
        }
        for _ in 0..20 {
            changed |= self.frame(vec![]).0;
        }
        let (c, shapes) = self.frame(vec![]);
        (changed | c, shapes)
    }

    fn click(&mut self, at: Pos2, button: PointerButton) -> (bool, Vec<ClippedShape>) {
        let press = |pressed| Event::PointerButton {
            pos: at,
            button,
            pressed,
            modifiers: Modifiers::default(),
        };
        self.run(vec![Event::PointerMoved(at), press(true), press(false)])
    }

    fn right(&mut self, at: Pos2) -> Vec<ClippedShape> {
        let (changed, shapes) = self.click(at, PointerButton::Secondary);
        assert!(!changed, "a right click changes no setting");
        shapes
    }

    fn to_screen(&self) -> egui::emath::TSTransform {
        let layer = egui::Id::unique("master_rack_zoom");
        [egui::Order::Background, egui::Order::Middle]
            .into_iter()
            .find_map(|o| {
                self.ctx
                    .layer_transform_to_global(egui::LayerId::new(o, layer))
            })
            .unwrap_or_default()
    }

    fn widget(&self, id: egui::Id) -> Pos2 {
        let r = self.ctx.read_response(id).expect("the widget is drawn");
        let t = self.ctx.layer_transform_to_global(r.layer_id);
        t.map_or(r.rect, |t| t * r.rect).center()
    }

    /// A screen point of `cable` (its `side`-th lead) where a click takes it.
    fn point(&self, cable: Cable, side: usize) -> Pos2 {
        let leads = &self.rack.cv.leads;
        let lead = *leads
            .iter()
            .filter(|l| l.cable == cable)
            .nth(side)
            .expect("the cable is drawn");
        let p = (20..80)
            .map(|k| at(&lead, k as f32 / 100.0))
            .find(|&p| {
                // clear of every other lead and of the arrows
                !arrows::covers(&self.rack.plates, p)
                    && leads.iter().all(|l| {
                        (l.a == lead.a && l.b == lead.b) || back::lead_distance(l, p) > 8.0
                    })
            })
            .expect("a clear point on the cable");
        self.to_screen() * p
    }

    /// Where the menu's entry `name` is.
    fn entry(shapes: &[ClippedShape], name: &str) -> Option<Pos2> {
        let mut found = None;
        walk(shapes, &mut |s| {
            if let Shape::Text(t) = s
                && t.galley.text().trim() == name
            {
                found = Some(t.pos + t.galley.rect.center().to_vec2());
            }
        });
        found
    }

    /// Clicks the menu's entry (the popup is not zoomed with the rack).
    fn choose(&mut self, shapes: &[ClippedShape], name: &str) -> (bool, Vec<ClippedShape>) {
        let at = Self::entry(shapes, name).unwrap_or_else(|| panic!("no {name} in the menu"));
        self.click(at, PointerButton::Primary)
    }
}

/// The point of the lead's curve at `t`.
fn at(lead: &Lead, t: f32) -> Pos2 {
    let c = back::cable_path(lead.a, lead.b, lead.swing);
    let u = 1.0 - t;
    let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
    let mut p = vec2(0.0, 0.0);
    for (q, w) in c.iter().zip(w) {
        p += q.to_vec2() * w;
    }
    pos2(p.x, p.y)
}

fn walk(shapes: &[ClippedShape], f: &mut impl FnMut(&Shape)) {
    fn go(s: &Shape, f: &mut impl FnMut(&Shape)) {
        match s {
            Shape::Vec(v) => v.iter().for_each(|s| go(s, f)),
            s => f(s),
        }
    }
    shapes.iter().for_each(|c| go(&c.shape, f));
}

/// How many curves are drawn in exactly `color`.
fn curves(shapes: &[ClippedShape], color: egui::Color32) -> usize {
    let mut n = 0;
    walk(shapes, &mut |s| {
        if let Shape::CubicBezier(c) = s
            && c.stroke.color == egui::epaint::ColorMode::Solid(color)
        {
            n += 1;
        }
    });
    n
}

fn cv_cable() -> RackCvCable {
    RackCvCable {
        from: CvSource::first(CvOutput::SUM),
        to: ParamRef::from_key("eq.band3.freq").unwrap().into(),
        trim: 0.5,
    }
}

fn cv() -> Cable {
    let c = cv_cable();
    Cable::Cv(c.from, c.to.param().unwrap())
}

fn eq() -> ModuleRef {
    ModuleRef::new(ModuleKind::Eq, 0)
}

/// The default patch's cable into ORB-EQ1.
fn audio(rack: &MasterRack) -> Cable {
    let to = eq().input(0);
    Cable::Audio(rack.settings.patch.source(to).unwrap(), to)
}

fn plug_cv(rack: &mut MasterRack) {
    rack.settings.cv.plug(cv_cable()).unwrap();
}

/// Task-274: a color picked in the menu of the app's own rack window marks the song modified.
#[test]
fn a_color_picked_in_the_app_marks_the_song_modified() {
    let _look = crate::art::LookGuard::take();
    let settings = crate::settings::Settings::default();
    let mut app = crate::app::App::with_settings(crate::model::Panel::new(), None, settings);
    let ctx = egui::Context::default();
    egui_extras::install_image_loaders(&ctx);
    let frames = |app: &mut crate::app::App, events: Vec<Event>| {
        let mut shapes = vec![];
        for events in events
            .into_iter()
            .map(|e| vec![e])
            .chain((0..20).map(|_| vec![]))
        {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 1200.0))),
                max_texture_side: Some(1 << 14),
                events,
                ..Default::default()
            };
            crate::app::no_previews(&ctx);
            let mut out = ctx.run_ui(input, |ui| app.show(ui));
            out.textures_delta.clear();
            crate::app::flush_part_textures(&ctx);
            shapes = out.shapes;
        }
        shapes
    };
    app.master_rack.open = true;
    app.master_rack.cable_anim = false;
    frames(&mut app, vec![]);
    app.master_rack.flip();
    frames(&mut app, vec![]);
    assert!(!app.doc.modified);
    let click = |app: &mut crate::app::App, at: Pos2, button| {
        let press = |pressed| Event::PointerButton {
            pos: at,
            button,
            pressed,
            modifiers: Modifiers::default(),
        };
        frames(
            app,
            vec![Event::PointerMoved(at), press(true), press(false)],
        )
    };
    let drawn = Window {
        ctx: ctx.clone(),
        rack: app.master_rack.clone(),
    };
    let on_cable = drawn.point(Cable::Fixed(FixedCable::ReBirth), 0);
    let shapes = click(&mut app, on_cable, PointerButton::Secondary);
    assert!(!app.doc.modified, "the menu alone is no edit");
    let blue = Window::entry(&shapes, "Blue").expect("Blue in the menu");
    click(&mut app, blue, PointerButton::Primary);
    let rack = &app.master_rack;
    assert_eq!(
        rack.cv.chosen.get(Cable::Fixed(FixedCable::ReBirth)),
        Some(CableColor::Blue)
    );
    assert!(app.doc.modified);
}

/// AC #1: a right click on a CV cable, an audio one and a fixed one opens the menu, and the
/// color chosen is drawn at once, on both leads of audio; the player gets nothing. Automatic
/// brings back the color of before.
#[test]
fn a_right_click_on_a_cable_gives_it_a_color() {
    let _look = crate::art::LookGuard::take();
    let blue = CableColor::Blue.color32();
    let dim = back::lead_shade(blue, 1);
    for zoom in ZOOMS {
        let mut w = Window::new(zoom, plug_cv);
        let cables = [cv(), audio(&w.rack), Cable::Fixed(FixedCable::ReBirth)];
        let settings = w.rack.settings;
        for (cable, leads) in cables.into_iter().zip([1, 2, 2]) {
            let run = format!("{zoom} {cable:?}");
            let before: Vec<_> = w.rack.cv.leads.iter().map(|l| l.color).collect();
            let p = w.point(cable, 0);
            let shapes = w.right(p);
            for name in CableColor::ALL.map(CableColor::label) {
                assert!(Window::entry(&shapes, name).is_some(), "{run} {name}");
            }
            assert!(Window::entry(&shapes, "Disconnect").is_some(), "{run}");
            let (changed, shapes) = w.choose(&shapes, "Blue");
            assert!(!changed, "{run}");
            assert_eq!(w.rack.settings, settings, "{run}");
            assert_eq!(w.rack.cv.chosen.get(cable), Some(CableColor::Blue), "{run}");
            assert!(Window::entry(&shapes, "Automatic").is_none(), "{run}: open");
            // the pointer is where the menu was: move it off the cables
            let (_, shapes) = w.run(vec![Event::PointerMoved(pos2(1.0, 1.0))]);
            assert_eq!(curves(&shapes, blue), 1, "{run}");
            assert_eq!(curves(&shapes, dim), leads - 1, "{run}");
            // the present one is marked, and Automatic goes back
            let shapes = w.right(w.point(cable, leads - 1));
            let (_, shapes) = w.choose(&shapes, "Automatic");
            assert_eq!(w.rack.cv.chosen.get(cable), None, "{run}");
            let _ = shapes;
            w.run(vec![Event::PointerMoved(pos2(1.0, 1.0))]);
            let after: Vec<_> = w.rack.cv.leads.iter().map(|l| l.color).collect();
            assert_eq!(after, before, "{run}");
        }
    }
}

/// The cable under the pointer is lit; a left click or drag on it does nothing.
#[test]
fn the_cable_under_the_pointer_is_lit_and_a_left_click_does_nothing() {
    let _look = crate::art::LookGuard::take();
    for zoom in ZOOMS {
        let mut w = Window::new(zoom, plug_cv);
        let color = w.rack.cv.color(cv_cable());
        let p = w.point(cv(), 0);
        let (_, shapes) = w.run(vec![Event::PointerMoved(p)]);
        assert_eq!(curves(&shapes, color), 0, "{zoom}: lit");
        let (_, shapes) = w.run(vec![Event::PointerMoved(pos2(1.0, 1.0))]);
        assert_eq!(curves(&shapes, color), 1, "{zoom}: not lit");
        let settings = w.rack.settings;
        let (changed, shapes) = w.click(p, PointerButton::Primary);
        assert!(!changed && Window::entry(&shapes, "Automatic").is_none());
        assert_eq!(w.rack.settings, settings);
    }
}

/// AC #2: where leads cross the one drawn on top wins; near a lead, within a few points, is
/// that lead; far from every one is none.
#[test]
fn the_cable_on_top_wins() {
    let lead = |cable, a: Pos2, b: Pos2| Lead {
        cable,
        a,
        b,
        color: egui::Color32::RED,
        swing: Default::default(),
        size: (1.0, 1.0),
    };
    let (one, two) = (
        Cable::Fixed(FixedCable::ReBirth),
        Cable::Fixed(FixedCable::Output),
    );
    let a = lead(one, pos2(0.0, 0.0), pos2(200.0, 100.0));
    let b = lead(two, pos2(200.0, 0.0), pos2(0.0, 100.0));
    let cross = (0..=1000)
        .map(|k| at(&a, k as f32 / 1000.0))
        .find(|&p| back::lead_distance(&b, p) < 0.5)
        .expect("they cross");
    assert_eq!(back::cable_under(&[a, b], cross, 4.0), Some(two));
    assert_eq!(back::cable_under(&[b, a], cross, 4.0), Some(one));
    // on the lower one's line, near the upper's: the lower one
    let low = at(&a, 0.02);
    assert_eq!(back::cable_under(&[a, b], low, 4.0), Some(one));
    let off = at(&a, 0.5) + vec2(0.0, 6.0);
    assert_eq!(back::cable_under(&[a], off, 4.0), Some(one));
    assert_eq!(back::cable_under(&[a], off + vec2(0.0, 6.0), 4.0), None);
    assert_eq!(back::cable_under(&[a, b], pos2(500.0, 500.0), 4.0), None);
}

/// AC #2: a right click away from every cable opens nothing; on a jack it is the jack's menu
/// (with the colors of its cable), on a trim or an arrow no cable's.
#[test]
fn jacks_trims_and_arrows_win_over_a_cable() {
    let _look = crate::art::LookGuard::take();
    for zoom in ZOOMS {
        let mut w = Window::new(zoom, plug_cv);
        let (_, r) = w.rack.plates[2];
        let away = w.to_screen() * (r.left_top() + vec2(40.0, 3.0));
        let shapes = w.right(away);
        assert!(Window::entry(&shapes, "Automatic").is_none(), "{zoom}");
        assert_eq!(w.rack.cv.menu, None);
        // the trim and the arrow, each with a cable passing right over it
        let trim = w.widget(egui::Id::unique(("master_rack_cv_trim", "eq.band3.freq")));
        let arrow = w.widget(arrows::arrow_id(eq(), false));
        for p in [trim, arrow] {
            let shapes = w.right(p);
            assert!(Window::entry(&shapes, "Automatic").is_none(), "{zoom}");
            assert_eq!(w.rack.cv.menu, None);
            w.click(away, PointerButton::Primary);
        }
        // the jack: its menu, and no cable's
        let jack = w.widget(egui::Id::unique((CV_JACK, "eq.band3.freq")));
        let shapes = w.right(jack);
        assert_eq!(w.rack.cv.menu, None, "{zoom}");
        w.choose(&shapes, "Pink");
        assert_eq!(w.rack.cv.chosen.get(cv()), Some(CableColor::Pink), "{zoom}");
    }
}

/// AC #3: an end moved by hand keeps the color (CV and audio), as does a module moved with the
/// arrows or elsewhere in the rack; a cable pulled out, or replaced by the auto-route, loses it.
#[test]
fn the_color_stays_with_its_cable() {
    let mut rack = MasterRack::default();
    plug_cv(&mut rack);
    let audio_in = audio(&rack);
    let Cable::Audio(from, to) = audio_in else {
        unreachable!()
    };
    let green = Some(CableColor::Green);
    rack.cv.chosen.set(cv(), green);
    rack.cv.chosen.set(audio_in, green);
    // a module dragged elsewhere in the rack, the arrows
    assert!(rack.reorder_module(ModuleRef::new(ModuleKind::Limiter, 0), 0));
    assert!(rack.move_module(ModuleRef::new(ModuleKind::Limiter, 0), 4));
    assert_eq!(rack.cv.chosen.get(cv()), green);
    assert_eq!(rack.cv.chosen.get(audio_in), green);
    // the CV cable's input end moved, then its output end
    let c = cv_cable();
    let b4 = ParamRef::from_key("eq.band4.gain_db").unwrap();
    let mut s = rack.settings;
    let g = super::patch::grab(&s, Jack::In(c.to.param().unwrap()));
    assert!(rack.cv.drop(&mut s, g, Some(Jack::In(b4))));
    assert_eq!(rack.cv.chosen.get(Cable::Cv(c.from, b4)), green);
    let other = CvSource::from_index(0).unwrap();
    let g = super::patch::grab(&s, Jack::Out(c.from));
    assert!(rack.cv.drop(&mut s, g, Some(Jack::Out(other))));
    assert_eq!(rack.cv.chosen.get(Cable::Cv(other, b4)), green);
    // pulled out: gone, also for a cable plugged there again
    let g = super::patch::grab(&s, Jack::In(b4));
    assert!(rack.cv.drop(&mut s, g, None));
    let g = super::patch::grab(&s, Jack::Out(other));
    assert!(rack.cv.drop(&mut s, g, Some(Jack::In(b4))));
    assert_eq!(rack.cv.chosen.get(Cable::Cv(other, b4)), None);
    // the audio end to another input, out and back
    assert!(rack.cv.disconnect(&mut s, Jack::AudioOut(eq().output(0))));
    let after = s.patch.target(eq().output(0));
    assert_eq!(after, None);
    let into = s.patch.cables().map(|(_, t)| t).find(|&t| t == to);
    assert_eq!(into, Some(to));
    let g = super::patch::grab(&s, Jack::AudioIn(to));
    assert!(
        rack.cv.drop(
            &mut s,
            g,
            Some(Jack::AudioIn(ModuleRef::MASTER_OUT.input(0)))
        ) || {
            rack.cv
                .disconnect(&mut s, Jack::AudioIn(ModuleRef::MASTER_OUT.input(0)));
            rack.cv.drop(
                &mut s,
                g,
                Some(Jack::AudioIn(ModuleRef::MASTER_OUT.input(0))),
            )
        }
    );
    let moved = Cable::Audio(from, ModuleRef::MASTER_OUT.input(0));
    assert_eq!(rack.cv.chosen.get(moved), green);
    assert!(rack.cv.disconnect(&mut s, Jack::AudioOut(from)));
    assert_eq!(rack.cv.chosen.get(moved), None);

    // the auto-route: the module's own cable is replaced, and the new one is automatic
    let mut rack = MasterRack::default();
    let into_eq = audio(&rack);
    rack.cv.chosen.set(into_eq, green);
    assert!(rack.remove_module(eq()));
    assert!(rack.cv.chosen.is_empty());
    assert!(rack.insert_module(ModuleKind::Eq, 0));
    assert_eq!(audio(&rack), into_eq, "the same ports again");
    assert_eq!(rack.cv.chosen.get(into_eq), None);
    rack.cv.chosen.set(into_eq, green);
    assert!(rack.move_module(eq(), 3));
    assert!(rack.cv.chosen.is_empty(), "moved: the auto-route's cables");
}

/// AC #4: the colors are written by name on their cables and read back, at version 4; older
/// readers and files without them are as before; an unknown name is automatic.
#[test]
fn the_colors_are_saved_in_the_rbr() {
    let mut rack = MasterRack::default();
    plug_cv(&mut rack);
    let mut colors = CableColors::default();
    colors.set(cv(), Some(CableColor::Cyan));
    colors.set(audio(&rack), Some(CableColor::White));
    colors.set(Cable::Fixed(FixedCable::Meters), Some(CableColor::Orange));
    let (s, trims) = (rack.settings, rack.rack_trims().clone());
    let text = to_text_colored(&s, &trims, &colors);
    assert!(text.contains("version = 4"), "{text}");
    for line in [
        "color = \"cyan\"",
        "color = \"white\"",
        "meter_out = \"orange\"",
    ] {
        assert!(text.contains(line), "{line}: {text}");
    }
    let read = from_text_colored(&text).unwrap();
    assert_eq!(read.colors, colors);
    assert_eq!(
        read.settings,
        from_text_rack(&to_text_rack(&s, &trims)).unwrap().0
    );
    assert_eq!(read.report, Default::default());
    // a file without the keys, and names this app does not know
    let plain = to_text_rack(&s, &trims);
    assert!(!plain.contains("color"), "{plain}");
    assert!(from_text_colored(&plain).unwrap().colors.is_empty());
    let odd = text
        .replace("\"cyan\"", "\"mauve\"")
        .replace("\"white\"", "7")
        .replace("\"orange\"", "\"\"");
    let read = from_text_colored(&odd).unwrap();
    assert!(read.colors.is_empty());
    assert_eq!(read.settings.cv, s.cv);
    // the three odd names are counted (task-221)
    assert_eq!(read.report.note(), "3 invalid values ignored");
}

/// AC #4: STORE keeps the colors, and a new rack or a factory preset has none.
#[test]
fn store_keeps_the_colors() {
    let mut rack = MasterRack::default();
    plug_cv(&mut rack);
    rack.cv.chosen.set(cv(), Some(CableColor::Purple));
    let want = rack.cv.chosen.clone();
    rack.store("mine".into());
    assert_eq!(rack.user_presets[0].colors, want);
    rack.apply(super::factory_presets()[1].settings);
    assert!(rack.cable_colors().is_empty());
    let stored = rack.user_presets[0].clone();
    rack.apply_rack(stored.settings);
    rack.set_cable_colors(stored.colors);
    assert_eq!(*rack.cable_colors(), want);
}

/// Disconnect in a cable's menu pulls it out, and the player hears of it.
#[test]
fn disconnect_in_the_cable_menu_pulls_it_out() {
    let _look = crate::art::LookGuard::take();
    for zoom in ZOOMS {
        let mut w = Window::new(zoom, plug_cv);
        for cable in [cv(), audio(&w.rack)] {
            let shapes = w.right(w.point(cable, 0));
            let (changed, _) = w.choose(&shapes, "Disconnect");
            assert!(
                changed && !cable.plugged(&w.rack.settings),
                "{zoom} {cable:?}"
            );
        }
    }
}
