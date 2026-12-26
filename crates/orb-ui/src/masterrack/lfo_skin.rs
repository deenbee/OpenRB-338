//! ORB-LFO2000's own look, an analog modular synthesizer's (task-278): brushed aluminum, black
//! fluted knobs with white pointers, thin printed lines and small round red lamps. It only
//! paints: every place and size is the layout's (`lfo.rs`), and it follows neither the rack's
//! SKIN nor the panel's. The aluminum and the knob are parts of `orb-ui-art`
//! (`parts/lfo.rs`), rasterized once per size.

use std::f32::consts::PI;

use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, pos2,
    text::LayoutJob, text::TextFormat, vec2,
};

use super::{live, machine, part_plate};
use crate::app::paint_art;
use crate::{art, behavior};

const fn rgb(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

/// The aluminum, and its color without the art.
const ALUMINUM: Color32 = rgb(0xcbc7bb);
const EDGE: Color32 = rgb(0x6d6a62);
/// The print.
const INK: Color32 = rgb(0x141414);
const SOFT: Color32 = rgb(0x2c2b28);
/// The value under a knob.
const VALUE: Color32 = rgb(0x8c1f14);
/// The aluminum inside a section's frame (a little lighter).
const SECTION: Color32 = rgb(0xd8d4c8);
const GLASS: Color32 = rgb(0x17140f);
const TRACE: Color32 = rgb(0xffd68a);
const TRACE_OFF: Color32 = rgb(0x7d7a72);
/// The one accent: the lamps, the dot of the display and the band of the back's mark.
pub(super) const LAMP: Color32 = rgb(0xff3b26);
const LAMP_OFF: Color32 = rgb(0x521a14);
/// The live ring of a modulated knob: the rack's teal, darkened to stand off the aluminum.
pub(super) const RING: Color32 = rgb(0x005f6b);

/// The plate's face.
const FACE: &str = "rack_face_lfo";
/// The knob's parts: its shadow, what turns, and the light on it.
const KNOB: [&str; 3] = [
    "rack_knob_lfo_body",
    "rack_knob_lfo_pointer",
    "rack_knob_lfo_cap",
];
/// The knob parts' side, in points.
const KNOB_ART: f32 = 41.0;
/// The radius of a switch's lamp (the lit disc).
const SWITCH_LAMP: f32 = 3.9;

fn polar(c: Pos2, r: f32, deg: f32) -> Pos2 {
    let a = deg.to_radians();
    c + vec2(a.sin(), -a.cos()) * r
}

fn white(a: u8) -> Color32 {
    Color32::from_white_alpha(a)
}

fn black(a: u8) -> Color32 {
    Color32::from_black_alpha(a)
}

/// Text with letter spacing; `bold` draws it twice, half a point apart. Gives its rectangle.
#[allow(clippy::too_many_arguments)]
fn print(
    p: &Painter,
    at: Pos2,
    anchor: Align2,
    text: &str,
    size: f32,
    spacing: f32,
    color: Color32,
    bold: bool,
) -> Rect {
    let mut job = LayoutJob::default();
    let format = TextFormat {
        font_id: FontId::proportional(size),
        extra_letter_spacing: spacing,
        color,
        ..Default::default()
    };
    job.append(text, 0.0, format);
    let g = p.layout_job(job);
    let r = anchor.anchor_size(at, g.size());
    p.galley(r.min, g.clone(), color);
    if bold {
        p.galley(r.min + vec2(0.55, 0.0), g, color);
    }
    r
}

/// The plate in `r`, under everything.
pub(super) fn plate(ui: &Ui, r: Rect) -> Shape {
    let line = |shade: Color32, r: Rect, radius: f32| {
        Shape::rect_stroke(r, radius, Stroke::new(1.0, shade), StrokeKind::Inside)
    };
    let none = art::GrainTransform::None;
    Shape::Vec(vec![
        part_plate(ui, FACE, 1.0, r, none, ALUMINUM),
        // the printed frame, between the screws
        line(black(110), r.shrink2(vec2(16.0, 4.0)), 6.0),
        line(EDGE, r, 1.0),
        Shape::line_segment(
            [
                r.left_top() + vec2(3.0, 1.5),
                r.right_top() + vec2(-3.0, 1.5),
            ],
            Stroke::new(1.0, white(60)),
        ),
    ])
}

/// The unit's title over the row `row` of a plate whose content ends at `right`. `number` is
/// `""` or `" #2"`.
pub(super) fn title(p: &Painter, row: Rect, right: f32, number: &str) {
    let name = format!("ORB-LFO2000{number}");
    let y = row.center().y;
    let at = pos2(row.left() + 8.0, y);
    let r = print(p, at, Align2::LEFT_CENTER, &name, 17.0, 2.5, INK, true);
    let at = pos2(r.right() + 14.0, y + 1.0);
    let what = "DUAL LFO  \u{b7}  CV ONLY";
    let s = print(p, at, Align2::LEFT_CENTER, what, 9.0, 1.5, INK, false);
    let end = pos2(right - 14.0, y);
    let cv = "CONTROL VOLTAGE";
    let c = print(p, end, Align2::RIGHT_CENTER, cv, 9.0, 1.0, INK, true);
    // a printed double rule between them
    for dy in [-2.5, 1.5] {
        let (a, b) = (s.right() + 14.0, c.left() - 14.0);
        if b > a {
            p.line_segment([pos2(a, y + dy), pos2(b, y + dy)], Stroke::new(1.0, INK));
        }
    }
}

/// The frame of one LFO's section, in `r`.
pub(super) fn section(r: Rect) -> Shape {
    Shape::Vec(vec![
        Shape::rect_filled(r, 7.0, SECTION.gamma_multiply(0.75)),
        Shape::rect_stroke(r, 7.0, Stroke::new(1.6, INK), StrokeKind::Inside),
    ])
}

/// `LFO 1` / `LFO 2` in `r`: white on a printed black tag.
pub(super) fn lfo_name(p: &Painter, r: Rect, name: &str) {
    p.rect_filled(r.expand2(vec2(3.0, 2.0)), 2.0, INK);
    let ink = rgb(0xf2efe6);
    let at = r.center();
    print(p, at, Align2::CENTER_CENTER, name, 11.0, 0.0, ink, true);
}

/// The color of a lamp lit at `level` (0 to 1).
pub(super) fn lamp_color(level: f32) -> Color32 {
    LAMP_OFF.lerp_to_gamma(LAMP, level)
}

/// A lamp in a chrome bezel at `c`, its disc of radius `radius`, lit at `level` (0 to 1).
pub(super) fn lamp(p: &Painter, c: Pos2, radius: f32, level: f32) {
    if level > 0.05 {
        p.circle_filled(c, 8.5, LAMP.gamma_multiply(0.30 * level));
    }
    p.circle_filled(c, radius + 1.7, rgb(0x55534e));
    p.circle_filled(c, radius + 1.1, rgb(0xf4f2ec));
    p.circle_filled(c, radius, lamp_color(level));
    p.circle_filled(c + vec2(-1.2, -1.3), 1.0, white(90));
}

/// A switch with its lamp; the size of the rack's `led_switch`. Whether it was clicked.
pub(super) fn switch(ui: &mut Ui, label: &str, on: &mut bool, tip: &str) -> bool {
    let font = FontId::proportional(11.0);
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, INK);
    let size = vec2(galley.size().x + 26.0, 20.0);
    let (r, resp) = ui.allocate_exact_size(size, Sense::click());
    let p = ui.painter();
    let fill = if resp.hovered() {
        rgb(0xf4f1e8)
    } else {
        rgb(0xe6e3d8)
    };
    p.rect_filled(r, 10.0, fill);
    p.rect_stroke(r, 10.0, Stroke::new(1.0, INK), StrokeKind::Inside);
    let c = pos2(r.left() + 11.0, r.center().y);
    lamp(p, c, SWITCH_LAMP, f32::from(u8::from(*on)));
    let at = pos2(r.left() + 21.0, r.center().y - galley.size().y / 2.0);
    p.galley(at, galley, INK);
    let clicked = resp.clicked();
    if clicked {
        *on = !*on;
    }
    resp.on_hover_text(tip);
    clicked
}

