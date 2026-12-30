//! The fronts of the four fixed machine plates, 303 A, 303 B, 808 and 909 (task-275,
//! docs/modular_rack.md 13): the name, the MASTER / DIRECT light, the machine's level and pan
//! and its meter.
//!
//! LEVEL and PAN are no settings of the rack: they are the level fader and the pan knob of
//! that machine in ReBirth's mixer, shown a second time. The app puts the panel's positions in
//! [`MachineStrips`] before the rack is drawn and gives the panel the moves after it
//! (`App::machine_moves`), so a move here is the panel's own: the same event, recording and
//! automation. Drags and clicks do what they do there.
//!
//! Each plate looks like that machine's section of the default panel (the parts `rack_face_*`
//! and `rack_plate_*` of `orb-ui-art`, `parts/machines.rs`), whatever the rack's TEXTURE and
//! the panel's skin; all four have the same height and the same places.

use eframe::egui::{
    self, Align2, Color32, CursorIcon, FontId, PointerButton, Pos2, Rect, Response, Sense, Stroke,
    StrokeKind, Ui, Vec2, pos2, vec2,
};
use orb_engine::frame::Route;
use orb_engine::master_rack::{MACHINES, ModuleRef, RackSettings};

use super::plate::Plate;
use super::{
    GREEN, MasterRack, PLATE_GAP, RED, ScrewHead, YELLOW, min_height_id, part_plate, patch, screw,
    widget_id,
};
use crate::app::{automated_frame, paint_art, paint_part};
use crate::art;
use crate::behavior::{self, FADER_MAX};
use crate::model::Panel;

/// The plates' height, with the gap under them: MASTER IN's.
pub(super) const HEIGHT: f32 = 78.0 + PLATE_GAP;

// The places on a plate, in the art's pixels (`orb_ui_art::parts::machines`, compared by a
// test), and the points one takes.
const SCALE: f32 = 1.6;
const ART: Vec2 = vec2(528.0, 48.75);
/// The size of the part printed on it, a little past the plate's bottom edge.
const PRINT: Vec2 = vec2(528.0, 49.0);
const LIGHT_X: f32 = 87.0;
const LIGHT_Y: [f32; 2] = [17.6, 31.2];
const FADER_X: [f32; 2] = [150.0, 254.0];
const ROW_Y: f32 = 27.5;
const KNOB_X: f32 = 314.0;
const METER: [f32; 4] = [374.0, 23.0, 140.0, 9.0];
/// Where the values are read, at the right of their controls.
const LEVEL_TEXT_X: f32 = 275.0;
const PAN_TEXT_X: f32 = 343.0;
/// The knob with the ticks around it, the same on the four plates.
const DIAL: Vec2 = vec2(27.6, 27.6);
/// The fader's cap.
const CAP: Vec2 = vec2(11.0, 15.0);

