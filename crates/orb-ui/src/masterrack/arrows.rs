//! The two small arrows on the back of every movable module's plate: a click moves the module
//! one place up or down (`MasterRack::reorder_module`). No cable is touched, unlike dragging
//! its title on the front: every cable stays on its module, so what is heard does not change.
//! They sit in the strip along the plate's top edge, centered, which is free of jacks, labels,
//! trims and serial plates on every kind, and they are painted after the cables.
//!
//! The view follows the module moved, so the same arrow stays under the pointer. Where the
//! scroll range does not let it, another module's arrow can end up there: until the pointer
//! moves (or the wheel turns) only the module just moved answers.

use eframe::egui::{
    self, Color32, Id, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2,
};
use orb_engine::master_rack::ModuleRef;

use super::plate::{Plate, name_in};
use super::{AMBER, CREAM, LABEL, MasterRack, PLATE_EDGE, PLATE_GAP, PLATE_LIGHT};

/// An arrow's size, the gap between the two, and how far under the plate's top they are.
const SIZE: egui::Vec2 = vec2(22.0, 10.0);
const BETWEEN: f32 = 4.0;
const TOP: f32 = 1.0;
/// How far (screen points) the pointer may move and still be "where it was".
const SLACK: f32 = 4.0;
/// The fill of an arrow that answers, and of one that is off.
const FILL: Color32 = Color32::from_rgb(0x2c, 0x2e, 0x33);
const FILL_OFF: Color32 = Color32::from_rgb(0x20, 0x21, 0x24);

/// The window's memory of the last arrow clicked: where the pointer was (screen) and the module
/// moved.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Arrows {
    last: Option<(Pos2, ModuleRef)>,
}

/// The up and the down arrow of the plate drawn in `plate`.
fn arrow_rects(plate: Rect) -> [Rect; 2] {
    let (x, y) = (plate.center().x, plate.top() + TOP);
    [
        Rect::from_min_size(pos2(x - BETWEEN / 2.0 - SIZE.x, y), SIZE),
        Rect::from_min_size(pos2(x + BETWEEN / 2.0, y), SIZE),
    ]
}

/// Whether an arrow of a module plate in `plates`, on or off, is at `p`.
pub(super) fn covers(plates: &[(Plate, Rect)], p: Pos2) -> bool {
    plates
        .iter()
        .filter(|(plate, _)| plate.module().is_some())
        .any(|&(_, r)| arrow_rects(r).iter().any(|a| a.contains(p)))
}

/// The id of the arrow of `m`.
pub(super) fn arrow_id(m: ModuleRef, up: bool) -> Id {
    Id::unique(("master_rack_arrow", m, up))
}

/// Draws the arrows of the module plates in `plates` and moves a module when one is clicked.
/// Returns whether the rack changed.
pub(super) fn arrows_ui(ui: &mut Ui, rack: &mut MasterRack, plates: &[(Plate, Rect)]) -> bool {
    let (at, wheel) = ui.input(|i| {
        let wheel = i.smooth_scroll_delta != egui::Vec2::ZERO;
        (i.pointer.latest_pos(), wheel)
    });
    if let Some((spot, _)) = rack.arrows.last
        && (wheel || at.is_none_or(|p| p.distance(spot) > SLACK))
    {
        rack.arrows.last = None;
    }
    let free = rack.cv.grab.is_none() && !rack.column.holds();
    let n = rack.settings.patch.len();
    let mut click = None;
    for &(plate, r) in plates {
        let Some(m) = plate.module() else { continue };
        let Some(pos) = rack.settings.patch.position(m) else {
            continue;
        };
        let other = rack.arrows.last.is_some_and(|(_, last)| last != m);
        for (rect, up) in arrow_rects(r).into_iter().zip([true, false]) {
            let on = if up { pos > 0 } else { pos + 1 < n };
            let live = on && free && !other;
            let sense = if live { Sense::click() } else { Sense::hover() };
            let resp = ui.interact(rect, arrow_id(m, up), sense);
            arrow_art(ui, rect, up, on, live && resp.hovered());
            if live && resp.clicked() {
                click = Some((m, pos, up));
            }
            if free {
                let name = name_in(&rack.settings.patch, rack.third_party(), m);
                let way = if up { "up" } else { "down" };
                let tip = if !on {
                    let end = if up { "first" } else { "last" };
                    format!("{name} is already the {end} module")
                } else if other {
                    "Move the pointer to use this arrow".to_string()
                } else {
                    format!("Move {name} {way} one place")
                };
                resp.on_hover_text(tip);
            }
        }
    }
    let Some((m, pos, up)) = click else {
        return false;
    };
    let to = if up { pos - 1 } else { pos + 1 };
    // the module it changes places with: as far as its plate is tall, `m` goes
    let passed = Plate::Module(rack.settings.patch.modules()[to]);
    let step = plates
        .iter()
        .find(|(p, _)| *p == passed)
        .map_or(0.0, |(_, r)| r.height() + PLATE_GAP);
    if !rack.reorder_module(m, to) {
        return false;
    }
    rack.arrows.last = at.map(|p| (p, m));
    // the rack's scroll area follows, in screen points (the zoomed layer is scaled)
    let zoom = ui
        .ctx()
        .layer_transform_to_global(ui.layer_id())
        .map_or(1.0, |t| t.scaling);
    let dy = if up { step } else { -step };
    ui.scroll_with_delta_animation(vec2(0.0, dy * zoom), egui::style::ScrollAnimation::none());
    true
}

/// One arrow in `r`: a small key with a triangle, lit while `hot`, dim when it is off.
fn arrow_art(ui: &Ui, r: Rect, up: bool, on: bool, hot: bool) {
    let p = ui.painter();
    let fill = if hot {
        PLATE_LIGHT
    } else if on {
        FILL
    } else {
        FILL_OFF
    };
    let edge = if hot { AMBER } else { PLATE_EDGE };
    p.rect_filled(r, 2.0, fill);
    p.rect_stroke(r, 2.0, Stroke::new(1.0, edge), StrokeKind::Inside);
    let ink = if hot {
        AMBER
    } else if on {
        CREAM
    } else {
        LABEL.gamma_multiply(0.35)
    };
    let c = r.center();
    let d = if up { -1.0 } else { 1.0 };
    p.add(Shape::convex_polygon(
        vec![
            c + vec2(0.0, 3.0 * d),
            c + vec2(-4.5, -2.5 * d),
            c + vec2(4.5, -2.5 * d),
        ],
        ink,
        Stroke::NONE,
    ));
}
