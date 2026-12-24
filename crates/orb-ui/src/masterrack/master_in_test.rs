//! MASTER IN as a low plate (task-265): one row with a horizontal TRIM slider on the front, and
//! its CV inputs in the audio jacks' row on the back, and the PAD switch (task-268). Real
//! pointer events on the rack as the window holds it.

use eframe::egui::epaint::ClippedShape;
use eframe::egui::{self, Event, Modifiers, PointerButton, Pos2, Rect, Shape, Ui, pos2, vec2};
use orb_engine::master_rack::params::{ParamId, ParamRef};
use orb_engine::master_rack::{CvMeter, CvOutput, CvSource};

use super::patch::Jack;
use super::plate::Plate;
use super::{MasterRack, PLATE_GAP, WINDOW_W, live, trim_slider_id, zoomed_rack_ui};
use crate::settings::RackTexture;

const SCREEN: egui::Vec2 = vec2(1600.0, 5200.0);
const ZOOMS: [f32; 3] = [0.75, 1.0, 1.5];
const SKINS: [RackTexture; 3] = [RackTexture::Off, RackTexture::Grain, RackTexture::Desk];

fn frame(
    ctx: &egui::Context,
    rack: &mut MasterRack,
    events: Vec<Event>,
    modifiers: Modifiers,
) -> (bool, Vec<ClippedShape>) {
    let mut all = vec![Event::ModifiersChanged(modifiers)];
    all.extend(events);
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)),
        events: all,
        ..Default::default()
    };
    let mut changed = false;
    let mut out = ctx.run_ui(input, |ui: &mut Ui| {
        let width = (WINDOW_W - 16.0) * rack.zoom;
        let r = Rect::from_min_size(ui.cursor().min, vec2(width, SCREEN.y));
        ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
            changed = zoomed_rack_ui(ui, rack);
        });
    });
    out.textures_delta.clear();
    (changed, out.shapes)
}

/// The frames of `events`, one each; whether any changed a setting (what goes to the player).
fn run(ctx: &egui::Context, rack: &mut MasterRack, events: Vec<Event>, m: Modifiers) -> bool {
    let mut changed = false;
    for e in events {
        changed |= frame(ctx, rack, vec![e], m).0;
    }
    for _ in 0..20 {
        changed |= frame(ctx, rack, vec![], m).0;
    }
    changed
}

fn button(pos: Pos2, b: PointerButton, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: b,
        pressed,
        modifiers: Modifiers::default(),
    }
}

fn drag(ctx: &egui::Context, rack: &mut MasterRack, from: Pos2, to: Pos2, m: Modifiers) -> bool {
    let primary = PointerButton::Primary;
    let start = from + (to - from).normalized() * 12.0;
    run(
        ctx,
        rack,
        vec![
            Event::PointerMoved(from),
            button(from, primary, true),
            Event::PointerMoved(start),
            Event::PointerMoved(to),
            button(to, primary, false),
        ],
        m,
    )
}

fn rack(texture: RackTexture, zoom: f32, flipped: bool) -> (egui::Context, MasterRack) {
    let ctx = egui::Context::default();
    let mut rack = MasterRack {
        texture,
        zoom,
        ..Default::default()
    };
    rack.settings.active = true;
    run(&ctx, &mut rack, vec![], Modifiers::default());
    if flipped {
        rack.flip();
        run(&ctx, &mut rack, vec![], Modifiers::default());
    }
    (ctx, rack)
}

fn to_screen(ctx: &egui::Context) -> egui::emath::TSTransform {
    let layer = egui::Id::unique("master_rack_zoom");
    [egui::Order::Background, egui::Order::Middle]
        .into_iter()
        .find_map(|o| ctx.layer_transform_to_global(egui::LayerId::new(o, layer)))
        .unwrap_or_default()
}