/// What tells a machine's plate from the others'.
pub(super) struct Look {
    pub name: &'static str,
    face: &'static str,
    plate: &'static str,
    /// The pan knob: the panel's knob (its design, its body and its pointer) and how much of its
    /// size.
    knob: ([&'static str; 3], f32),
    /// The ink of the values.
    pub ink: Color32,
    /// The ring of the control under the pointer, and the mark by the name on the back.
    pub accent: Color32,
    /// The face's color, for the mark on the back.
    pub ground: Color32,
}

const KNOB_303: [&str; 3] = ["knob_303", "knob_303_body", "knob_303_pointer"];
const KNOB_808: [&str; 3] = ["knob_808_red", "knob_808_red_body", "knob_808_red_pointer"];
const KNOB_909: [&str; 3] = ["knob_909", "knob_909_body", "knob_909_pointer"];

const INK_303: Color32 = Color32::from_rgb(0x1b, 0x1c, 0x1e);
const SILVER: Color32 = Color32::from_rgb(0xe3, 0xe4, 0xe5);

pub(super) const LOOKS: [Look; MACHINES] = [
    Look {
        name: "303 A",
        face: "rack_face_303",
        plate: "rack_plate_303a",
        knob: (KNOB_303, 0.95),
        ink: INK_303,
        accent: Color32::from_rgb(0xe2, 0x41, 0x3b),
        ground: SILVER,
    },
    Look {
        name: "303 B",
        face: "rack_face_303",
        plate: "rack_plate_303b",
        knob: (KNOB_303, 0.95),
        ink: INK_303,
        accent: INK_303,
        ground: SILVER,
    },
    Look {
        name: "808",
        face: "rack_face_808",
        plate: "rack_plate_808",
        knob: (KNOB_808, 1.65),
        ink: Color32::from_rgb(0xef, 0xe9, 0xc6),
        accent: Color32::from_rgb(0xf0, 0x8a, 0x24),
        ground: Color32::from_rgb(0x4a, 0x47, 0x3d),
    },
    Look {
        name: "909",
        face: "rack_face_909",
        plate: "rack_plate_909",
        knob: (KNOB_909, 1.8),
        ink: Color32::from_rgb(0x3a, 0x3a, 0x37),
        accent: Color32::from_rgb(0xd8, 0x5a, 0x14),
        ground: Color32::from_rgb(0xe8, 0xe6, 0xe0),
    },
];

/// The name of machine `k`.
pub(super) fn name(k: u8) -> &'static str {
    LOOKS[usize::from(k)].name
}

/// A control of ReBirth's mixer that a plate shows again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Control {
    Level,
    Pan,
}

impl Control {
    /// The panel's id of this control of machine `k`.
    pub(crate) fn id(self, k: usize) -> String {
        let name = match self {
            Control::Level => "level",
            Control::Pan => "pan",
        };
        format!("mixer{}.{name}", k + 1)
    }
}

/// What a plate's control asks of the panel.
#[derive(Clone, Debug)]
pub(crate) enum Move {
    /// To this position, as a drag of the panel's own.
    To(i32),
    /// The double click of a knob of the panel.
    Default,
    /// Clicks of the other buttons (the automation editors, clearing the automation).
    Gesture(Response),
}

/// The machines' controls and meters as the panel has them, and what the plates changed.
#[derive(Clone, Debug, Default)]
pub(crate) struct MachineStrips {
    /// The positions (0 to 1000) of LEVEL and PAN, per machine.
    level: [i32; MACHINES],
    pan: [i32; MACHINES],
    /// The mixer's meter bytes (0 to 127).
    meter: [u8; MACHINES],
    /// Whether LEVEL and PAN have the panel's green frame of an automated control.
    automated: [[bool; 2]; MACHINES],
    /// What the plates ask of the panel since the last [`Self::take_moves`].
    moves: Vec<(usize, Control, Move)>,
    /// The control in the hand: the engine's value does not move it (`Panel::adopt`).
    held: Option<(usize, Control)>,
}

impl MachineStrips {
    /// Takes the panel's positions and meters, and which of its controls (by id) have the frame
    /// of an automated one, before the rack is drawn.
    pub(crate) fn follow(&mut self, panel: &Panel, automated: impl Fn(&str) -> bool) {
        for k in 0..MACHINES {
            let (level, pan) = (Control::Level.id(k), Control::Pan.id(k));
            self.level[k] = panel.fader(&level);
            self.pan[k] = panel.knob(&pan);
            self.automated[k] = [automated(&level), automated(&pan)];
        }
        self.meter = panel.channel_bytes;
        self.held = None;
    }

    /// The panel's id of the control in the hand.
    pub(crate) fn held(&self) -> Option<String> {
        self.held.map(|(k, c)| c.id(k))
    }

    pub(crate) fn take_moves(&mut self) -> Vec<(usize, Control, Move)> {
        std::mem::take(&mut self.moves)
    }

