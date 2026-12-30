//! The back of the Master Rack (Tab, or the FLIP RACK button), after the back of a hardware
//! rack: each unit's rear plate at the height of its front, with vents (the EQ and ORB-Vinyl a
//! fan each, the bitcrusher a grille over its F38-BCSH chip, ORB-Rotary its two glowing preamp
//! tubes beside a perforated grille), a serial sticker, a BYPASS light and its audio
//! jacks, and the patch cables that carry the signal from unit to unit. The plates and the
//! cables are the patch's (`plate.rs`, `RackPatch::cables`): ReBirth's mix into MASTER IN, the
//! modules as they are cabled, and MASTER OUT back to the audio output and to the meters. The
//! patch's audio cables are patched by hand like the CV cables (`patch.rs`, task-208); the
//! fixed ones are not. The cables hang on a curve that sags with their length and sway a
//! little. Every movable module has two small arrows to move it up or down (`arrows.rs`).
//!
//! A right click on a cable opens its menu: the eight colors, Automatic and Disconnect
//! (task-260). The cable under the pointer, the one drawn on top where they cross, is lit.
//!
//! Under the audio part each plate has its CV INPUT strip (MASTER IN has its one input in the
//! audio part), and ORB-LFO2000's plate its CV
//! outputs; the CV cables between them are patched by hand (`patch.rs`, task-196). The plates
//! follow the TEXTURE switch (shaded darker than the front) and grow where the strip needs it,
//! with the front's units growing to the same height.

use eframe::egui::epaint::CubicBezierShape;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, Ui, vec2};
use orb_engine::master_rack::{
    CLASSCOMP_KEY_IN, MASTER_IN_KEY808, MASTER_IN_KEY909, MASTER_IN_MIX, ModuleKind, ModuleRef,
    RackPatch, SPLITTER_OUT_A, SPLITTER_OUT_B,
};

use super::arrows;
use super::patch::Jack;
use super::plate::name_in;
use super::plate::{Plate, plates};
use super::{
    AMBER, BG, CREAM, LABEL, MasterRack, OFF_LED, PLATE_EDGE, PLATE_GAP, PLATE_LIGHT, WELL, patch,
    screw, screw_head,
};
use crate::about::RACK_DOCS_URL;
use crate::rack_file::{Cable, CableShade, FixedCable};
use crate::settings::RackTexture;

/// The rear plate's color: darker than the front's.
const BACK_PLATE: Color32 = Color32::from_rgb(0x1c, 0x1d, 0x20);
const STICKER: Color32 = Color32::from_rgb(0xd8, 0xd2, 0xc0);
const STICKER_INK: Color32 = Color32::from_rgb(0x30, 0x2c, 0x26);

/// An audio port of a plate, by its number: the patch's ports on a module, MASTER IN's outputs
/// and MASTER OUT's input; the fixed cables' own ports on the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Port {
    In(u8),
    Out(u8),
}

/// A stereo pair of jacks on a plate's back: its port, its label and where its middle is, as a
/// fraction of the plate's width.
#[derive(Clone, Copy)]
struct Group {
    port: Port,
    label: &'static str,
    x: f32,
}

const fn out(port: u8, label: &'static str, x: f32) -> Group {
    let port = Port::Out(port);
    Group { port, label, x }
}

const fn inp(port: u8, label: &'static str, x: f32) -> Group {
    let port = Port::In(port);
    Group { port, label, x }
}

/// The column of the audio inputs, at the left: the fans and windows end short of it.
pub(super) const IN_X: f32 = 0.30;
/// The column of the audio outputs, at the right: short of the longest names.
const OUT_X: f32 = 0.68;
/// Between the outputs of a plate that has several (the last is on [`OUT_X`]), and between its
/// inputs (the first is on [`IN_X`]).
const OUT_STEP: f32 = 0.12;
const IN_STEP: f32 = 0.09;

/// MASTER OUT's fixed outputs: the audio output and the meters.
const TO_OUTPUT: u8 = 0;
const TO_METERS: u8 = 1;

/// The jack groups of a plate: on every unit the inputs at the left and the outputs at the
/// right. The top plate is the rack's own end: what comes in at the left, what leaves at the
/// right.
fn groups(plate: Plate) -> &'static [Group] {
    const HEADER: [Group; 2] = [
        out(0, "FROM REBIRTH MIXER", 0.24),
        inp(0, "TO AUDIO OUTPUT", 0.76),
    ];
    const METERS: [Group; 1] = [inp(0, "METER INPUT", IN_X)];
    const MASTER_IN: [Group; 4] = [
        inp(0, "AUDIO IN", IN_X),
        out(MASTER_IN_MIX, "MIX OUT", OUT_X - 2.0 * OUT_STEP),
        out(MASTER_IN_KEY808, "808 KEY OUT", OUT_X - OUT_STEP),
        out(MASTER_IN_KEY909, "909 KEY OUT", OUT_X),
    ];
    const MASTER_OUT: [Group; 3] = [
        inp(0, "AUDIO IN", IN_X),
        out(TO_OUTPUT, "AUDIO OUT", OUT_X - OUT_STEP),
        out(TO_METERS, "METER OUT", OUT_X),
    ];
    const MACHINE: [Group; 1] = [out(0, "AUDIO OUT", OUT_X)];
    const PROCESSOR: [Group; 2] = [inp(0, "AUDIO IN", IN_X), out(0, "AUDIO OUT", OUT_X)];
    const CLASSCOMP: [Group; 3] = [
        inp(0, "AUDIO IN", IN_X),
        inp(CLASSCOMP_KEY_IN, "KEY IN", IN_X + IN_STEP),
        out(0, "AUDIO OUT", OUT_X),
    ];
    const SPLITTER: [Group; 3] = [
        inp(0, "AUDIO IN", IN_X),
        out(SPLITTER_OUT_A, "OUT A", OUT_X - OUT_STEP),
        out(SPLITTER_OUT_B, "OUT B", OUT_X),
    ];
    const MIXER: [Group; 5] = [
        inp(0, "IN 1", IN_X),
        inp(1, "IN 2", IN_X + IN_STEP),
        inp(2, "IN 3", IN_X + 2.0 * IN_STEP),
        inp(3, "IN 4", IN_X + 3.0 * IN_STEP),
        out(0, "AUDIO OUT", OUT_X),
    ];
    match plate {
        Plate::Header => &HEADER,
        Plate::Meters => &METERS,
        Plate::MasterIn => &MASTER_IN,
        Plate::Machine(_) => &MACHINE,
        Plate::MasterOut => &MASTER_OUT,
        Plate::Module(m) => match m.kind {
            // ORB-LFO2000 has no audio: its plate has CV outputs instead (`patch`)
            ModuleKind::Lfo => &[],
            ModuleKind::ClassComp => &CLASSCOMP,
            ModuleKind::Splitter => &SPLITTER,
            ModuleKind::Mixer => &MIXER,
            _ => &PROCESSOR,
        },
    }
}

/// The jack of the patch at port `port` of `plate`, if it is patched by hand: MASTER IN's
/// outputs, MASTER OUT's input and every port of a module. The fixed cables' ports (the
/// header's, the meters', MASTER IN's input from ReBirth, MASTER OUT's outputs) are not.
fn patch_jack(plate: Plate, port: Port) -> Option<Jack> {
    let m = match plate {
        Plate::MasterIn => ModuleRef::MASTER_IN,
        Plate::Machine(k) => ModuleRef::machine(k.into()),
        Plate::MasterOut => ModuleRef::MASTER_OUT,
        Plate::Module(m) => m,
        Plate::Header | Plate::Meters => return None,
    };
    match port {
        Port::Out(p) if (p as usize) < m.kind.outputs() => Some(Jack::AudioOut(m.output(p))),
        Port::In(p) if (p as usize) < m.kind.inputs() => Some(Jack::AudioIn(m.input(p))),
        _ => None,
    }
}

/// The patch's audio jacks on the drawn `plates`: each port's L (`side` 0) and R (1) jack.
fn audio_jacks(plates: &[(Plate, Rect)]) -> Vec<(Jack, Pos2, u8)> {
    let mut v = Vec::new();
    for &(plate, _) in plates {
        for gr in groups(plate) {
            let Some(jack) = patch_jack(plate, gr.port) else {
                continue;
            };
            for side in 0..2u8 {
                if let Some(c) = jack_pos(plates, (plate, gr.port), side as usize) {
                    v.push((jack, c, side));
                }
            }
        }
    }
    v
}

/// An audio cable: the ports it joins, its automatic color, and which cable it is.
#[derive(Clone, Copy, Debug)]
struct Wire {
    from: (Plate, Port),
    to: (Plate, Port),
    color: Color32,
    cable: Cable,
}

/// One drawn lead: an audio cable has two (L and R), a CV cable one.
#[derive(Clone, Copy, Debug)]
pub(super) struct Lead {
    pub cable: Cable,
    pub a: Pos2,
    pub b: Pos2,
    pub color: Color32,
    pub swing: Swing,
    /// The `(scale, line)` of [`cable`].
    pub size: (f32, f32),
}

/// The color of the L lead (`side` 0) or the R lead (1, a little darker) of an audio cable of
/// `color`.
pub(super) fn lead_shade(color: Color32, side: usize) -> Color32 {
    if side == 0 {
        color
    } else {
        color.gamma_multiply(0.8)
    }
}

/// The color of an audio cable out of module `m` (MASTER IN included), its L lead (`side` 0)
/// or its R lead (1, a little darker).
pub(super) fn audio_color(m: ModuleRef, side: usize) -> Color32 {
    let c = WIRE_COLORS[plate_of(m).number() % WIRE_COLORS.len()];
    lead_shade(c, side)
}