/// A waveform button (`up`: pointing up). Whether it was clicked.
pub(super) fn arrow(ui: &mut Ui, up: bool, tip: &str) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(20.0, 16.0), Sense::click());
    let p = ui.painter();
    let fill = if resp.hovered() {
        rgb(0x3f4244)
    } else {
        rgb(0x1b1b1b)
    };
    p.rect_filled(r, 3.0, fill);
    p.rect_stroke(r, 3.0, Stroke::new(1.0, Color32::BLACK), StrokeKind::Inside);
    p.line_segment(
        [
            r.left_top() + vec2(4.0, 1.5),
            r.right_top() + vec2(-4.0, 1.5),
        ],
        Stroke::new(1.0, white(60)),
    );
    let c = r.center();
    let s = if up { -1.0 } else { 1.0 };
    p.add(Shape::convex_polygon(
        vec![
            c + vec2(0.0, 3.0 * s),
            c + vec2(-4.5, -2.5 * s),
            c + vec2(4.5, -2.5 * s),
        ],
        rgb(0xf4f2ec),
        Stroke::NONE,
    ));
    let clicked = resp.clicked();
    resp.on_hover_text(tip);
    clicked
}

/// The window of the display whose place is `r`, with the wave's name. Gives the rectangle the
/// trace goes in.
pub(super) fn display(p: &Painter, r: Rect, name: &str) -> Rect {
    let glass = r.expand2(vec2(2.0, 0.0));
    let bezel = glass.expand(1.5);
    p.rect_filled(bezel, 4.0, rgb(0xefede6));
    let edge = Stroke::new(1.0, rgb(0x55534e));
    p.rect_stroke(bezel, 4.0, edge, StrokeKind::Inside);
    p.rect_filled(glass, 3.0, GLASS);
    let edge = Stroke::new(1.0, Color32::BLACK);
    p.rect_stroke(glass, 3.0, edge, StrokeKind::Inside);
    let area = Rect::from_min_max(
        pos2(glass.left() + 5.0, glass.top() + 11.0),
        pos2(glass.right() - 13.0, glass.bottom() - 3.0),
    );
    let mid = area.center().y;
    p.line_segment(
        [pos2(area.left(), mid), pos2(area.right(), mid)],
        Stroke::new(1.0, white(34)),
    );
    let at = glass.left_top() + vec2(6.0, 1.0);
    let ink = rgb(0xf2ead8);
    print(p, at, Align2::LEFT_TOP, name, 8.0, 0.8, ink, false);
    area
}