    fn position(&mut self, k: usize, c: Control) -> &mut i32 {
        match c {
            Control::Level => &mut self.level[k],
            Control::Pan => &mut self.pan[k],
        }
    }

    fn set(&mut self, k: usize, c: Control, p: i32) {
        if *self.position(k, c) != p {
            *self.position(k, c) = p;
            self.moves.push((k, c, Move::To(p)));
        }
    }
}

/// Whether machine `k` is out of ReBirth's mix (the light DIRECT): its output has a cable that
/// does not only lead to KEY INs, and the rack is on.
pub(super) fn is_direct(s: &RackSettings, k: u8) -> bool {
    s.direct()[usize::from(k)] == Route::Direct
}

/// What the light says, in words.
pub(super) fn light_tip(s: &RackSettings, k: u8) -> String {
    let m = ModuleRef::machine(k.into());
    let name = name(k);
    let Some(to) = s.patch.target(m.output(0)) else {
        return format!(
            "MASTER: {name} is in ReBirth's mix, with its effects (MASTER IN's MIX OUT).\n\
             A cable in its AUDIO OUT, on the back, takes it out of the mix, clean."
        );
    };
    let to = patch::port_name(to, false);
    if s.patch.routes()[usize::from(k)] == Route::Tap {
        let mut tip = format!(
            "MASTER: {name} is in ReBirth's mix, with its effects (MASTER IN's MIX OUT).\n\
             Its cable to {to} leads only to a KEY IN: a compressor listens to it, clean."
        );
        if !s.active {
            tip += "\nNow the rack is in bypass and does not.";
        }
        return tip;
    }
    if !s.active {
        return format!(
            "MASTER: the rack is in bypass, so {name} is in ReBirth's mix.\n\
             With POWER on it goes clean to {to}."
        );
    }
    let mut tip = format!("DIRECT: {name} is out of ReBirth's mix and goes clean to {to}.");
    if !s.patch.is_heard(m) {
        tip += "\nIts cable does not reach MASTER OUT: it is not heard.";
    }
    tip
}

/// A pan byte (0 to 127) as MIXER's PAN reads: `C`, `L 20`, `R 63`, in the engine's steps.
fn fmt_pan(v: i32) -> String {
    match v - 64 {
        0 => "C".to_string(),
        d if d < 0 => format!("L {}", -d),
        d => format!("R {d}"),
    }
}

/// The places of a plate drawn in a rectangle.
#[derive(Clone, Copy)]
struct Places {
    at: Pos2,
    /// Points a pixel of the art takes.
    k: f32,
}

impl Places {
    /// In the middle of `r`; smaller on a rack too narrow for it.
    fn new(r: Rect) -> Self {
        let k = SCALE.min(r.width() / ART.x);
        Self {
            at: r.center() - ART * k / 2.0,
            k,
        }
    }

    fn pos(&self, x: f32, y: f32) -> Pos2 {
        self.at + vec2(x, y) * self.k
    }

    fn around(&self, x: f32, y: f32, size: Vec2) -> Rect {
        Rect::from_center_size(self.pos(x, y), size * self.k)
    }

    /// The x of the fader's cap at position `p`.
    fn cap_x(p: i32) -> f32 {
        FADER_X[0] + (FADER_X[1] - FADER_X[0]) * p as f32 / FADER_MAX as f32
    }
}