/// The colors of the patch's audio cables, by the number of the plate they leave.
const WIRE_COLORS: [Color32; 9] = [
    Color32::from_rgb(0xd8, 0x3a, 0x32),
    Color32::from_rgb(0x3c, 0xa8, 0x4c),
    Color32::from_rgb(0xe8, 0xb4, 0x2c),
    Color32::from_rgb(0x34, 0x7c, 0xd8),
    Color32::from_rgb(0xd0, 0xd0, 0xd0),
    Color32::from_rgb(0xb8, 0x5c, 0x2c),
    Color32::from_rgb(0xe0, 0x74, 0x2a),
    Color32::from_rgb(0xd4, 0xb0, 0x48),
    Color32::from_rgb(0x9c, 0x5c, 0xd0),
];

/// The plate of a node of the patch.
fn plate_of(m: ModuleRef) -> Plate {
    match m.kind {
        ModuleKind::MasterIn => Plate::MasterIn,
        ModuleKind::Machine => Plate::Machine(m.inst),
        ModuleKind::MasterOut => Plate::MasterOut,
        _ => Plate::Module(m),
    }
}

/// The audio cables of the back: ReBirth's mix into MASTER IN, the patch's, and MASTER OUT to
/// the audio output and to the meters.
fn wires(patch: &RackPatch) -> Vec<Wire> {
    let red = WIRE_COLORS[0];
    let teal = Color32::from_rgb(0x2c, 0xb8, 0xb8);
    let fixed = |from, to, color, which| Wire {
        from,
        to,
        color,
        cable: Cable::Fixed(which),
    };
    let (o, i) = (Port::Out, Port::In);
    let mut v = vec![
        fixed(
            (Plate::Header, o(0)),
            (Plate::MasterIn, i(0)),
            red,
            FixedCable::ReBirth,
        ),
        fixed(
            (Plate::MasterOut, o(TO_OUTPUT)),
            (Plate::Header, i(0)),
            red,
            FixedCable::Output,
        ),
        fixed(
            (Plate::MasterOut, o(TO_METERS)),
            (Plate::Meters, i(0)),
            teal,
            FixedCable::Meters,
        ),
    ];
    v.extend(patch.cables().map(|(from, to)| Wire {
        from: (plate_of(from.module), o(from.port)),
        to: (plate_of(to.module), i(to.port)),
        color: audio_color(from.module, 0),
        cable: Cable::Audio(from, to),
    }));
    v
}

/// The distance between a pair's L and R jacks.
pub(super) const PAIR: f32 = 30.0;
/// The radius of an audio jack's nut.
pub(super) const AUDIO_JACK_R: f32 = 8.0;

/// Whether `plate` is bypassed (its BYPASS light): the whole rack in bypass, or the module off.
fn bypassed(rack: &MasterRack, plate: Plate) -> bool {
    let m = match plate {
        Plate::Meters => return false,
        Plate::Header | Plate::MasterIn | Plate::Machine(_) | Plate::MasterOut => {
            return !rack.settings.active;
        }
        Plate::Module(m) => m,
    };
    if m.kind == ModuleKind::Ext {
        // no bank: its number is a slot
        return !rack.settings.active;
    }
    let s = rack.settings.bank(m);
    let on = match m.kind {
        ModuleKind::Lfo => return false,
        // ACTIVE alone: SUB CLEAN, its input stage, keeps its own switch and filters with
        // ACTIVE off too, but the fan and the light do not show it (task-266)
        ModuleKind::Eq => s.eq.enabled,
        ModuleKind::Stereo => s.stereo.enabled,
        ModuleKind::Vinyl => s.vinyl.enabled,
        ModuleKind::Bitcrush => s.bitcrush.enabled,
        ModuleKind::Rotary => s.rotary.enabled,
        ModuleKind::Saturation => s.saturation.enabled,
        ModuleKind::Compressor => s.compressor.enabled,
        ModuleKind::ClassComp => s.classcomp.enabled,
        ModuleKind::Limiter => s.limiter.enabled,
        // no switch: always in the path
        _ => true,
    };
    !rack.settings.active || !on
}

/// The height of rear plate `plate` `width` wide, after its front `front` high (its height plus
/// the gap under it): the front's, or more if its CV strip needs it (the front grows to the
/// same, see `rack_ui`).
pub(super) fn plate_height(plate: Plate, front: f32, width: f32) -> f32 {
    (front - PLATE_GAP)
        .max(60.0)
        .max(patch::needed_height(plate, width))
}

/// Draws the back of the rack in place of its units. Returns whether a setting changed (a CV
/// cable or a trim: the app sends it to the player).
pub fn back_ui(ui: &mut Ui, rack: &mut MasterRack) -> bool {
    let mut drawn = Vec::new();
    let width = ui.available_width();
    // under every jack, knob, arrow and button, which win over a cable: the cables' own clicks
    let under = ui.interact(ui.clip_rect(), cables_id(), Sense::click());
    for plate in plates(&rack.settings.patch) {
        let h = plate_height(plate, rack.plate_height(plate), width);
        let (r, _) = ui.allocate_exact_size(vec2(width, h), Sense::hover());
        let name = match plate {
            Plate::Module(m) if m.kind == ModuleKind::Ext => {
                name_in(&rack.settings.patch, rack.third_party(), m)
            }
            _ => plate.back_name(),
        };
        rear_plate(ui, plate, &name, r, bypassed(rack, plate), rack.texture);
        if plate == Plate::Header {
            if flip_button(ui, r) {
                rack.flip();
            }
            docs_button(ui, r);
        }
        drawn.push((plate, r));
        ui.add_space(PLATE_GAP);
    }
    let plates = drawn.clone();
    rack.plates = drawn;
    let mut changed = patch::jacks_ui(ui, rack, &plates, &audio_jacks(&plates));
    // the patch's cable whose end is in the hand is drawn by `patch` following the pointer
    let held = rack
        .cv
        .grab
        .filter(|g| g.fixed.is_audio())
        .and_then(|g| g.moving);
    let is_held = |w: &Wire| match (w.cable, held) {
        (Cable::Audio(from, _), Some(Jack::AudioOut(p))) => from == p,
        (Cable::Audio(_, to), Some(Jack::AudioIn(p))) => to == p,
        _ => false,
    };
    let now = ui.input(|i| i.time);
    let t = now as f32;
    // the time since the rack was turned around (none yet: the turn starts this frame)
    let age = rack.flip_start.map_or(0.0, |s| (now - s).max(0.0)) as f32;
    let anim = rack.cable_anim;
    let swing = |phase: f32| {
        if anim {
            cable_swing(age, t, phase)
        } else {
            Swing::default()
        }
    };
    // the cable the module in the hand would open (task-259)
    let opening = rack
        .opening_cable(ui.ctx())
        .map(|(from, to)| Cable::Audio(from, to));
    let mut leads = Vec::new();
    for (k, w) in wires(&rack.settings.patch).iter().enumerate() {
        if is_held(w) {
            continue;
        }
        let color = rack.cv.chosen.get(w.cable).map_or(w.color, |c| c.color32());
        for side in 0..2 {
            let a = jack_pos(&plates, w.from, side);
            let b = jack_pos(&plates, w.to, side);
            let (Some(a), Some(b)) = (a, b) else {
                continue;
            };
            let phase = k as f32 * 1.3 + side as f32 * 0.4;
            leads.push(Lead {
                cable: w.cable,
                a,
                b,
                color: lead_shade(color, side),
                swing: swing(phase),
                size: (1.0, 1.0),
            });
        }
    }
    // the CV cables over the audio ones, each a little out of step with the others
    leads.extend(patch::cv_leads(rack, |slot| swing(0.7 + slot as f32 * 1.1)));
    let lit = cable_menu(ui, rack, &under, &plates, &leads, &mut changed);
    let mut marked = Vec::new();
    for l in &leads {
        let color = if lit == Some(l.cable) {
            l.color.lerp_to_gamma(Color32::WHITE, LIT_CABLE)
        } else {
            l.color
        };
        cable(ui, l.a, l.b, color, l.swing, l.size);
        if opening == Some(l.cable) {
            marked.push((l.a, l.b, color, l.swing));
        }
    }
    rack.cv.leads = leads;
    changed |= patch::hand_cable_ui(ui, rack);
    // over every cable: both glows first, so that neither lead's covers the other
    for &(a, b, _, s) in &marked {
        glow(ui, a, b, s);
    }
    for (a, b, shade, s) in marked {
        cable(ui, a, b, shade, s, (1.0, 1.0));
    }
    // over the cables, so that one crossing a plate hides no arrow
    changed |= arrows::arrows_ui(ui, rack, &plates);
    ui.ctx().request_repaint();
    changed
}

/// The id of the widget under the whole back that takes the clicks on cables.
pub(super) fn cables_id() -> egui::Id {
    egui::Id::unique("master_rack_cables")
}

/// How much the cable under the pointer is turned toward white.
const LIT_CABLE: f32 = 0.35;
/// How far from a cable's edge, in screen points, a click still takes it.
const CABLE_REACH: f32 = 4.0;

/// The distance from `p` to the curve of `lead`.
pub(super) fn lead_distance(lead: &Lead, p: Pos2) -> f32 {
    const STEPS: usize = 64;
    let curve = CubicBezierShape::from_points_stroke(
        cable_path(lead.a, lead.b, lead.swing),
        false,
        Color32::TRANSPARENT,
        Stroke::NONE,
    );
    let mut a = curve.sample(0.0);
    let mut best = f32::INFINITY;
    for k in 1..=STEPS {
        let b = curve.sample(k as f32 / STEPS as f32);
        let ab = b - a;
        let t = ((p - a).dot(ab) / ab.length_sq().max(1e-6)).clamp(0.0, 1.0);
        best = best.min(p.distance(a + ab * t));
        a = b;
    }
    best
}

/// The cable a click at `p` takes: the topmost of the `leads` (bottom to top) whose line is
/// there, else the topmost within `reach` of its edge.
pub(super) fn cable_under(leads: &[Lead], p: Pos2, reach: f32) -> Option<Cable> {
    // half the line's width, at [`cable`]'s 6.5 points for an audio cable
    let within = |extra: f32| {
        leads
            .iter()
            .rev()
            .find(|l| lead_distance(l, p) <= 3.25 * l.size.1 + extra)
            .map(|l| l.cable)
    };
    within(0.0).or_else(|| within(reach))
}