/// Where the widget `id` is on the screen.
fn widget(ctx: &egui::Context, id: egui::Id) -> Rect {
    let r = ctx.read_response(id).expect("the widget is drawn");
    let t = ctx.layer_transform_to_global(r.layer_id);
    t.map_or(r.rect, |t| t * r.rect)
}

/// MASTER IN's plate on the screen.
fn plate(ctx: &egui::Context, rack: &MasterRack) -> Rect {
    let &(_, r) = rack
        .plates
        .iter()
        .find(|(p, _)| *p == Plate::MasterIn)
        .expect("MASTER IN is drawn");
    to_screen(ctx) * r
}

/// The texts, filled or stroked rectangles and circles of a frame.
fn walk(shapes: &[ClippedShape], f: &mut impl FnMut(&Shape)) {
    fn go(s: &Shape, f: &mut impl FnMut(&Shape)) {
        match s {
            Shape::Vec(v) => v.iter().for_each(|s| go(s, f)),
            s => f(s),
        }
    }
    shapes.iter().for_each(|c| go(&c.shape, f));
}

/// The texts whose middle is in `inside`, with their ink's rectangles.
fn texts(shapes: &[ClippedShape], inside: Rect) -> Vec<(String, Rect)> {
    let mut v = Vec::new();
    walk(shapes, &mut |s| {
        if let Shape::Text(t) = s {
            let r = t.galley.mesh_bounds.translate(t.pos.to_vec2());
            if inside.contains(r.center()) {
                v.push((t.galley.text().to_string(), r));
            }
        }
    });
    v
}

fn text(all: &[(String, Rect)], s: &str) -> Rect {
    all.iter()
        .find(|(t, _)| t == s)
        .unwrap_or_else(|| panic!("no {s:?} in {all:?}"))
        .1
}

/// AC #1: the front's plate is 78 points high and the back's the same, at every skin and zoom;
/// the title, TRIM, the slider and its value are one row and clear of each other.
#[test]
fn the_front_is_one_row_and_the_plate_is_78_points_front_and_back() {
    let _look = crate::art::LookGuard::take();
    for texture in SKINS {
        for zoom in ZOOMS {
            let run_name = format!("{texture:?} {zoom}");
            let (ctx, mut rack) = rack(texture, zoom, false);
            let shapes = frame(&ctx, &mut rack, vec![], Modifiers::default()).1;
            assert_eq!(rack.unit_heights[&Plate::MasterIn], 78.0 + PLATE_GAP);
            assert_eq!(
                Plate::MasterIn.default_height(),
                78.0 + PLATE_GAP,
                "{run_name}"
            );
            let plate_rect = plate(&ctx, &rack);
            assert!(
                (plate_rect.height() - 78.0 * zoom).abs() < 0.5,
                "{run_name}"
            );
            let all = texts(&shapes, plate_rect);
            let slider = widget(&ctx, trim_slider_id());
            let title = text(&all, "MASTER IN");
            let label = text(&all, "TRIM");
            let value = text(&all, "+0.0 dB");
            assert!(title.right() < label.left(), "{run_name}");
            assert!(label.right() < slider.left(), "{run_name}");
            assert!(slider.right() < value.left(), "{run_name}");
            // the value is next to the slider's right end
            assert!(value.left() - slider.right() < 12.0 * zoom, "{run_name}");
            // the slider is 30 % of the plate's width
            assert!(
                (slider.width() - 0.3 * plate_rect.width()).abs() < 0.5,
                "{run_name} {slider:?}"
            );
            for r in [title, label, value] {
                let dy = (r.center().y - slider.center().y).abs();
                assert!(dy < 3.0 * zoom, "{run_name} {r:?} {slider:?}");
            }
            assert!(
                plate_rect.shrink(8.0 * zoom).contains_rect(slider),
                "{run_name}"
            );
            rack.flip();
            run(&ctx, &mut rack, vec![], Modifiers::default());
            let back = plate(&ctx, &rack);
            assert!((back.height() - 78.0 * zoom).abs() < 0.5, "{run_name}");
        }
    }
}