/// The front of machine `k`. It changes no setting of the rack.
pub(super) fn machine_unit(ui: &mut Ui, rack: &mut MasterRack, k: u8) -> bool {
    let i = usize::from(k);
    let look = &LOOKS[i];
    // the least height `rack_ui` asks for, taken by this plate only
    let min_h = ui
        .data_mut(|d| d.remove_temp::<f32>(min_height_id()))
        .unwrap_or(0.0);
    let h = min_h.max(HEIGHT - PLATE_GAP);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    ui.add_space(PLATE_GAP);
    face(ui, look, r);
    for (n, c) in [
        r.left_top() + vec2(8.0, 8.0),
        r.right_top() + vec2(-8.0, 8.0),
        r.left_bottom() + vec2(8.0, -8.0),
        r.right_bottom() + vec2(-8.0, -8.0),
    ]
    .into_iter()
    .enumerate()
    {
        let id = widget_id(ui, ("master_rack_screw", look.name, n));
        screw(ui, c, id, ScrewHead::Phillips);
    }
    let places = Places::new(r);
    paint_part(
        ui,
        look.plate,
        Rect::from_min_size(places.at, PRINT * places.k),
    );
    light(ui, &rack.settings, k, &places);
    level(ui, &mut rack.machines, i, &places);
    pan(ui, &mut rack.machines, i, &places);
    meter(ui, rack.machines.meter[i], &places);
    false
}

/// The plate: its face cut to `r`, a light edge at the top left and a dark one at the bottom
/// right, as the panel's sections have.
fn face(ui: &Ui, look: &Look, r: Rect) {
    let grain = art::GrainTransform::None;
    let p = ui.painter();
    p.add(part_plate(ui, look.face, SCALE, r, grain, look.ground));
    let light = Stroke::new(1.0, Color32::from_white_alpha(70));
    let dark = Stroke::new(1.0, Color32::from_black_alpha(120));
    let i = r.shrink(1.5);
    p.line_segment([i.left_bottom(), i.left_top()], light);
    p.line_segment([i.left_top(), i.right_top()], light);
    p.line_segment([i.right_top(), i.right_bottom()], dark);
    p.line_segment([i.right_bottom(), i.left_bottom()], dark);
    p.rect_stroke(
        r,
        1.0,
        Stroke::new(1.0, Color32::from_rgb(0x14, 0x18, 0x1b)),
        StrokeKind::Inside,
    );
}

/// The id of the MASTER / DIRECT light of machine `k`.
pub(super) fn light_id(k: usize) -> egui::Id {
    egui::Id::unique(("master_rack_machine_light", k))
}

fn light(ui: &Ui, s: &RackSettings, k: u8, places: &Places) {
    let direct = usize::from(is_direct(s, k));
    let name = ["rack_light_master", "rack_light_direct"][direct];
    paint_part(
        ui,
        name,
        places.around(LIGHT_X, LIGHT_Y[direct], Vec2::splat(4.0)),
    );
    let area = Rect::from_min_max(places.pos(80.0, 10.0), places.pos(130.0, 39.0));
    ui.interact(area, light_id(k.into()), Sense::hover())
        .on_hover_text(light_tip(s, k));
}

/// The id of a control of machine `k`.
pub(super) fn control_id(k: usize, c: Control) -> egui::Id {
    egui::Id::unique(("master_rack_machine", k, c))
}

/// A drag that is going on: whether the button was down, and where the control and the pointer
/// were when it went down (as the panel's `Gesture`).
#[derive(Clone, Copy, Default)]
struct Grab {
    down: bool,
    p0: i32,
    from: Pos2,
    fine: bool,
}

/// The gestures both controls share with the panel's (`App::knob`, `App::fader`): `press` is
/// the position the control takes when the button goes down on it at a point, `drag` the one
/// it has with the pointer moved.
fn control(
    ui: &Ui,
    s: &mut MachineStrips,
    (k, c): (usize, Control),
    r: Rect,
    press: impl Fn(i32, Pos2) -> i32,
    drag: impl Fn(&Grab, Pos2) -> i32,
) -> Response {
    let id = control_id(k, c);
    let resp = ui.interact(r, id, Sense::click_and_drag());
    let mut g: Grab = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let primary = PointerButton::Primary;
    let down = resp.is_pointer_button_down_on()
        && ui.input(|i| i.pointer.button_down(primary) || i.pointer.button_pressed(primary));
    if down {
        s.held = Some((k, c));
        if let Some(at) = resp.interact_pointer_pos() {
            if !g.down {
                let p = press(*s.position(k, c), at);
                s.set(k, c, p);
                g = Grab {
                    down,
                    p0: p,
                    from: at,
                    fine: ui.input(|i| i.modifiers.shift),
                };
            }
            s.set(k, c, drag(&g, at));
        }
    }
    g.down = down;
    ui.data_mut(|d| d.insert_temp(id, g));
    if resp.secondary_clicked()
        || (resp.hovered() && ui.input(|i| i.pointer.button_pressed(PointerButton::Middle)))
    {
        s.moves.push((k, c, Move::Gesture(resp.clone())));
    }
    resp
}