/// The right click's menu of the cables. Returns the cable to light: the one the menu is for,
/// else the one a click would take. `changed` is set when Disconnect pulls a cable out; a color
/// is not one: the player gets nothing (the app sees the edit, `RackMark`).
fn cable_menu(
    ui: &Ui,
    rack: &mut MasterRack,
    under: &egui::Response,
    plates: &[(Plate, Rect)],
    leads: &[Lead],
    changed: &mut bool,
) -> Option<Cable> {
    let zoom = ui
        .ctx()
        .layer_transform_to_global(ui.layer_id())
        .map_or(1.0, |t| t.scaling);
    let free = rack.cv.grab.is_none() && !rack.column.holds();
    let at = |p: Option<Pos2>| {
        let p = p.filter(|&p| free && !arrows::covers(plates, p))?;
        cable_under(leads, p, CABLE_REACH / zoom)
    };
    let mut open = None;
    if under.secondary_clicked() {
        rack.cv.menu = at(under.interact_pointer_pos());
        open = Some(egui::SetOpenCommand::Bool(rack.cv.menu.is_some()));
    } else if under.clicked() {
        open = Some(egui::SetOpenCommand::Bool(false));
    }
    // a cable that is gone has no menu
    rack.cv.menu = rack.cv.menu.filter(|c| c.plugged(&rack.settings));
    let target = rack.cv.menu;
    if target.is_none() {
        open = Some(egui::SetOpenCommand::Bool(false));
    }
    let shown = egui::Popup::menu(under)
        .open_memory(open)
        .at_pointer_fixed()
        .show(|ui| {
            let Some(cable) = target else { return };
            if let Some(color) = patch::color_menu(ui, rack.cv.chosen.get(cable)) {
                // whether it changed is not `changed`: a color sends the player nothing, and
                // `RackMark` sees the edit
                rack.cv.chosen.set(cable, color);
            }
            ui.separator();
            let jack = match cable {
                Cable::Audio(_, to) => Some(Jack::AudioIn(to)),
                Cable::Cv(_, to) => Some(Jack::In(to)),
                Cable::Fixed(_) => None,
            };
            let button = egui::Button::new("Disconnect");
            if ui.add_enabled(jack.is_some(), button).clicked()
                && let Some(jack) = jack
            {
                *changed |= rack.cv.disconnect(&mut rack.settings, jack);
                ui.close();
            }
        });
    if shown.is_some() {
        return target;
    }
    at(under.hovered().then(|| patch::pointer(ui)).flatten())
}

/// How far a cable's middle is pushed from its rest: down (`sag`) and sideways (`side`), in
/// points.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub(super) struct Swing {
    sag: f32,
    side: f32,
}

/// The swing of a cable `age` seconds after the rack was turned around, at the time `t`: the
/// turn throws the cables, which swing out and settle in a damped oscillation of about 2 s
/// (each cable a little out of step, by `phase`), then keep a slight sway.
fn cable_swing(age: f32, t: f32, phase: f32) -> Swing {
    let sway = Swing {
        sag: 3.0 * (t * 1.1 + phase).sin(),
        side: 2.0 * (t * 0.7 + phase).sin(),
    };
    // settled (also the rack never turned: `age` infinite, whose cosine is no number)
    if age.is_nan() || age >= 8.0 {
        return sway;
    }
    let decay = (-age * 2.2).exp();
    let w = 7.5 + phase * 0.35;
    Swing {
        sag: sway.sag + 70.0 * decay * (age * w + phase * 0.2).cos(),
        side: sway.side + 45.0 * decay * (age * w * 0.8 + phase).sin(),
    }
}

/// The size of the header plate's FLIP TO FRONT button, in its middle.
const FLIP_SIZE: egui::Vec2 = vec2(150.0, 22.0);
/// The size of the DOCUMENTATION button, and its gap from FLIP TO FRONT: it must end short of
/// the TO AUDIO OUTPUT label.
const DOCS_SIZE: egui::Vec2 = vec2(100.0, 22.0);
const DOCS_GAP: f32 = 6.0;
/// How far under the header plate's top the middle of its buttons is.
const BUTTON_Y: f32 = 22.0;

/// Where FLIP TO FRONT is on the header plate drawn in `plate`.
fn flip_rect(plate: Rect) -> Rect {
    let at = egui::pos2(plate.center().x, plate.top() + BUTTON_Y);
    Rect::from_center_size(at, FLIP_SIZE)
}

/// Where DOCUMENTATION is: at the right of FLIP TO FRONT.
fn docs_rect(plate: Rect) -> Rect {
    let at = flip_rect(plate).right_top() + vec2(DOCS_GAP, 0.0);
    Rect::from_min_size(at, DOCS_SIZE)
}

/// The id of the DOCUMENTATION button.
fn docs_id() -> egui::Id {
    egui::Id::unique("master_rack_docs")
}

/// The header plate's FLIP TO FRONT button. True when clicked.
fn flip_button(ui: &Ui, plate: Rect) -> bool {
    let id = egui::Id::unique("master_rack_flip_front");
    plate_button(ui, flip_rect(plate), id, "FLIP TO FRONT")
        .on_hover_text("Turn the rack back to its front (Tab)")
        .clicked()
}

/// The header plate's DOCUMENTATION button: a click, and nothing else, opens the rack's page
/// in a new tab of the browser.
fn docs_button(ui: &Ui, plate: Rect) {
    let resp = plate_button(ui, docs_rect(plate), docs_id(), "DOCUMENTATION")
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(format!(
            "Open the Master Rack's documentation in your browser:\n{RACK_DOCS_URL}"
        ));
    if resp.clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab(RACK_DOCS_URL));
    }
}

/// A button on a rear plate in `r`, drawn by hand so it takes no room in the layout (the
/// plates keep the heights of the front).
fn plate_button(ui: &Ui, r: Rect, id: egui::Id, label: &str) -> egui::Response {
    let resp = ui.interact(r, id, Sense::click());
    let fill = if resp.hovered() {
        PLATE_LIGHT
    } else {
        Color32::from_rgb(0x2c, 0x2e, 0x33)
    };
    let p = ui.painter();
    p.rect_filled(r, 3.0, fill);
    p.rect_stroke(
        r,
        3.0,
        Stroke::new(1.0, PLATE_EDGE),
        egui::StrokeKind::Inside,
    );
    p.text(
        r.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(11.0),
        CREAM,
    );
    resp
}

/// Where an audio jack is: the port `at` of a drawn plate, L (`side` 0) or R (1), in the
/// plate's part above its CV strip. `None` for a port that is on no plate drawn.
fn jack_pos(plates: &[(Plate, Rect)], at: (Plate, Port), side: usize) -> Option<Pos2> {
    let (plate, port) = at;
    let &(_, full) = plates.iter().find(|(p, _)| *p == plate)?;
    let r = patch::upper_rect(plate, full);
    let gr = groups(plate).iter().find(|g| g.port == port)?;
    let x = r.left() + r.width() * gr.x + (side as f32 - 0.5) * PAIR;
    Some(egui::pos2(x, r.center().y + 6.0))
}

/// The shade over a textured rear plate: the back stays darker than the front.
const BACK_SHADE: Color32 = Color32::from_black_alpha(130);