/// AC #2: the slider drags with the cap under the pointer (Shift: a fifth as far), turns with
/// the wheel, and a double click sets 0 dB; each is a settings change, which the app sends to
/// the player. The range is -24 to +3 dB (task-265).
#[test]
fn the_slider_drags_wheels_and_resets_the_trim() {
    for zoom in ZOOMS {
        let (ctx, mut rack) = rack(RackTexture::Off, zoom, false);
        let value = |r: &MasterRack| r.settings.banks[0].input_trim_db;
        let s = widget(&ctx, trim_slider_id());
        // dB per point of the screen: the cap travels the track less 8 points at each end
        let per_point = 27.0 / (s.width() - 16.0 * zoom);
        let at = s.center();
        let none = Modifiers::default();
        rack.settings.banks[0].input_trim_db = -18.0;
        assert!(drag(&ctx, &mut rack, at, at + vec2(40.0, 0.0), none));
        let v = value(&rack);
        assert!(
            (v + 18.0 - 40.0 * per_point).abs() < 0.2,
            "zoom {zoom}: {v}"
        );
        // up and down do nothing
        assert!(!drag(&ctx, &mut rack, at, at + vec2(0.0, 40.0), none));
        rack.settings.banks[0].input_trim_db = 0.0;
        assert!(drag(
            &ctx,
            &mut rack,
            at,
            at - vec2(120.0, 0.0),
            Modifiers::SHIFT
        ));
        let fine = value(&rack);
        assert!(
            (fine + 24.0 * per_point).abs() < 0.2,
            "zoom {zoom}: {fine} with Shift"
        );
        // Shift sets fine values on the short travel: 20 points are under 1 dB
        rack.settings.banks[0].input_trim_db = 0.0;
        rack.settings.banks[0].input_trim_db = -6.0;
        drag(&ctx, &mut rack, at, at + vec2(20.0, 0.0), Modifiers::SHIFT);
        let small = value(&rack) + 6.0;
        assert!(small > 0.0 && small < 1.0, "zoom {zoom}: {small}");
        // past the ends: the range
        drag(&ctx, &mut rack, at, at + vec2(1500.0, 0.0), none);
        assert_eq!(value(&rack), 3.0);
        drag(&ctx, &mut rack, at, at - vec2(1500.0, 0.0), none);
        assert_eq!(value(&rack), -24.0);
        let wheel = Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, 50.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: none,
        };
        let events = vec![Event::PointerMoved(at), wheel];
        assert!(run(&ctx, &mut rack, events, none), "zoom {zoom}: the wheel");
        assert!(value(&rack) > -24.0, "zoom {zoom}: {}", value(&rack));
        // a double click
        let p = PointerButton::Primary;
        let clicks = vec![
            button(at, p, true),
            button(at, p, false),
            button(at, p, true),
            button(at, p, false),
        ];
        assert!(run(&ctx, &mut rack, clicks, none), "zoom {zoom}: reset");
        assert_eq!(value(&rack), 0.0);
    }
}

/// task-265: the groove's 0 dB mark is where 0 dB is on -24 to +3 dB, near the right end, and
/// the cap is on it at 0 dB.
#[test]
fn the_0_db_mark_is_near_the_right_end() {
    let (ctx, mut rack) = rack(RackTexture::Off, 1.0, false);
    let shapes = frame(&ctx, &mut rack, vec![], Modifiers::default()).1;
    let s = widget(&ctx, trim_slider_id());
    let x = s.left() + 8.0 + 24.0 / 27.0 * (s.width() - 16.0);
    let mut marks = Vec::new();
    walk(&shapes, &mut |sh| {
        if let Shape::Circle(c) = sh
            && c.radius == 1.6
            && s.expand(1.0).contains(c.center)
        {
            marks.push(c.center);
        }
    });
    assert_eq!(marks.len(), 2, "{marks:?}");
    for m in marks {
        assert!((m.x - x).abs() < 0.5, "{m:?} {x}");
        assert!((m.y - s.center().y).abs() > 11.0, "{m:?}");
    }
}