fn level(ui: &Ui, s: &mut MachineStrips, k: usize, places: &Places) {
    let (x0, x1) = (places.pos(FADER_X[0], 0.0).x, places.pos(FADER_X[1], 0.0).x);
    let travel = x1 - x0;
    let reach = CAP.x / 2.0 * places.k;
    let track = Rect::from_min_max(
        places.pos(FADER_X[0] - CAP.x / 2.0, ROW_Y - CAP.y / 2.0),
        places.pos(FADER_X[1] + CAP.x / 2.0, ROW_Y + CAP.y / 2.0),
    );
    let steps = |d: f32| (d / travel * FADER_MAX as f32).round() as i32;
    let resp = control(
        ui,
        s,
        (k, Control::Level),
        track,
        // on the cap it stays; elsewhere on the track the cap jumps to the pointer
        |p, at| {
            if (at.x - places.pos(Places::cap_x(p), 0.0).x).abs() <= reach {
                p
            } else {
                steps(at.x - x0).clamp(0, FADER_MAX)
            }
        },
        |g, at| (g.p0 + steps(at.x - g.from.x)).clamp(0, FADER_MAX),
    );
    let p = s.level[k];
    let cap = places.around(Places::cap_x(p), ROW_Y, CAP);
    paint_part(ui, "rack_fader_cap", cap);
    if lit(ui, &resp) {
        let ring = Stroke::new(1.5, LOOKS[k].accent);
        ui.painter()
            .rect_stroke(cap.expand(1.5), 3.0, ring, StrokeKind::Outside);
    }
    if s.automated[k][0] {
        mark_automated(ui, track);
    }
    let v = behavior::fader_send(p);
    value(
        ui,
        k,
        places.pos(LEVEL_TEXT_X, ROW_Y),
        places.k,
        v.to_string(),
    );
    resp.on_hover_cursor(CursorIcon::ResizeHorizontal)
        .on_hover_text(format!("{} LEVEL: {v}\n{TIP}", LOOKS[k].name));
}

const TIP: &str = "ReBirth's own, as on the panel's mixer: its automation moves it too.";

fn pan(ui: &Ui, s: &mut MachineStrips, k: usize, places: &Places) {
    let ([name, body, pointer], size) = LOOKS[k].knob;
    let design = art::knob_design(name);
    let r = places.around(KNOB_X, ROW_Y, vec2(design.w, design.h) * size);
    let span = behavior::knob_span(&Control::Pan.id(k)) * places.k;
    let resp = control(
        ui,
        s,
        (k, Control::Pan),
        r,
        |p, _| p,
        |g, at| behavior::knob_drag(g.p0, g.from.y, at.y, span, g.fine),
    );
    if resp.double_clicked() {
        s.moves.push((k, Control::Pan, Move::Default));
    }
    let p = s.pan[k];
    let angle = behavior::knob_angle(p).to_radians();
    let pivot = vec2(design.cx / design.w, design.cy / design.h);
    // the default panel's knob, whatever its skin
    for (layer, turn) in [(body, None), (pointer, Some((angle, pivot)))] {
        if let Some(part) = art::classic_part(layer) {
            paint_art(ui, part, r, turn, Color32::WHITE);
        }
    }
    if lit(ui, &resp) {
        let ring = Stroke::new(1.5, LOOKS[k].accent);
        ui.painter()
            .circle_stroke(r.center(), 10.6 * places.k, ring);
    }
    if s.automated[k][1] {
        mark_automated(ui, places.around(KNOB_X, ROW_Y, DIAL));
    }
    let v = fmt_pan(behavior::knob_send(p));
    value(ui, k, places.pos(PAN_TEXT_X, ROW_Y), places.k, v.clone());
    resp.on_hover_cursor(CursorIcon::ResizeVertical)
        .on_hover_text(format!(
            "{} PAN: {v}\n{TIP}\nShift: fine. Double click: reset.",
            LOOKS[k].name
        ));
}