/// One unit's rear plate in `full`: the plate (flat, or the front's surface shaded after the
/// TEXTURE switch), its screws, and above its CV strip (drawn by `patch`) its vents, name,
/// serial sticker, BYPASS light and audio jacks.
fn rear_plate(
    ui: &mut Ui,
    plate: Plate,
    name: &str,
    full: Rect,
    bypass: bool,
    texture: RackTexture,
) {
    let kind = plate.module().map(|m| m.kind);
    let p = ui.painter().clone();
    match texture {
        RackTexture::Off => {
            p.rect_filled(full, 3.0, BACK_PLATE);
        }
        RackTexture::Grain => {
            p.add(super::grain_plate(ui, full));
            p.rect_filled(full, 3.0, BACK_SHADE);
        }
        RackTexture::Desk => {
            p.add(crate::backdrop::surface_shape(ui, full));
            p.rect_filled(full, 3.0, BACK_SHADE);
        }
    }
    p.rect_stroke(
        full,
        3.0,
        Stroke::new(1.0, PLATE_EDGE),
        egui::StrokeKind::Inside,
    );
    p.line_segment(
        [
            full.left_top() + vec2(3.0, 1.0),
            full.right_top() + vec2(-3.0, 1.0),
        ],
        Stroke::new(1.0, PLATE_LIGHT),
    );
    let r = patch::upper_rect(plate, full);
    // the vents, at the left (the back of the front's right end); the EQ and ORB-Vinyl have a
    // fan there
    if matches!(kind, Some(ModuleKind::Eq | ModuleKind::Vinyl)) {
        let s = (r.height() - 36.0).clamp(80.0, 170.0);
        let fan_rect = Rect::from_min_size(
            egui::pos2(r.left() + 30.0, r.center().y - s / 2.0),
            vec2(s, s),
        );
        let t = ui.input(|i| i.time) as f32;
        let angle = if bypass { 0.0 } else { t * 9.0 };
        fan(ui, fan_rect, angle, plate.number());
    } else if kind == Some(ModuleKind::Bitcrush) {
        // the window ends short of the AUDIO IN jacks
        let right = r.left() + r.width() * IN_X - PAIR / 2.0 - 44.0;
        let window = Rect::from_min_max(
            egui::pos2(r.left() + 26.0, r.top() + 16.0),
            egui::pos2(right.max(r.left() + 180.0), r.bottom() - 16.0),
        );
        crush_window(ui, window, !bypass);
    } else if kind == Some(ModuleKind::Rotary) {
        // the same room as the bitcrusher's window, short of the AUDIO IN jacks
        let right = r.left() + r.width() * IN_X - PAIR / 2.0 - 44.0;
        let window = Rect::from_min_max(
            egui::pos2(r.left() + 26.0, r.top() + 16.0),
            egui::pos2(right.max(r.left() + 180.0), r.bottom() - 16.0),
        );
        let t = ui.input(|i| i.time) as f32;
        tube_window(&p, window, !bypass, t);
    } else {
        let vent_x = r.left() + 28.0;
        let mut y = r.top() + 16.0;
        while y < r.bottom() - 16.0 {
            let slot = Rect::from_min_size(egui::pos2(vent_x, y), vec2(70.0, 4.0));
            p.rect_filled(slot, 2.0, WELL);
            y += 9.0;
        }
    }
    // the name and the BYPASS light, at the right (the back of the front's title)
    let printed = p.text(
        egui::pos2(r.right() - 26.0, r.top() + 12.0),
        Align2::RIGHT_TOP,
        name,
        FontId::proportional(11.0),
        LABEL,
    );
    match plate {
        Plate::Machine(k) => super::machine::back_mark(&p, k, printed),
        Plate::Module(m) if m.kind == ModuleKind::Lfo => super::lfo_skin::back_mark(&p, printed),
        _ => {}
    }
    let led = egui::pos2(r.right() - 32.0, r.top() + 34.0);
    p.circle_filled(led, 4.0, if bypass { AMBER } else { OFF_LED });
    p.text(
        led - vec2(10.0, 0.0),
        Align2::RIGHT_CENTER,
        "BYPASS",
        FontId::proportional(9.0),
        LABEL,
    );
    // the EQ's warning label (with its serial) at the bottom right, when the plate is tall
    // enough to keep it clear of the jacks; else, as on the other units, the serial sticker
    let serial = 101 + plate.number() * 37;
    let label = Rect::from_min_size(
        egui::pos2(r.right() - 26.0 - 360.0, r.bottom() - 22.0 - 66.0),
        vec2(360.0, 66.0),
    );
    if kind == Some(ModuleKind::Eq) && label.top() > r.center().y + 34.0 {
        warning_label(ui, label, serial);
    } else {
        sticker(&p, r, serial);
    }
    // the jacks
    for gr in groups(plate) {
        let cx = r.left() + r.width() * gr.x;
        let cy = r.center().y + 6.0;
        p.text(
            egui::pos2(cx, cy - 22.0),
            Align2::CENTER_BOTTOM,
            gr.label,
            FontId::proportional(9.0),
            CREAM,
        );
        let well = Rect::from_center_size(egui::pos2(cx, cy + 2.0), vec2(PAIR + 34.0, 40.0));
        p.rect_stroke(
            well,
            3.0,
            Stroke::new(1.0, PLATE_EDGE),
            egui::StrokeKind::Inside,
        );
        for (side, name) in ["L", "R"].into_iter().enumerate() {
            let c = egui::pos2(cx + (side as f32 - 0.5) * PAIR, cy);
            p.circle_filled(c, AUDIO_JACK_R, Color32::from_rgb(0x8c, 0x8e, 0x92));
            p.circle_filled(c, 6.0, Color32::from_rgb(0x2a, 0x2b, 0x2e));
            p.circle_filled(c, 3.0, Color32::BLACK);
            p.text(
                c + vec2(0.0, 12.0),
                Align2::CENTER_TOP,
                name,
                FontId::proportional(8.5),
                LABEL,
            );
        }
    }
    let head = screw_head(name);
    for (k, c) in [
        full.left_top() + vec2(8.0, 8.0),
        full.right_top() + vec2(-8.0, 8.0),
        full.left_bottom() + vec2(8.0, -8.0),
        full.right_bottom() + vec2(-8.0, -8.0),
    ]
    .into_iter()
    .enumerate()
    {
        screw(
            ui,
            c,
            egui::Id::unique(("master_rack_back_screw", plate, k)),
            head,
        );
    }
}

/// The tubes' glow: a warm, half-orange amber.
const TUBE_GLOW: Color32 = Color32::from_rgb(0xff, 0x8c, 0x2a);

/// ORB-Rotary's window in `r`: a recess with the preamp's two tubes standing in their sockets
/// (glowing a soft orange while the unit is on, with a slight flicker; dark when bypassed),
/// behind a perforated grille: the tubes and their light show through the holes.
fn tube_window(p: &egui::Painter, r: Rect, active: bool, t: f32) {
    let clip = p.with_clip_rect(r);
    clip.rect_filled(r, 4.0, Color32::from_rgb(0x0b, 0x0b, 0x0c));
    // the tubes, side by side in the middle of the recess
    let tube_w = 40.0f32.min((r.width() - 40.0) / 3.0);
    let tube_h = (r.height() - 16.0).min(130.0);
    let gap = tube_w * 0.9;
    let bottom = r.bottom() - 8.0;
    let left = r.center().x - tube_w - gap / 2.0;
    for k in 0..2 {
        let x = left + k as f32 * (tube_w + gap);
        let tube = Rect::from_min_max(
            egui::pos2(x, bottom - tube_h),
            egui::pos2(x + tube_w, bottom),
        );
        tube_shape(&clip, tube, active, t, k as f32);
    }
    // the grille over the whole window: a metal sheet with staggered round holes, drawn as a
    // ring of metal around each hole (the rings meet, so only the holes stay open)
    let metal = Color32::from_rgb(0x3a, 0x3c, 0x40);
    let step = 9.0f32;
    let hole = 3.1f32;
    // the farthest point of the sheet from a hole is step / sqrt(3) away
    let outer = step / 3f32.sqrt() + 0.6;
    let ring = Stroke::new(outer - hole, metal);
    let mid = (outer + hole) / 2.0;
    let mut row = 0;
    let mut y = r.top() + 2.0;
    while y < r.bottom() + step {
        let mut x = r.left() + 2.0 + if row % 2 == 1 { step / 2.0 } else { 0.0 };
        while x < r.right() + step {
            let c = egui::pos2(x, y);
            clip.circle_stroke(c, mid, ring);
            // the inner edge of the hole, lit from above
            clip.circle_stroke(c, hole, Stroke::new(0.8, Color32::from_black_alpha(120)));
            x += step;
        }
        y += step * 0.866;
        row += 1;
    }
    // a little of the glow spills onto the sheet in front of the tubes
    if active {
        let flicker = 0.92 + 0.08 * (t * 9.0).sin();
        for k in 0..2 {
            let c = egui::pos2(
                left + tube_w / 2.0 + k as f32 * (tube_w + gap),
                bottom - tube_h * 0.45,
            );
            for (rad, a) in [(tube_w * 1.6, 0.05), (tube_w * 0.9, 0.07)] {
                clip.circle_filled(c, rad, TUBE_GLOW.gamma_multiply(a * flicker));
            }
        }
    }
    // the frame and four rivets
    p.rect_stroke(
        r,
        4.0,
        Stroke::new(3.0, Color32::from_rgb(0x4a, 0x4c, 0x50)),
        egui::StrokeKind::Inside,
    );
    p.rect_stroke(
        r.expand(1.0),
        4.0,
        Stroke::new(1.0, Color32::from_rgb(0x0a, 0x0a, 0x0b)),
        egui::StrokeKind::Inside,
    );
    for c in [
        r.left_top() + vec2(6.0, 6.0),
        r.right_top() + vec2(-6.0, 6.0),
        r.left_bottom() + vec2(6.0, -6.0),
        r.right_bottom() + vec2(-6.0, -6.0),
    ] {
        p.circle_filled(c, 3.0, Color32::from_rgb(0xa0, 0xa2, 0xa6));
        p.circle_filled(
            c + vec2(-0.6, -0.6),
            1.2,
            Color32::from_rgb(0xd8, 0xda, 0xde),
        );
    }
}

/// One tube in `r`: the socket, the glass with its top rounded, the plate and the getter, and
/// the heater's glow. `phase` keeps the two tubes' flicker apart.
fn tube_shape(p: &egui::Painter, r: Rect, active: bool, t: f32, phase: f32) {
    let socket = Rect::from_min_max(
        egui::pos2(r.left() - 3.0, r.bottom() - 10.0),
        r.right_bottom() + vec2(3.0, 0.0),
    );
    let glass = Rect::from_min_max(r.min, egui::pos2(r.right(), socket.top()));
    let radius = egui::CornerRadius {
        nw: (r.width() / 2.0) as u8,
        ne: (r.width() / 2.0) as u8,
        sw: 2,
        se: 2,
    };
    // the glow behind and in the glass
    let flicker = 0.9 + 0.06 * (t * 11.0 + phase * 2.3).sin() + 0.04 * (t * 27.0 + phase).sin();
    let heat = glass.center() + vec2(0.0, glass.height() * 0.12);
    if active {
        for (rad, a) in [
            (r.width() * 1.3, 0.10),
            (r.width() * 0.9, 0.16),
            (r.width() * 0.55, 0.28),
        ] {
            p.circle_filled(heat, rad, TUBE_GLOW.gamma_multiply(a * flicker));
        }
    }
    p.rect_filled(glass, radius, Color32::from_white_alpha(14));
    // the plate (anode) and the getter's silver at the top
    let plate = Rect::from_center_size(
        glass.center() + vec2(0.0, glass.height() * 0.08),
        vec2(glass.width() * 0.56, glass.height() * 0.42),
    );
    p.rect_filled(plate, 1.5, Color32::from_rgb(0x4a, 0x4a, 0x4e));
    p.rect_stroke(
        plate,
        1.5,
        Stroke::new(1.0, Color32::from_rgb(0x6a, 0x6a, 0x70)),
        egui::StrokeKind::Inside,
    );
    let getter = Rect::from_min_size(
        glass.min + vec2(glass.width() * 0.2, 4.0),
        vec2(glass.width() * 0.6, glass.height() * 0.12),
    );
    p.rect_filled(getter, 4.0, Color32::from_rgb(0x58, 0x5a, 0x60));
    // the heater: a bright filament through the plate's slot
    let slot = Rect::from_center_size(
        plate.center(),
        vec2(plate.width() * 0.3, plate.height() * 0.8),
    );
    p.rect_filled(slot, 1.0, Color32::from_rgb(0x14, 0x10, 0x0c));
    if active {
        p.rect_filled(
            slot.shrink(1.0),
            1.0,
            TUBE_GLOW.gamma_multiply(0.75 * flicker),
        );
        p.line_segment(
            [
                slot.center_top() + vec2(0.0, 2.0),
                slot.center_bottom() - vec2(0.0, 2.0),
            ],
            Stroke::new(
                1.2,
                Color32::from_rgb(0xff, 0xd8, 0x9a).gamma_multiply(flicker),
            ),
        );
    }
    // the glass's edge and a highlight
    p.rect_stroke(
        glass,
        radius,
        Stroke::new(1.0, Color32::from_white_alpha(46)),
        egui::StrokeKind::Inside,
    );
    p.line_segment(
        [
            glass.left_top() + vec2(5.0, glass.width() * 0.45),
            glass.left_bottom() + vec2(5.0, -6.0),
        ],
        Stroke::new(2.0, Color32::from_white_alpha(28)),
    );
    p.rect_filled(socket, 2.0, Color32::from_rgb(0x22, 0x22, 0x24));
    p.rect_stroke(
        socket,
        2.0,
        Stroke::new(1.0, Color32::from_rgb(0x44, 0x44, 0x48)),
        egui::StrokeKind::Inside,
    );
}