/// AC #2: a cable of ORB-LFO2000 into the trim shows a teal mark under the groove, with its
/// dot at the effective value; the set value and its text stay.
#[test]
fn a_modulated_trim_is_marked_under_the_slider() {
    let (ctx, mut rack) = rack(RackTexture::Off, 1.0, false);
    let dots = |shapes: &[ClippedShape]| {
        let mut v = Vec::new();
        walk(shapes, &mut |s| {
            if let Shape::Circle(c) = s
                && c.fill == live::RING
                && c.radius == live::DOT_RADIUS
            {
                v.push(c.center);
            }
        });
        v
    };
    let none = Modifiers::default();
    assert!(dots(&frame(&ctx, &mut rack, vec![], none).1).is_empty());
    rack.meters.modules.lfo[0].cv[0] = Some(CvMeter {
        to: ParamId::from_key("input.trim_db").unwrap().into(),
        norm: 0.75,
    });
    let shapes = frame(&ctx, &mut rack, vec![], none).1;
    let s = widget(&ctx, trim_slider_id());
    let found = dots(&shapes);
    assert_eq!(found.len(), 1, "{found:?}");
    let want = pos2(
        s.left() + 8.0 + 0.75 * (s.width() - 16.0),
        s.center().y + 16.5,
    );
    assert!((found[0] - want).length() < 0.5, "{:?} {want:?}", found[0]);
    assert!(plate(&ctx, &rack).shrink(3.0).contains(found[0]));
    assert_eq!(rack.settings.banks[0].input_trim_db, 0.0);
    text(&texts(&shapes, plate(&ctx, &rack)), "+0.0 dB");
}

fn trim_id() -> egui::Id {
    cv_trim_id("input.trim_db")
}

fn cv_trim_id(key: &str) -> egui::Id {
    let key = ParamRef::from_key(key).unwrap().key();
    egui::Id::unique(("master_rack_cv_trim", key))
}

fn input() -> Jack {
    Jack::In(ParamRef::from_key("input.trim_db").unwrap())
}

fn pad_input() -> Jack {
    Jack::In(ParamRef::from_key("input.pad").unwrap())
}

fn jack(ctx: &egui::Context, rack: &MasterRack, j: Jack) -> Pos2 {
    to_screen(ctx) * rack.cv.pos(j).expect("the jack is drawn")
}