/// The color of the display's dot: the accent, or the trace's gray with the LFO off.
pub(super) fn dot_color(on: bool) -> Color32 {
    if on { LAMP } else { TRACE_OFF }
}

/// The trace through `points`; `on` is the LFO's switch.
pub(super) fn trace(p: &Painter, points: Vec<Pos2>, on: bool) {
    let color = if on { TRACE } else { TRACE_OFF };
    p.add(Shape::line(points, Stroke::new(1.6, color)));
}

/// The scale, the knob and its texts in the knob's cell. `t` is the position (0 to 1), `driven`
/// the effective position of a modulated knob.
pub(super) fn knob(ui: &Ui, cell: Rect, t: f32, driven: Option<f32>, label: &str, value: &str) {
    let p = ui.painter();
    // a pixel's middle, so the scale's upright and level marks are sharp at 1x
    let c = pos2(
        cell.center().x.floor() + 0.5,
        (cell.top() + 29.0).floor() + 0.5,
    );
    scale(p, c);
    if let Some(norm) = driven {
        live::ring_in(p, c, 22.8, t, norm, (RING, RING));
    }
    let angle = behavior::knob_angle((t * behavior::KNOB_MAX as f32).round() as i32);
    let rect = Rect::from_center_size(c, egui::Vec2::splat(KNOB_ART));
    let turn = Some((angle.to_radians(), vec2(0.5, 0.5)));
    for (name, turn) in [(KNOB[0], None), (KNOB[1], turn), (KNOB[2], None)] {
        if let Some(part) = art::classic_part(name) {
            paint_art(ui, part, rect, turn, Color32::WHITE);
        }
    }
    let at = pos2(cell.center().x, cell.top() + 66.0);
    print(p, at, Align2::CENTER_TOP, label, 10.0, 0.5, SOFT, false);
    let at = pos2(cell.center().x, cell.top() + 78.0);
    let font = FontId::monospace(10.5);
    p.text(at, Align2::CENTER_TOP, value, font, VALUE);
}

/// The printed scale around a knob: an arc and eleven marks, the ends and the middle longer.
fn scale(p: &Painter, c: Pos2) {
    let n = 40;
    let arc = (0..=n)
        .map(|i| polar(c, 25.0, -135.0 + 270.0 * i as f32 / n as f32))
        .collect();
    p.add(Shape::line(arc, Stroke::new(1.0, INK)));
    for i in 0..=10 {
        let a = -135.0 + 27.0 * i as f32;
        let (len, w) = if i % 5 == 0 { (5.0, 1.6) } else { (3.0, 1.0) };
        p.line_segment(
            [polar(c, 25.0, a), polar(c, 25.0 + len, a)],
            Stroke::new(w, INK),
        );
    }
}

/// The print between the sections: LFO 2 drives LFO 1's rate. `left` and `right` are the
/// sections' rectangles, `y` the cross knob's middle.
pub(super) fn link(p: &Painter, left: Rect, right: Rect, y: f32) {
    let x = (left.right() + right.left()) / 2.0;
    let line = Stroke::new(1.4, INK);
    p.line_segment([pos2(right.left(), y), pos2(x + 29.0, y)], line);
    p.line_segment([pos2(x - 29.0, y), pos2(left.right() + 4.0, y)], line);
    p.add(Shape::convex_polygon(
        vec![
            pos2(left.right() + 0.5, y),
            pos2(left.right() + 7.0, y - 4.0),
            pos2(left.right() + 7.0, y + 4.0),
        ],
        INK,
        Stroke::NONE,
    ));
    // a wave under the knob
    let base = y + 72.0;
    if base < left.bottom() - 6.0 {
        let points = (0..=48)
            .map(|i| {
                let t = i as f32 / 48.0;
                pos2(x - 24.0 + 48.0 * t, base - 6.0 * (t * 4.0 * PI).sin())
            })
            .collect();
        p.add(Shape::line(points, line));
    }
}

/// The mark by the unit's name on the back: a piece of its aluminum with the lamps' red.
pub(super) fn back_mark(p: &Painter, name: Rect) {
    machine::swatch(p, ALUMINUM, LAMP, name);
}

#[cfg(test)]
#[path = "lfo_skin_test.rs"]
mod tests;