/// The small serial sticker at a plate's bottom right.
fn sticker(p: &egui::Painter, r: Rect, serial: usize) {
    let s = Rect::from_min_size(
        egui::pos2(r.right() - 150.0, r.bottom() - 30.0),
        vec2(118.0, 18.0),
    );
    p.rect_filled(s, 1.5, STICKER);
    p.text(
        s.center(),
        Align2::CENTER_CENTER,
        format!("OpenRB-F38  S/N 338-{serial:04}"),
        FontId::monospace(8.0),
        STICKER_INK,
    );
}

/// A cooling fan in `r` (a square): a dark housing with a screw in each corner, the
/// blades at `angle` (radians; they turn while the unit runs), and over them a wire guard of
/// rings crossed by an X. `number` is the plate's, for the screws' ids.
fn fan(ui: &mut Ui, r: Rect, angle: f32, number: usize) {
    use std::f32::consts::TAU;
    let p = ui.painter().clone();
    let c = r.center();
    let radius = r.width() * 0.46;
    p.rect_filled(r, 6.0, Color32::from_rgb(0x15, 0x16, 0x18));
    p.rect_stroke(
        r,
        6.0,
        Stroke::new(1.0, PLATE_EDGE),
        egui::StrokeKind::Inside,
    );
    p.circle_filled(c, radius, Color32::from_rgb(0x07, 0x07, 0x08));
    // seven blades, each a curved quad from the hub to the rim
    const BLADES: usize = 7;
    let blade = Color32::from_rgb(0x24, 0x25, 0x28);
    for k in 0..BLADES {
        let a = angle + k as f32 * TAU / BLADES as f32;
        let at = |rr: f32, da: f32| c + rr * radius * vec2((a + da).cos(), (a + da).sin());
        p.add(Shape::convex_polygon(
            vec![
                at(0.24, -0.20),
                at(0.92, -0.05),
                at(0.92, 0.42),
                at(0.24, 0.22),
            ],
            blade,
            Stroke::new(1.0, Color32::from_rgb(0x30, 0x31, 0x35)),
        ));
    }
    p.circle_filled(c, radius * 0.24, Color32::from_rgb(0x1c, 0x1d, 0x20));
    // the wire guard
    let wire = Stroke::new(1.6, Color32::from_rgb(0x9a, 0x9c, 0xa0));
    for k in [1.0, 0.74, 0.5, 0.27] {
        p.circle_stroke(c, radius * k, wire);
    }
    let d = radius * std::f32::consts::FRAC_1_SQRT_2 * 1.32;
    for (a, b) in [
        (c + vec2(-d, -d), c + vec2(d, d)),
        (c + vec2(d, -d), c + vec2(-d, d)),
    ] {
        p.line_segment([a, b], wire);
    }
    let head = super::ScrewHead::Phillips;
    for (k, s) in [
        r.left_top() + vec2(9.0, 9.0),
        r.right_top() + vec2(-9.0, 9.0),
        r.left_bottom() + vec2(9.0, -9.0),
        r.right_bottom() + vec2(-9.0, -9.0),
    ]
    .into_iter()
    .enumerate()
    {
        let id = egui::Id::unique(("master_rack_fan_screw", number, k));
        screw(ui, s, id, head);
    }
}

/// The bitcrusher's window in `r`: a box sunk into the plate whose floor is the circuit board,
/// with its capacitors far back, the F38-BCSH chip a little behind the opening and a wire grille
/// in front. The layers stay put (they do not follow the pointer); the board's LED flickers
/// while the unit runs (`active`).
fn crush_window(ui: &Ui, r: Rect, active: bool) {
    let p = ui.painter().with_clip_rect(r);
    // the box: the board inset, the four walls between it and the opening
    let floor = r.shrink2(vec2(20.0, 15.0));
    let walls = [
        (
            [
                r.left_top(),
                r.right_top(),
                floor.right_top(),
                floor.left_top(),
            ],
            0x0b,
        ),
        (
            [
                r.left_top(),
                floor.left_top(),
                floor.left_bottom(),
                r.left_bottom(),
            ],
            0x13,
        ),
        (
            [
                r.right_top(),
                r.right_bottom(),
                floor.right_bottom(),
                floor.right_top(),
            ],
            0x13,
        ),
        (
            [
                floor.left_bottom(),
                floor.right_bottom(),
                r.right_bottom(),
                r.left_bottom(),
            ],
            0x1d,
        ),
    ];
    for (quad, v) in walls {
        p.add(Shape::convex_polygon(
            quad.to_vec(),
            Color32::from_rgb(v, v, v + 2),
            Stroke::NONE,
        ));
    }
    // the board, far back and in the dark: dull green with a few traces and vias
    p.rect_filled(floor, 1.0, Color32::from_rgb(0x0e, 0x22, 0x18));
    let at = |fx: f32, fy: f32| floor.lerp_inside(vec2(fx, fy));
    let trace = Stroke::new(1.2, Color32::from_rgb(0x1a, 0x3a, 0x29));
    for path in [
        [(0.04, 0.20), (0.30, 0.20), (0.38, 0.34), (0.62, 0.34)],
        [(0.04, 0.80), (0.22, 0.80), (0.30, 0.66), (0.56, 0.66)],
        [(0.96, 0.24), (0.80, 0.24), (0.72, 0.40), (0.60, 0.40)],
        [(0.96, 0.86), (0.74, 0.86), (0.66, 0.72), (0.44, 0.72)],
    ] {
        let pts: Vec<Pos2> = path.iter().map(|&(x, y)| at(x, y)).collect();
        p.add(Shape::line(pts, trace));
    }
    for (x, y) in [(0.04, 0.20), (0.04, 0.80), (0.96, 0.24), (0.96, 0.86)] {
        p.circle_filled(at(x, y), 1.8, Color32::from_rgb(0x50, 0x56, 0x4a));
    }
    // the capacitors, seen from above: electrolytics (sleeve, can top, vent cross), a few
    // ceramic discs and two film boxes, all dimmed by the distance
    let shadow = Color32::from_black_alpha(110);
    for &(x, y, rad, sleeve) in &[
        (0.10, 0.30, 11.0, Color32::from_rgb(0x1c, 0x2c, 0x5a)),
        (0.10, 0.70, 8.5, Color32::from_rgb(0x1a, 0x1a, 0x1c)),
        (0.90, 0.62, 12.0, Color32::from_rgb(0x1c, 0x2c, 0x5a)),
        (0.91, 0.30, 8.0, Color32::from_rgb(0x1a, 0x1a, 0x1c)),
        (0.50, 0.10, 7.0, Color32::from_rgb(0x48, 0x1a, 0x1c)),
    ] {
        let c = at(x, y);
        p.circle_filled(c + vec2(2.0, 3.0), rad, shadow);
        p.circle_filled(c, rad, sleeve.gamma_multiply(0.8));
        p.circle_filled(c, rad * 0.78, Color32::from_rgb(0x5a, 0x5c, 0x60));
        let k = rad * 0.5;
        let vent = Stroke::new(1.0, Color32::from_rgb(0x30, 0x32, 0x36));
        p.line_segment([c + vec2(-k, 0.0), c + vec2(k, 0.0)], vent);
        p.line_segment([c + vec2(0.0, -k), c + vec2(0.0, k)], vent);
        // the minus band on the sleeve
        p.circle_stroke(
            c,
            rad - 1.0,
            Stroke::new(
                1.0,
                Color32::from_rgb(0x70, 0x74, 0x7a).gamma_multiply(0.35),
            ),
        );
    }
    for (x, y) in [(0.28, 0.12), (0.34, 0.88), (0.62, 0.90), (0.70, 0.10)] {
        let c = at(x, y);
        p.circle_filled(c + vec2(1.5, 2.0), 3.6, shadow);
        p.circle_filled(c, 3.6, Color32::from_rgb(0x7a, 0x4a, 0x22));
    }
    for (x, y) in [(0.08, 0.90), (0.92, 0.12)] {
        let b = Rect::from_center_size(at(x, y), vec2(14.0, 7.0));
        p.rect_filled(b.translate(vec2(2.0, 2.5)), 1.0, shadow);
        p.rect_filled(b, 1.0, Color32::from_rgb(0x8a, 0x6a, 0x1c));
    }
    // the board's LED, beside the chip
    let t = ui.input(|i| i.time);
    let led = at(0.80, 0.80);
    let lit = active && (t * 23.0).sin() + (t * 7.0).sin() > -0.6;
    if lit {
        p.circle_filled(
            led,
            5.0,
            Color32::from_rgba_unmultiplied(0xff, 0x30, 0x20, 40),
        );
    }
    p.circle_filled(
        led,
        2.2,
        if lit {
            Color32::from_rgb(0xff, 0x40, 0x30)
        } else {
            Color32::from_rgb(0x40, 0x14, 0x12)
        },
    );
    // the chip, a 20-pin DIP standing a little off the board: legs, a shadow on the board,
    // the black body with its notch and pin-1 dot, and the printing
    let size = vec2((floor.width() * 0.66).min(160.0), 56.0);
    let chip = Rect::from_center_size(floor.center(), size);
    p.rect_filled(
        chip.translate(vec2(6.0, 8.0)),
        3.0,
        Color32::from_black_alpha(140),
    );
    let pins = 10;
    let leg = Color32::from_rgb(0x8a, 0x8c, 0x90);
    for k in 0..pins {
        let x = chip.left() + chip.width() * (k as f32 + 0.5) / pins as f32;
        for (y0, y1) in [
            (chip.top() - 6.0, chip.top()),
            (chip.bottom(), chip.bottom() + 6.0),
        ] {
            let l = Rect::from_min_max(egui::pos2(x - 2.0, y0), egui::pos2(x + 2.0, y1));
            p.rect_filled(l, 0.5, leg);
        }
    }
    p.rect_filled(chip, 2.5, Color32::from_rgb(0x12, 0x12, 0x14));
    p.rect_stroke(
        chip,
        2.5,
        Stroke::new(1.0, Color32::from_rgb(0x2c, 0x2d, 0x30)),
        egui::StrokeKind::Inside,
    );
    p.line_segment(
        [
            chip.left_top() + vec2(3.0, 1.5),
            chip.right_top() + vec2(-3.0, 1.5),
        ],
        Stroke::new(1.0, Color32::from_rgb(0x34, 0x35, 0x39)),
    );
    p.circle_filled(
        egui::pos2(chip.left(), chip.center().y),
        5.0,
        Color32::from_rgb(0x08, 0x08, 0x09),
    );
    p.circle_filled(
        chip.left_bottom() + vec2(10.0, -9.0),
        2.2,
        Color32::from_rgb(0x22, 0x22, 0x25),
    );
    let ink = Color32::from_rgb(0xe0, 0xde, 0xd2);
    p.text(
        chip.center() + vec2(4.0, -10.0),
        Align2::CENTER_CENTER,
        "F38-BCSH",
        FontId::monospace(15.0),
        ink,
    );
    p.text(
        chip.center() + vec2(4.0, 6.0),
        Align2::CENTER_CENTER,
        "by ORB-F38",
        FontId::proportional(11.0),
        ink.gamma_multiply(0.9),
    );
    p.text(
        chip.center() + vec2(4.0, 19.0),
        Align2::CENTER_CENTER,
        "2648  8-BIT",
        FontId::monospace(7.0),
        ink.gamma_multiply(0.45),
    );
    // the grille in front: an open diagonal wire mesh, each wire with its shadow, in a metal
    // frame
    let wire = Stroke::new(1.0, Color32::from_rgba_unmultiplied(0x9a, 0x9c, 0xa0, 0xa0));
    let wire_shadow = Stroke::new(1.0, Color32::from_black_alpha(90));
    let h = r.height();
    let mut x = r.left() - h;
    while x < r.right() + h {
        for (a, b) in [
            (egui::pos2(x, r.top()), egui::pos2(x + h, r.bottom())),
            (egui::pos2(x, r.bottom()), egui::pos2(x + h, r.top())),
        ] {
            p.line_segment([a + vec2(1.5, 2.0), b + vec2(1.5, 2.0)], wire_shadow);
            p.line_segment([a, b], wire);
        }
        x += 15.0;
    }
    let frame = ui.painter();
    frame.rect_stroke(
        r,
        3.0,
        Stroke::new(3.0, Color32::from_rgb(0x4a, 0x4c, 0x50)),
        egui::StrokeKind::Inside,
    );
    frame.rect_stroke(
        r.expand(1.0),
        4.0,
        Stroke::new(1.0, Color32::from_rgb(0x0a, 0x0a, 0x0b)),
        egui::StrokeKind::Inside,
    );
    for c in [
        r.left_top() + vec2(6.0, 6.0),
        r.right_top() + vec2(-6.0, 6.0),
        r.left_bottom() + vec2(6.0, -6.0),
        r.right_bottom() + vec2(-6.0, -6.0),
    ] {
        frame.circle_filled(c, 3.0, Color32::from_rgb(0xa0, 0xa2, 0xa6));
        frame.circle_filled(
            c + vec2(-0.6, -0.6),
            1.2,
            Color32::from_rgb(0xd8, 0xda, 0xde),
        );
    }
}