/// AC #3: the CV inputs of TRIM and PAD are in the audio jacks' row, at the left of AUDIO IN and
/// clear of it, of the vents, the name and the serial sticker, at every skin and zoom.
#[test]
fn the_back_has_the_cv_input_in_the_jacks_row() {
    let _look = crate::art::LookGuard::take();
    for texture in SKINS {
        for zoom in ZOOMS {
            let name = format!("{texture:?} {zoom}");
            let (ctx, mut rack) = rack(texture, zoom, true);
            let shapes = frame(&ctx, &mut rack, vec![], Modifiers::default()).1;
            let full = plate(&ctx, &rack);
            let at = jack(&ctx, &rack, input());
            let pot = widget(&ctx, trim_id());
            let mix_out = jack(
                &ctx,
                &rack,
                Jack::AudioOut(
                    orb_engine::master_rack::ModuleRef::MASTER_IN
                        .output(orb_engine::master_rack::MASTER_IN_MIX),
                ),
            );
            assert!((at.y - mix_out.y).abs() < 0.5, "{name}: one row");
            assert!((pot.center().y - at.y).abs() < 0.5, "{name}");
            let pad_at = jack(&ctx, &rack, pad_input());
            let pad_pot = widget(&ctx, cv_trim_id("input.pad"));
            assert!((pad_at.y - at.y).abs() < 0.5, "{name}: one row");
            assert!(
                (pad_at.x - at.x - 48.0 * zoom).abs() < 0.5,
                "{name}: beside TRIM"
            );
            // the recess around both jacks and their pots
            let well = Rect::from_center_size(at + vec2(32.0, 2.0) * zoom, vec2(96.0, 40.0) * zoom);
            assert!(full.contains_rect(well), "{name}");
            assert!(well.expand(0.1).contains_rect(pot), "{name}");
            assert!(well.expand(0.1).contains_rect(pad_pot), "{name}");
            let all = texts(&shapes, full);
            let audio = text(&all, "AUDIO IN");
            assert!(well.right() < audio.center().x - 32.0 * zoom, "{name}");
            for (s, x) in [
                ("CV INPUT", well.center().x),
                ("TRIM", at.x + 8.0 * zoom),
                ("PAD", pad_at.x + 8.0 * zoom),
            ] {
                let r = text(&all, s);
                assert!(full.contains_rect(r), "{name} {s}");
                assert!((r.center().x - x).abs() < zoom, "{name} {s}");
            }
            for (t, r) in &all {
                if !["CV INPUT", "TRIM", "PAD"].contains(&t.as_str()) {
                    let taken = text(&all, "CV INPUT")
                        .union(text(&all, "TRIM"))
                        .union(text(&all, "PAD"));
                    assert!(!r.intersects(well.union(taken)), "{name}: over {t}");
                }
            }
            // no other rectangle of the plate (vents, the serial sticker, the jacks' recesses)
            let mut recesses = 0;
            walk(&shapes, &mut |s| {
                if let Shape::Rect(r) = s
                    && full.contains_rect(r.rect)
                    && r.rect.width() < 0.5 * full.width()
                {
                    // the recess itself, and the trim pot's art inside it
                    let own = (r.rect.min - well.min).length() < zoom
                        && (r.rect.max - well.max).length() < zoom;
                    if own {
                        recesses += 1;
                        return;
                    }
                    let inside = r.brush.is_some() && well.contains_rect(r.rect);
                    assert!(
                        inside || !r.rect.intersects(well),
                        "{name}: over {:?}",
                        r.rect
                    );
                }
            });
            assert_eq!(recesses, 1, "{name}: the recess is drawn");
        }
    }
}

/// AC #3: in its new place the input takes a cable from ORB-LFO2000, its trim pot turns the
/// cable's trim, and the right click's Disconnect pulls it out.
#[test]
fn the_cv_input_takes_a_cable_a_trim_and_disconnect() {
    for zoom in ZOOMS {
        let (ctx, mut rack) = rack(RackTexture::Off, zoom, true);
        let none = Modifiers::default();
        let from = CvSource::new(0, CvOutput::all().next().unwrap()).unwrap();
        let out = jack(&ctx, &rack, Jack::Out(from));
        let to = jack(&ctx, &rack, input());
        assert!(drag(&ctx, &mut rack, out, to, none), "zoom {zoom}: plugged");
        let id = ParamRef::from_key("input.trim_db").unwrap();
        let cable = |r: &MasterRack| r.settings.cv.cable_into(id).map(|c| (c.from, c.trim));
        assert_eq!(cable(&rack), Some((from, 0.5)), "zoom {zoom}");
        let pot = widget(&ctx, trim_id()).center();
        assert!(drag(&ctx, &mut rack, pot, pot - vec2(0.0, 40.0), none));
        assert!(cable(&rack).unwrap().1 > 0.5, "zoom {zoom}");
        let at = jack(&ctx, &rack, input());
        let second = PointerButton::Secondary;
        let click = vec![
            Event::PointerMoved(at),
            button(at, second, true),
            button(at, second, false),
        ];
        run(&ctx, &mut rack, click, none);
        let shapes = frame(&ctx, &mut rack, vec![], none).1;
        let all = texts(&shapes, Rect::EVERYTHING);
        let item = text(&all, "Disconnect").center();
        let p = PointerButton::Primary;
        let choose = vec![
            Event::PointerMoved(item),
            button(item, p, true),
            button(item, p, false),
        ];
        assert!(
            run(&ctx, &mut rack, choose, none),
            "zoom {zoom}: pulled out"
        );
        assert_eq!(cable(&rack), None, "zoom {zoom}");
    }
}