/// The panel's green frame, with a dark line inside it: the green alone is weak on the silver
/// plates and the pale one.
fn mark_automated(ui: &Ui, r: Rect) {
    let dark = Stroke::new(1.5, Color32::from_black_alpha(200));
    ui.painter()
        .rect_stroke(r.expand(1.5), 2.0, dark, StrokeKind::Inside);
    automated_frame(ui, r);
}

/// Whether the control is marked: under the pointer or in the hand.
fn lit(ui: &Ui, resp: &Response) -> bool {
    resp.hovered() || (resp.is_pointer_button_down_on() && ui.is_enabled())
}

fn value(ui: &Ui, k: usize, at: Pos2, scale: f32, text: String) {
    let font = FontId::monospace(7.2 * scale);
    ui.painter()
        .text(at, Align2::CENTER_CENTER, text, font, LOOKS[k].ink);
}

/// The lights of the meter.
const SEGMENTS: usize = 28;

/// The machine's meter in ReBirth's mixer, after its effects, whether it is in the mix or out.
fn meter(ui: &Ui, byte: u8, places: &Places) {
    let [x, y, w, h] = METER;
    let on = (usize::from(byte) * SEGMENTS).div_ceil(127).min(SEGMENTS);
    let step = w / SEGMENTS as f32;
    let p = ui.painter();
    for n in 0..SEGMENTS {
        let color = match n * 10 / SEGMENTS {
            0..=6 => GREEN,
            7..=8 => YELLOW,
            _ => RED,
        };
        let color = if n < on {
            color
        } else {
            color.lerp_to_gamma(Color32::BLACK, 0.82)
        };
        let at = places.pos(x + step * n as f32 + 0.4, y);
        let seg = Rect::from_min_size(at, vec2(step - 0.8, h) * places.k);
        p.rect_filled(seg, 0.0, color);
    }
}

/// The mark by a machine's name on the back: a piece of its face with its accent under it,
/// left of the name's rectangle.
pub(super) fn back_mark(p: &egui::Painter, k: u8, name: Rect) {
    let look = &LOOKS[usize::from(k)];
    swatch(p, look.ground, look.accent, name);
}

/// A piece of a module's own face (`ground`) with its `accent` under it, left of the name's
/// rectangle on the back.
pub(super) fn swatch(p: &egui::Painter, ground: Color32, accent: Color32, name: Rect) {
    let r = Rect::from_min_size(
        pos2(name.left() - 24.0, name.center().y - 5.0),
        vec2(16.0, 10.0),
    );
    p.rect_filled(r, 1.5, ground);
    let band = Rect::from_min_max(pos2(r.left(), r.bottom() - 3.5), r.max);
    p.rect_filled(band, 1.0, accent);
    p.rect_stroke(
        r,
        1.5,
        Stroke::new(1.0, Color32::from_gray(0x60)),
        StrokeKind::Outside,
    );
}

/// The plates of the machines, in their order.
pub(super) fn plates() -> impl Iterator<Item = Plate> {
    (0..MACHINES as u8).map(Plate::Machine)
}

#[cfg(test)]
#[path = "machine_test.rs"]
mod tests;