/// The EQ's warning label in `r`: a riveted metal plate with the WARNING notice, the serial
/// number in a box, and a CAUTION box with lightning marks.
fn warning_label(ui: &Ui, r: Rect, serial: usize) {
    let p = ui.painter();
    let metal = Color32::from_rgb(0x3a, 0x3c, 0x40);
    let line = Stroke::new(1.0, Color32::from_rgb(0x8a, 0x8c, 0x90));
    let ink = Color32::from_rgb(0xd6, 0xd8, 0xdc);
    p.rect_filled(r, 4.0, metal);
    p.rect_stroke(
        r,
        4.0,
        Stroke::new(1.0, Color32::from_rgb(0x55, 0x58, 0x5d)),
        egui::StrokeKind::Inside,
    );
    for c in [
        r.left_top() + vec2(6.0, 6.0),
        r.right_top() + vec2(-6.0, 6.0),
        r.left_bottom() + vec2(6.0, -6.0),
        r.right_bottom() + vec2(-6.0, -6.0),
    ] {
        p.circle_filled(c, 2.6, Color32::from_rgb(0x9a, 0x9c, 0xa0));
        p.circle_filled(
            c + vec2(-0.7, -0.7),
            1.0,
            Color32::from_rgb(0xd0, 0xd2, 0xd6),
        );
    }
    let inner = r.shrink2(vec2(14.0, 8.0));
    let w = inner.width();
    let warn = Rect::from_min_size(inner.min, vec2(w * 0.58, inner.height()));
    let ser = Rect::from_min_size(
        egui::pos2(warn.right() + 6.0, inner.top()),
        vec2(w * 0.15, inner.height()),
    );
    let caut = Rect::from_min_max(egui::pos2(ser.right() + 6.0, inner.top()), inner.max);
    for b in [warn, ser, caut] {
        p.rect_stroke(b, 2.0, line, egui::StrokeKind::Inside);
    }
    p.text(
        warn.left_top() + vec2(6.0, 4.0),
        Align2::LEFT_TOP,
        "WARNING",
        FontId::proportional(11.0),
        ink,
    );
    for (k, text) in [
        "RISK OF ELECTRIC SHOCK. DO NOT OPEN.",
        "KEEP AWAY FROM RAIN AND MOISTURE.",
        "NO USER-SERVICEABLE PARTS INSIDE.",
        "REFER SERVICING TO QUALIFIED PERSONNEL.",
    ]
    .into_iter()
    .enumerate()
    {
        p.text(
            warn.left_top() + vec2(6.0, 19.0 + k as f32 * 8.5),
            Align2::LEFT_TOP,
            text,
            FontId::proportional(7.0),
            ink.gamma_multiply(0.85),
        );
    }
    let field = Rect::from_center_size(
        ser.center() - vec2(0.0, 6.0),
        vec2(ser.width() - 10.0, 15.0),
    );
    p.rect_filled(field, 1.5, STICKER);
    p.text(
        field.center(),
        Align2::CENTER_CENTER,
        format!("{serial:04}"),
        FontId::monospace(9.0),
        STICKER_INK,
    );
    p.text(
        egui::pos2(ser.center().x, field.bottom() + 4.0),
        Align2::CENTER_TOP,
        "SERIAL",
        FontId::proportional(7.0),
        ink.gamma_multiply(0.85),
    );
    let head = Rect::from_min_size(caut.min + vec2(4.0, 4.0), vec2(caut.width() - 8.0, 16.0));
    p.rect_filled(head, 1.5, ink);
    p.text(
        head.center(),
        Align2::CENTER_CENTER,
        "CAUTION",
        FontId::proportional(10.0),
        metal,
    );
    // a lightning mark each side of the word
    for x in [head.left() + 10.0, head.right() - 10.0] {
        let y = head.center().y;
        p.add(Shape::line(
            vec![
                egui::pos2(x + 2.0, y - 6.0),
                egui::pos2(x - 2.0, y + 0.5),
                egui::pos2(x + 2.0, y - 0.5),
                egui::pos2(x - 2.0, y + 6.0),
            ],
            Stroke::new(1.4, metal),
        ));
    }
    for (k, text) in ["RISK OF ELECTRIC SHOCK", "DO NOT OPEN"]
        .into_iter()
        .enumerate()
    {
        p.text(
            egui::pos2(caut.center().x, head.bottom() + 8.0 + k as f32 * 10.0),
            Align2::CENTER_TOP,
            text,
            FontId::proportional(7.5),
            ink,
        );
    }
}

/// The curve a cable from `a` to `b` hangs on, pushed off its rest by `swing`.
pub(super) fn cable_path(a: Pos2, b: Pos2, swing: Swing) -> [Pos2; 4] {
    let d = (b - a).length();
    // the sag never goes above the jacks, however the cable swings
    let sag = ((40.0 + d * 0.35).min(240.0) + swing.sag).max(10.0);
    let dx = (b.x - a.x) * 0.15;
    [
        a,
        a + vec2(dx + swing.side, sag),
        b + vec2(-dx + swing.side, sag),
        b,
    ]
}

/// The light around the cable that a drop would open.
pub(super) const GLOW: Color32 = Color32::from_rgb(0xff, 0xf2, 0xa8);

