//! The live state of the modulated controls (task-195): a control that a cable of ORB-LFO2000
//! drives shows its effective value on its knob (a thin teal ring from the knob's own position
//! to the effective one, with a dot at the end) and says in its tooltip which LFO output
//! drives it. The rack publishes the list once per frame from the meters (`publish`), and each
//! knob looks itself up (`find`) by the address of the value it edits or, for a knob that edits
//! something else (a synced RATE edits the division index), by the registry key.

use std::sync::Arc;

use eframe::egui::{self, Color32, Painter, Pos2, Shape, Stroke, Ui};
use orb_engine::master_rack::CvSource;

use super::MasterRack;
use super::lfo::source_name;
use crate::behavior;

/// The ring's and the dot's color: teal, apart from the amber of the knob's own scale.
pub(super) const RING: Color32 = Color32::from_rgb(0x3c, 0xd6, 0xd0);

/// One modulated control in this frame.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Live {
    /// The registry key of the control, with its instance (`eq#2.band3.freq`).
    pub key: String,
    /// The address of the settings field the control reads, when it has one.
    addr: Option<usize>,
    /// The effective value's position on the control's curve (0 to 1).
    pub norm: f32,
    /// The effective value, in the control's own units.
    pub effective: f32,
    /// The output jack that drives it (`LFO 1 OUT 2`).
    pub driver: String,
}

/// The radius of the ring's dot at the effective value (the waveform display's dot is bigger).
pub(super) const DOT_RADIUS: f32 = 1.9;

fn id() -> egui::Id {
    egui::Id::unique("master_rack_live")
}

/// The modulated controls of the rack: one for each cable the meters report. Empty while the
/// rack is in bypass (the meters then hold the last block's).
pub(super) fn list(rack: &MasterRack) -> Vec<Live> {
    if !rack.settings.active {
        return Vec::new();
    }
    let mut out = Vec::new();
    for from in CvSource::all() {
        let lfo = &rack.meters.modules.lfo[usize::from(from.inst())];
        let Some(m) = lfo.cv[from.out().index()] else {
            continue;
        };
        let Some(to) = m.to.param() else { continue };
        let p = to.param();
        out.push(Live {
            key: to.key(),
            addr: p.field_addr(&rack.settings.banks[usize::from(to.inst())]),
            norm: m.norm.clamp(0.0, 1.0),
            effective: p.from_norm(f64::from(m.norm)) as f32,
            driver: source_name(from),
        });
    }
    out
}

/// Makes the rack's modulated controls known to the knobs drawn this frame.
pub(super) fn publish(ui: &Ui, rack: &MasterRack) {
    let l = Arc::new(list(rack));
    ui.data_mut(|d| d.insert_temp(id(), l));
}

/// The modulation of the control whose value lives at `addr`, or whose registry key is `key`.
pub(super) fn find(ui: &Ui, addr: usize, key: Option<&str>) -> Option<Live> {
    let l = ui.data(|d| d.get_temp::<Arc<Vec<Live>>>(id()))?;
    l.iter()
        .find(|m| match key {
            Some(k) => m.key == k,
            None => m.addr == Some(addr),
        })
        .cloned()
}

/// The point at `angle` degrees (0 up, clockwise) at `radius` from `center`.
fn at(center: Pos2, radius: f32, angle: f32) -> Pos2 {
    let a = angle.to_radians();
    center + egui::vec2(a.sin(), -a.cos()) * radius
}

/// The ring: an arc from the knob's position `t` to the effective position `norm` (both 0 to
/// 1 over the knob's 270 degrees) and a dot at the effective one.
pub(super) fn ring(p: &Painter, center: Pos2, radius: f32, t: f32, norm: f32) {
    ring_in(
        p,
        center,
        radius,
        t,
        norm,
        (RING.gamma_multiply(0.55), RING),
    );
}

/// [`ring`] with its arc and its dot in `colors`.
pub(super) fn ring_in(
    p: &Painter,
    center: Pos2,
    radius: f32,
    t: f32,
    norm: f32,
    (arc, at_end): (Color32, Color32),
) {
    let angle = |x: f32| behavior::knob_angle((x * behavior::KNOB_MAX as f32).round() as i32);
    let (a0, a1) = (angle(t), angle(norm));
    let steps = (((a1 - a0).abs() / 4.0).ceil() as usize).max(1);
    let points: Vec<Pos2> = (0..=steps)
        .map(|i| at(center, radius, a0 + (a1 - a0) * i as f32 / steps as f32))
        .collect();
    p.add(Shape::line(points, Stroke::new(1.5, arc)));
    dot_in(p, at(center, radius, a1), at_end);
}

/// The [`ring`] of a horizontal slider: a line from where the set value is (`from`) to where
/// the effective one is (`to`), with the same dot at the effective one.
pub(super) fn bar(p: &Painter, from: Pos2, to: Pos2) {
    p.line_segment([from, to], Stroke::new(1.5, RING.gamma_multiply(0.55)));
    dot(p, to);
}

fn dot(p: &Painter, at: Pos2) {
    dot_in(p, at, RING);
}

fn dot_in(p: &Painter, at: Pos2, color: Color32) {
    p.circle_filled(at, 2.4, Color32::from_black_alpha(160));
    p.circle_filled(at, DOT_RADIUS, color);
}