/// The PAD switch's button and its label on the screen (task-268).
fn pad_button(shapes: &[ClippedShape], inside: Rect, zoom: f32) -> (Rect, Rect) {
    let label = text(&texts(shapes, inside), "PAD -10 dB");
    let mut button = None;
    walk(shapes, &mut |s| {
        if let Shape::Rect(r) = s
            && (r.rect.height() - 20.0 * zoom).abs() < 0.5
            && r.rect.contains(label.center())
        {
            button = Some(r.rect);
        }
    });
    (button.expect("the switch's button"), label)
}

/// task-268: PAD is at the right end of the row, where the other plates have ACTIVE, clear of
/// the value, and the plate stays 78 points, at every skin and zoom; off at first.
#[test]
fn the_pad_is_at_the_right_end_of_the_row() {
    let _look = crate::art::LookGuard::take();
    for texture in SKINS {
        for zoom in ZOOMS {
            let name = format!("{texture:?} {zoom}");
            let (ctx, mut rack) = rack(texture, zoom, false);
            assert!(!rack.settings.banks[0].input_pad);
            let shapes = frame(&ctx, &mut rack, vec![], Modifiers::default()).1;
            let full = plate(&ctx, &rack);
            assert!((full.height() - 78.0 * zoom).abs() < 0.5, "{name}");
            let (button, label) = pad_button(&shapes, full, zoom);
            // the frame's margin and stroke
            let gap = (full.right() - button.right()) / zoom;
            assert!((16.0..=18.0).contains(&gap), "{name}: {gap}");
            let value = text(&texts(&shapes, full), "+0.0 dB");
            assert!(value.right() + 20.0 * zoom < button.left(), "{name}");
            let slider = widget(&ctx, trim_slider_id());
            let dy = (label.center().y - slider.center().y).abs();
            assert!(dy < 3.0 * zoom, "{name}: {dy}");
            assert!(full.shrink(8.0 * zoom).contains_rect(button), "{name}");
        }
    }
}

/// task-268: a click switches PAD on and off, each a change the app sends to the player; TRIM
/// stays.
#[test]
fn a_click_switches_the_pad() {
    for zoom in ZOOMS {
        let (ctx, mut rack) = rack(RackTexture::Off, zoom, false);
        let shapes = frame(&ctx, &mut rack, vec![], Modifiers::default()).1;
        let at = pad_button(&shapes, plate(&ctx, &rack), zoom).0.center();
        let p = PointerButton::Primary;
        for want in [true, false] {
            let click = vec![
                Event::PointerMoved(at),
                button(at, p, true),
                button(at, p, false),
            ];
            let changed = run(&ctx, &mut rack, click, Modifiers::default());
            assert!(changed, "zoom {zoom}");
            assert_eq!(rack.settings.banks[0].input_pad, want, "zoom {zoom}");
            assert_eq!(rack.settings.banks[0].input_trim_db, 0.0);
        }
    }
}

/// task-268: PAD's CV input takes a cable.
#[test]
fn the_pads_cv_input_takes_a_cable() {
    for zoom in ZOOMS {
        let (ctx, mut rack) = rack(RackTexture::Off, zoom, true);
        let from = CvSource::new(0, CvOutput::all().next().unwrap()).unwrap();
        let out = jack(&ctx, &rack, Jack::Out(from));
        let to = jack(&ctx, &rack, pad_input());
        assert!(drag(&ctx, &mut rack, out, to, Modifiers::default()));
        let id = ParamRef::from_key("input.pad").unwrap();
        let cable = rack.settings.cv.cable_into(id).map(|c| c.from);
        assert_eq!(cable, Some(from), "zoom {zoom}");
    }
}