/// A wide light in a dark edge under the cable from `a` to `b`, and round its plugs.
fn glow(ui: &Ui, a: Pos2, b: Pos2, swing: Swing) {
    let p = ui.painter();
    let path = cable_path(a, b, swing);
    let dark = Color32::from_black_alpha(220);
    for (width, color) in [(19.0, dark), (15.0, GLOW), (9.0, dark)] {
        p.add(Shape::CubicBezier(CubicBezierShape::from_points_stroke(
            path,
            false,
            Color32::TRANSPARENT,
            Stroke::new(width, color),
        )));
    }
    for c in [a, b] {
        p.circle_stroke(c, 12.0, Stroke::new(3.0, GLOW));
    }
}

/// A patch cable from `a` to `b` in `color`: its shadow, the cable hanging on a curve that sags
/// with its length (pushed off its rest by `swing`), a highlight along it, and a plug at each
/// end. `scale` is its plugs' size and `line` its thickness against an audio cable's (1 and
/// 1; the CV cables are thinner).
pub(super) fn cable(
    ui: &Ui,
    a: Pos2,
    b: Pos2,
    color: Color32,
    swing: Swing,
    (scale, line): (f32, f32),
) {
    let p = ui.painter();
    let path = cable_path(a, b, swing);
    let pts = |off: egui::Vec2| path.map(|q| q + off);
    let curve = |points: [Pos2; 4], stroke: Stroke| {
        Shape::CubicBezier(CubicBezierShape::from_points_stroke(
            points,
            false,
            Color32::TRANSPARENT,
            stroke,
        ))
    };
    let dark = Color32::from_rgb(color.r() / 3, color.g() / 3, color.b() / 3);
    let light = Color32::from_rgb(
        color.r().saturating_add(70),
        color.g().saturating_add(70),
        color.b().saturating_add(70),
    );
    let (k, w) = (scale, line);
    p.add(curve(
        pts(vec2(3.0, 6.0)),
        Stroke::new(6.0 * w, Color32::from_black_alpha(70)),
    ));
    p.add(curve(pts(vec2(0.0, 0.0)), Stroke::new(6.5 * w, dark)));
    p.add(curve(pts(vec2(0.0, 0.0)), Stroke::new(4.5 * w, color)));
    p.add(curve(
        pts(vec2(-0.8, -1.2) * w),
        Stroke::new(1.2 * w, light.gamma_multiply(0.7)),
    ));
    for c in [a, b] {
        p.circle_filled(c, 7.5 * k, dark);
        p.circle_filled(c, 6.0 * k, color);
        p.circle_filled(c + vec2(-1.8, -1.8) * k, 2.0 * k, light);
    }
}

/// The turning of the rack after a flip: for 0.3 s the side now shown opens from a strip in
/// the middle, as a rack turned on its vertical axis would.
pub fn flip_animation(ui: &Ui, rack: &mut MasterRack, rect: Rect) {
    const TURN_S: f64 = 0.3;
    let now = ui.input(|i| i.time);
    let start = *rack.flip_start.get_or_insert(now);
    let t = ((now - start) / TURN_S) as f32;
    if !(0.0..1.0).contains(&t) {
        return;
    }
    ui.ctx().request_repaint();
    let open = 1.0 - (1.0 - t).powi(3);
    let half = rect.width() * open / 2.0;
    let cx = rect.center().x;
    let p = ui.painter();
    p.rect_filled(
        Rect::from_min_max(rect.min, egui::pos2(cx - half, rect.max.y)),
        0.0,
        BG,
    );
    p.rect_filled(
        Rect::from_min_max(egui::pos2(cx + half, rect.min.y), rect.max),
        0.0,
        BG,
    );
    // the edges of the turning rack catch a little light
    for x in [cx - half, cx + half] {
        p.line_segment(
            [egui::pos2(x, rect.min.y), egui::pos2(x, rect.max.y)],
            Stroke::new(2.0, PLATE_LIGHT),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every cable joins an output to an input that are drawn on a plate of the patch, and the
    /// signal visits the modules in the engine's order, for the default patch and for one with
    /// copies, a splitter and a mixer.
    #[test]
    fn the_cables_follow_the_signal() {
        let mut other = RackPatch::default();
        other.insert(ModuleKind::Eq, 0).unwrap();
        other.insert(ModuleKind::Splitter, 4).unwrap();
        let mix = other.insert(ModuleKind::Mixer, 8).unwrap().module;
        let split = ModuleRef::new(ModuleKind::Splitter, 0);
        other
            .connect(split.output(SPLITTER_OUT_B), mix.input(3))
            .unwrap();
        for patch in [RackPatch::default(), other] {
            let w = wires(&patch);
            assert_eq!(w.len(), patch.cables().count() + 3);
            let rects: Vec<(Plate, Rect)> = plates(&patch)
                .into_iter()
                .enumerate()
                .map(|(i, p)| {
                    let at = egui::pos2(0.0, 300.0 * i as f32);
                    (p, Rect::from_min_size(at, vec2(880.0, 294.0)))
                })
                .collect();
            for w in &w {
                assert!(matches!((w.from.1, w.to.1), (Port::Out(_), Port::In(_))));
                for side in 0..2 {
                    assert!(jack_pos(&rects, w.from, side).is_some(), "{w:?}");
                    assert!(jack_pos(&rects, w.to, side).is_some(), "{w:?}");
                }
            }
            // from ReBirth down the main outputs, back to the audio output
            let mut at = Plate::Header;
            let mut path = vec![];
            while let Some(w) = w.iter().find(|w| w.from == (at, Port::Out(0))) {
                path.push(w.to.0);
                if w.to.0 == Plate::Header {
                    break;
                }
                at = w.to.0;
            }
            let want: Vec<Plate> = plates(&patch)
                .into_iter()
                .filter(|p| p.module().is_none_or(|m| m.kind.has_audio()))
                .filter(|p| *p != Plate::Header && *p != Plate::Meters)
                // without a cable: the mix goes past them
                .filter(|p| !matches!(p, Plate::Machine(_)))
                .chain([Plate::Header])
                .collect();
            assert_eq!(path, want);
        }
    }

    /// AC #1 of task-208: every port of every module (docs/modular_rack.md 1.1), MASTER IN's
    /// three outputs and MASTER OUT's input have their pair of jacks on the back, patched by
    /// hand and named as the tooltips name them; the fixed cables' jacks are not patched.
    #[test]
    fn every_port_has_its_jacks_on_the_back() {
        let mut nodes = vec![
            (Plate::MasterIn, ModuleRef::MASTER_IN),
            (Plate::MasterOut, ModuleRef::MASTER_OUT),
        ];
        nodes.extend((0..4).map(|k| (Plate::Machine(k), ModuleRef::machine(k.into()))));
        for kind in ModuleKind::MOVABLE {
            let m = ModuleRef::new(kind, 1);
            nodes.push((Plate::Module(m), m));
        }
        for (plate, m) in nodes {
            let jacks: Vec<(Jack, &str)> = groups(plate)
                .iter()
                .filter_map(|g| patch_jack(plate, g.port).map(|j| (j, g.label)))
                .collect();
            let mut want: Vec<Jack> = (0..m.kind.outputs() as u8)
                .map(|p| Jack::AudioOut(m.output(p)))
                .collect();
            want.extend((0..m.kind.inputs() as u8).map(|p| Jack::AudioIn(m.input(p))));
            let mut got: Vec<Jack> = jacks.iter().map(|&(j, _)| j).collect();
            let key = |j: &Jack| format!("{j:?}");
            got.sort_by_key(key);
            want.sort_by_key(key);
            assert_eq!(got, want, "{plate:?}");
            for (j, label) in jacks {
                let name = match j {
                    Jack::AudioOut(p) => patch::port_label(p, true),
                    Jack::AudioIn(p) => patch::port_label(p, false),
                    _ => unreachable!(),
                };
                assert_eq!(name, label, "{plate:?}");
            }
        }
        assert_eq!(audio_jacks(&[(Plate::Header, Rect::ZERO)]).len(), 0);
        assert_eq!(
            patch_jack(Plate::MasterIn, Port::In(0)),
            None,
            "ReBirth's mix"
        );
        assert_eq!(patch_jack(Plate::MasterOut, Port::Out(TO_METERS)), None);
        // the mixer's: its output and four inputs, two jacks each
        let mixer = Plate::Module(ModuleRef::new(ModuleKind::Mixer, 0));
        let r = Rect::from_min_size(Pos2::ZERO, vec2(880.0, 150.0));
        assert_eq!(audio_jacks(&[(mixer, r)]).len(), 10);
    }

    /// Right after a turn the cables swing wide; a few seconds later only the slight sway is
    /// left.
    #[test]
    fn the_cables_settle_after_a_flip() {
        let wide = (0..20)
            .map(|k| cable_swing(k as f32 * 0.02, 0.0, 0.0).sag.abs())
            .fold(0.0, f32::max);
        assert!(wide > 50.0, "{wide}");
        for k in 0..50 {
            let s = cable_swing(4.0 + k as f32 * 0.1, k as f32, 1.0);
            assert!(s.sag.abs() < 5.0 && s.side.abs() < 4.0, "{s:?}");
        }
    }

    /// The LFO's plate has CV outputs and no audio jacks; a plate grows to its CV strip.
    #[test]
    fn the_lfo_plate_has_cv_outputs_only_and_plates_grow_to_their_strip() {
        let module = |k| Plate::Module(ModuleRef::new(k, 0));
        assert!(groups(module(ModuleKind::Lfo)).is_empty());
        let w = 880.0;
        let eq_plate = module(ModuleKind::Eq);
        let eq = patch::needed_height(eq_plate, w);
        assert_eq!(plate_height(eq_plate, 60.0, w), eq);
        assert_eq!(plate_height(eq_plate, eq + 106.0, w), eq + 100.0);
        assert_eq!(plate_height(Plate::Header, 120.0, w), 114.0);
    }

    /// AC #1 of task-267: on every rear plate but the top one the audio inputs are left of the
    /// outputs, in two columns shared by all the plates, with each pair's L left of its R.
    #[test]
    fn inputs_are_at_the_left_and_outputs_at_the_right() {
        let mut all = vec![Plate::Meters, Plate::MasterIn, Plate::MasterOut];
        all.extend(ModuleKind::MOVABLE.map(|k| Plate::Module(ModuleRef::new(k, 0))));
        for plate in all {
            let xs = |input: bool| -> Vec<f32> {
                groups(plate)
                    .iter()
                    .filter(|g| matches!(g.port, Port::In(_)) == input)
                    .map(|g| g.x)
                    .collect()
            };
            let (inputs, outputs) = (xs(true), xs(false));
            // in their ports' order, left to right
            for v in [&inputs, &outputs] {
                assert!(v.is_sorted_by(|a, b| a < b), "{plate:?} {v:?}");
            }
            if let Some(&first) = inputs.first() {
                assert_eq!(first, IN_X, "{plate:?}");
            }
            if let Some(&last) = outputs.last() {
                assert_eq!(last, OUT_X, "{plate:?}");
                assert!(inputs.iter().all(|&x| x < outputs[0]), "{plate:?}");
            }
            let r = Rect::from_min_size(Pos2::ZERO, vec2(882.0, 190.0));
            for g in groups(plate) {
                let at = |side| jack_pos(&[(plate, r)], (plate, g.port), side).unwrap();
                assert!(at(0).x < at(1).x && at(0).y == at(1).y, "{plate:?}");
            }
        }
        // the top plate is as it was: from ReBirth at the left, to the audio output right
        assert!(matches!(groups(Plate::Header)[0].port, Port::Out(_)));
        assert!(groups(Plate::Header)[0].x < groups(Plate::Header)[1].x);
    }

    /// The screen of the headless tests: tall enough for the whole back at 1.5x.
    const SCREEN: egui::Vec2 = vec2(1600.0, 5200.0);

    /// One frame of `draw` with `events`: the addresses asked to be opened (and whether in a
    /// new tab), the cursor and the shapes.
    fn frame(
        ctx: &egui::Context,
        events: Vec<egui::Event>,
        mut draw: impl FnMut(&mut Ui),
    ) -> (
        Vec<(String, bool)>,
        egui::CursorIcon,
        Vec<egui::epaint::ClippedShape>,
    ) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)),
            max_texture_side: Some(1 << 14),
            events,
            ..Default::default()
        };
        crate::app::no_previews(ctx);
        let mut out = ctx.run_ui(input, |ui| draw(ui));
        out.textures_delta.clear();
        crate::app::flush_part_textures(ctx);
        let opened = out
            .platform_output
            .commands
            .iter()
            .filter_map(|c| match c {
                egui::OutputCommand::OpenUrl(o) => Some((o.url.clone(), o.new_tab)),
                _ => None,
            })
            .collect();
        (opened, out.platform_output.cursor_icon, out.shapes)
    }

    /// The rack in the window's width at 1x, as the window holds it.
    fn in_window(ui: &mut Ui, rack: &mut MasterRack) {
        let width = (super::super::WINDOW_W - 16.0) * rack.zoom;
        let r = Rect::from_min_size(ui.cursor().min, vec2(width, SCREEN.y));
        ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
            super::super::zoomed_rack_ui(ui, rack)
        });
    }

    fn button(pos: Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        }
    }

    /// Moves to `at`, rests, presses and lets go: what was asked to be opened by each frame
    /// before the click and by the click's frames and the two after, and the hovered cursor.
    fn hover_then_click(
        ctx: &egui::Context,
        at: Pos2,
        mut draw: impl FnMut(&mut Ui),
    ) -> (usize, Vec<(String, bool)>, egui::CursorIcon) {
        let mut hovering = 0;
        let mut cursor = egui::CursorIcon::Default;
        for k in 0..40 {
            let events = if k == 0 {
                vec![egui::Event::PointerMoved(at)]
            } else {
                vec![]
            };
            let (opened, c, _) = frame(ctx, events, &mut draw);
            hovering += opened.len();
            cursor = c;
        }
        let mut clicked = Vec::new();
        for events in [
            vec![button(at, true)],
            vec![button(at, false)],
            vec![],
            vec![],
        ] {
            clicked.extend(frame(ctx, events, &mut draw).0);
        }
        (hovering, clicked, cursor)
    }

    fn on_screen(ctx: &egui::Context, id: egui::Id) -> Rect {
        let r = ctx.read_response(id).expect("the button is drawn");
        let t = ctx.layer_transform_to_global(r.layer_id);
        t.map_or(r.rect, |t| t * r.rect)
    }

    /// AC #1 of task-263: on the back of the fixed top plate, at every texture and zoom,
    /// DOCUMENTATION is beside FLIP TO FRONT and over no jack, label, name, light, serial plate
    /// or screw; hovering opens nothing and shows the hand; a click asks once for the page.
    #[test]
    fn the_documentation_button_is_clear_and_opens_its_page_once() {
        let _look = crate::art::LookGuard::take();
        for texture in [RackTexture::Off, RackTexture::Grain, RackTexture::Desk] {
            for zoom in [0.75, 1.0, 1.5] {
                let run = format!("{texture:?} {zoom}");
                let mut rack = MasterRack {
                    texture,
                    zoom,
                    ..Default::default()
                };
                let ctx = egui::Context::default();
                for _ in 0..2 {
                    frame(&ctx, vec![], |ui| in_window(ui, &mut rack));
                }
                rack.flip();
                let mut shapes = vec![];
                for _ in 0..3 {
                    shapes = frame(&ctx, vec![], |ui| in_window(ui, &mut rack)).2;
                }
                let docs = on_screen(&ctx, docs_id());
                let flip = on_screen(&ctx, egui::Id::unique("master_rack_flip_front"));
                let layer = ctx.read_response(docs_id()).unwrap().layer_id;
                let to_screen = ctx.layer_transform_to_global(layer).unwrap_or_default();
                let (p, r) = rack.plates[0];
                assert_eq!(p, Plate::Header, "{run}");
                let plate = to_screen * r;
                assert!(plate.contains_rect(docs), "{run} {docs:?} {plate:?}");
                assert!(docs.left() > flip.right(), "{run}");
                assert!((docs.center().y - flip.center().y).abs() < 0.1, "{run}");
                // the jacks' wells, their labels included
                for gr in groups(p) {
                    let at = egui::pos2(r.left() + r.width() * gr.x, r.center().y + 8.0);
                    let well = Rect::from_center_size(at, vec2(PAIR + 34.0, 40.0));
                    assert!(!(to_screen * well).intersects(docs), "{run} {}", gr.label);
                }
                let mut seen = 0;
                for c in &shapes {
                    let egui::Shape::Text(t) = &c.shape else {
                        continue;
                    };
                    let ink = t.galley.mesh_bounds.translate(t.pos.to_vec2());
                    let text = t.galley.text();
                    if text == "DOCUMENTATION" {
                        assert!(docs.shrink(2.0 * zoom).contains_rect(ink), "{run} {ink:?}");
                    } else if plate.intersects(ink) {
                        assert!(!ink.intersects(docs), "{run} {text}");
                        seen += 1;
                    }
                }
                assert!(seen >= 7, "{run}: {seen} texts on the plate");
                // the corners' screws
                assert!(plate.shrink(14.0 * zoom).right() > docs.right(), "{run}");

                let (hovering, opened, cursor) =
                    hover_then_click(&ctx, docs.center(), |ui| in_window(ui, &mut rack));
                assert_eq!(hovering, 0, "{run}");
                assert_eq!(cursor, egui::CursorIcon::PointingHand, "{run}");
                assert_eq!(opened, [(RACK_DOCS_URL.to_string(), true)], "{run}");
                assert!(rack.flipped, "{run}");
                // a click on FLIP TO FRONT opens nothing
                let (_, opened, _) =
                    hover_then_click(&ctx, flip.center(), |ui| in_window(ui, &mut rack));
                assert!(opened.is_empty() && !rack.flipped, "{run}");
            }
        }
    }

    /// AC #1 of task-263: a cable is painted after the button, as the rack paints its cables,
    /// and the click still reaches the button.
    #[test]
    fn a_cable_over_the_documentation_button_does_not_stop_the_click() {
        let plate = Rect::from_min_size(Pos2::ZERO, vec2(880.0, 114.0));
        let r = docs_rect(plate);
        let draw = |ui: &mut Ui| {
            docs_button(ui, plate);
            let (a, b) = (r.left_center(), r.right_center());
            let (a, b) = (a - vec2(40.0, 0.0), b + vec2(40.0, 0.0));
            cable(ui, a, b, Color32::RED, Swing::default(), (1.0, 1.0));
        };
        let ctx = egui::Context::default();
        let shapes = frame(&ctx, vec![], draw).2;
        assert!(shapes.iter().any(|c| {
            matches!(c.shape, Shape::CubicBezier(_)) && c.shape.visual_bounding_rect().intersects(r)
        }));
        let (_, opened, _) = hover_then_click(&ctx, r.center(), draw);
        assert_eq!(opened, [(RACK_DOCS_URL.to_string(), true)]);
    }

    /// AC #3 of task-263: the page the button opens is in the repository.
    #[test]
    fn the_documentation_page_is_in_the_repository() {
        const PAGE: &str = "docs/rack/README.md";
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(root.join(PAGE).is_file(), "{PAGE} is missing");
        assert!(RACK_DOCS_URL.ends_with(&format!("/blob/main/{PAGE}")));
    }

    #[test]
    fn a_flip_turns_around_and_back() {
        let mut rack = MasterRack::default();
        assert!(!rack.flipped);
        rack.flip();
        assert!(rack.flipped && rack.flip_start.is_none());
        rack.flip();
        assert!(!rack.flipped);
    }
}
