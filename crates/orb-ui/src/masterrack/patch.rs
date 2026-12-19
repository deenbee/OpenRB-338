//! The CV patching on the back of the Master Rack (task-196). Each unit's rear plate has a CV
//! INPUT strip at its bottom: one small jack per control of the parameter registry (in the
//! registry's order, `params::ids_of`), its label, and a small trim knob (-100 to +100 %) beside
//! it. ORB-LFO2000's plate has its 17 CV outputs instead of audio jacks: per LFO four normal and
//! four inverted, and the 1+2 sum.
//!
//! Patching: press on a free jack and drag, and a loose cable follows the pointer (with the
//! audio cables' sag) while the jacks it can go to light up; dropping it on one of them plugs
//! it. Pressing on a jack that has a cable picks up that end: dropped on another free jack of
//! the same kind it moves there, dropped on nothing it is pulled out, dropped on a jack that
//! cannot take it it goes back. A right click on a jack offers Disconnect. One cable per jack
//! (`RackCvPatch` refuses a second). Every change is a change of `RackSettings::cv`: the app
//! sends it to the player at once and saves it as any rack change (task-197). The rack has no
//! undo.
//!
//! A copy of a module has its own jacks, for the controls of its instance, and a copy of
//! ORB-LFO2000 its own 17 outputs (docs/modular_rack.md 7.3).
//!
//! The trim knob belongs to the input (task-191: the input's setting, 50 % by default): the
//! engine keeps the trim in the cable (`RackCvCable::trim`), so a cable plugged into an input
//! takes its knob's trim, turning the knob turns both, and an input without a cable keeps its
//! value (`PatchUi::trims`, every instance's), saved in the `.rbr` file only
//! (`rack_file::RackCvTrims`; ui.toml keeps none, task-215).

use eframe::egui::{
    self, Align2, Color32, FontId, Painter, PointerButton, Pos2, Rect, Sense, Stroke, StrokeKind,
    Ui, Vec2, pos2, vec2,
};
use orb_engine::master_rack::params::{self, ParamRef, Unit};
use orb_engine::master_rack::{
    CV_DEFAULT_TRIM, CvOutput, CvSource, ModuleKind, ModuleRef, RackCvCable, RackCvPatch,
};

use super::back::{self, Swing};
use super::lfo::source_name;
use super::plate::Plate;
use super::{CREAM, LABEL, MasterRack, PLATE_EDGE, paint_knob_art};
use crate::rack_file::RackCvTrims;

/// A CV jack: an output of an ORB-LFO2000 or the input of a control, each of its instance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Jack {
    Out(CvSource),
    In(ParamRef),
}

impl Jack {
    fn is_output(self) -> bool {
        matches!(self, Jack::Out(_))
    }
}

/// A cable end in the hand: the end that stays plugged (`fixed`) and, when a plugged end was
/// picked up, the jack it came from (`moving`); for a new cable `moving` is `None` and `fixed`
/// is the jack the drag started on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Grab {
    pub fixed: Jack,
    pub moving: Option<Jack>,
}

/// The colors of the CV cables, apart from the audio cables': each new cable takes the next.
pub(super) const CV_COLORS: [Color32; 8] = [
    Color32::from_rgb(0xff, 0x5c, 0xa8),
    Color32::from_rgb(0x3c, 0xe0, 0xe8),
    Color32::from_rgb(0xb4, 0xe8, 0x3c),
    Color32::from_rgb(0xa8, 0x80, 0xff),
    Color32::from_rgb(0xff, 0x9a, 0x5c),
    Color32::from_rgb(0x5c, 0xa8, 0xff),
    Color32::from_rgb(0xf0, 0xe8, 0x70),
    Color32::from_rgb(0x6c, 0xf0, 0xb0),
];

/// The thickness of a CV cable and its plugs against an audio cable's.
const CV_CABLE_SCALE: f32 = 0.6;

/// The light around a jack a cable in the hand can go to.
pub(super) const LIT: Color32 = Color32::from_rgb(0x7c, 0xf0, 0x9c);

/// The patching state of the window. The cables are the settings'; the inputs' trims of every
/// instance are saved with them in the `.rbr` file only (`MasterRack::rack_trims`, its
/// `cv_trim`); the rest is the window's only.
#[derive(Clone, Debug)]
pub(crate) struct PatchUi {
    /// The trim knob of each control's input, of every instance (a plugged cable's trim is its
    /// input's).
    pub(super) trims: RackCvTrims,
    /// The color of the cable in each output's slot (an index into [`CV_COLORS`]).
    colors: [Option<u8>; CvSource::COUNT],
    /// The color the next new cable takes.
    next_color: u8,
    /// The cable end in the hand, while one is dragged.
    pub(super) grab: Option<Grab>,
    /// Where each jack was drawn in the last frame (layer coordinates).
    jacks: Vec<(Jack, Pos2)>,
}

impl Default for PatchUi {
    fn default() -> Self {
        Self {
            trims: RackCvTrims::default(),
            colors: [None; CvSource::COUNT],
            next_color: 0,
            grab: None,
            jacks: Vec::new(),
        }
    }
}

/// The cable plugged into `jack`.
fn cable_at(patch: &RackCvPatch, jack: Jack) -> Option<RackCvCable> {
    match jack {
        Jack::Out(o) => patch.cable_from(o),
        Jack::In(id) => patch.cable_into(id),
    }
}

/// Picks up `jack`: the end of its cable if it has one, else a new cable from it.
pub(super) fn grab(patch: &RackCvPatch, jack: Jack) -> Grab {
    match cable_at(patch, jack) {
        Some(c) => Grab {
            fixed: if jack.is_output() {
                Jack::In(c.to)
            } else {
                Jack::Out(c.from)
            },
            moving: Some(jack),
        },
        None => Grab {
            fixed: jack,
            moving: None,
        },
    }
}

/// Whether the cable end in the hand can be plugged into `jack`: a free jack of the other kind
/// than the fixed end (or the jack it was picked up from).
pub(super) fn accepts(patch: &RackCvPatch, g: Grab, jack: Jack) -> bool {
    if g.moving == Some(jack) {
        return true;
    }
    jack.is_output() != g.fixed.is_output() && cable_at(patch, jack).is_none()
}

impl PatchUi {
    /// The trim kept for `id`'s input.
    fn kept(&self, id: ParamRef) -> f32 {
        self.trims.get(id)
    }

    fn keep(&mut self, id: ParamRef, trim: f32) {
        self.trims.set(id, trim);
    }

    /// Gives each plugged input's knob its cable's trim: a cable's trim is its input's.
    pub(super) fn take_cable_trims(&mut self, patch: &RackCvPatch) {
        for c in patch.cables() {
            self.keep(c.to, c.trim);
        }
    }

    /// Forgets module `m`, taken out of the rack or newly put in it: its inputs' trims go back
    /// to the default, and a cable in the hand is let go (it may be one of `m`'s).
    pub(super) fn forget(&mut self, m: ModuleRef) {
        if let Some(unit) = m.kind.unit() {
            for r in params::refs_of(unit, m.inst) {
                self.trims.set(r, CV_DEFAULT_TRIM);
            }
        }
        self.grab = None;
    }

    /// The trim the knob of `id`'s input shows: its cable's, or the one kept for it.
    pub(super) fn trim(&self, patch: &RackCvPatch, id: ParamRef) -> f32 {
        patch.cable_into(id).map_or(self.kept(id), |c| c.trim)
    }

    /// Turns the trim knob of `id`'s input to `trim` (clamped to -1..1): the input's trim and
    /// its cable's, if one is plugged. True when a plugged cable's trim (the sound) changed.
    pub(super) fn set_trim(&mut self, patch: &mut RackCvPatch, id: ParamRef, trim: f32) -> bool {
        if trim.is_nan() {
            return false;
        }
        let trim = trim.clamp(-1.0, 1.0);
        self.keep(id, trim);
        patch.cable_into(id).is_some_and(|c| c.trim != trim) && patch.set_trim(id, trim)
    }

    /// Pulls a cable out (keeping its trim on its input's knob).
    fn unplug(&mut self, patch: &mut RackCvPatch, c: RackCvCable) {
        patch.unplug_output(c.from);
        self.keep(c.to, c.trim);
        self.colors[c.from.index()] = None;
    }

    /// Plugs a cable from `out` into `to` with the trim of `to`'s knob.
    fn plug(&mut self, patch: &mut RackCvPatch, out: CvSource, to: ParamRef) -> bool {
        let trim = self.kept(to);
        patch
            .plug(RackCvCable {
                from: out,
                to,
                trim,
            })
            .is_ok()
    }

    /// Drops the cable end in the hand on `target` (`None`: on no jack). True when the cables
    /// changed.
    pub(super) fn drop(&mut self, patch: &mut RackCvPatch, g: Grab, target: Option<Jack>) -> bool {
        let valid = target.filter(|&t| accepts(patch, g, t));
        match (g.moving, valid) {
            // a new cable dropped on a free jack of the other kind
            (None, Some(t)) => {
                let (out, to) = ends(g.fixed, t);
                let done = self.plug(patch, out, to);
                if done {
                    self.colors[out.index()] = Some(self.take_color());
                }
                done
            }
            // a new cable dropped elsewhere: nothing happens
            (None, None) => false,
            // a plugged end put back where it was
            (Some(m), Some(t)) if m == t => false,
            // a plugged end moved to another free jack
            (Some(m), Some(t)) => {
                let Some(old) = cable_at(patch, m) else {
                    return false;
                };
                let color = self.colors[old.from.index()];
                // pulled out, its trim stays on its input's knob; plugged again with the knob
                // of its input: the same trim when the output end moved, the new input's when
                // the input end moved
                self.unplug(patch, old);
                let (out, to) = ends(g.fixed, t);
                if !self.plug(patch, out, to) {
                    // cannot happen (`accepts` found the jack free, and the old cable is out);
                    // should it, the old cable goes back where it was
                    debug_assert!(false, "a moved cable end was refused: {old:?} to {t:?}");
                    let restored = patch.plug(old).is_ok();
                    debug_assert!(restored);
                    self.colors[old.from.index()] = color;
                    return false;
                }
                self.colors[out.index()] = color;
                true
            }
            // a plugged end dropped on nothing is pulled out; on a jack that cannot take it,
            // it goes back
            (Some(m), None) => {
                if target.is_some() {
                    return false;
                }
                match cable_at(patch, m) {
                    Some(c) => {
                        self.unplug(patch, c);
                        true
                    }
                    None => false,
                }
            }
        }
    }

    /// The right click's Disconnect: pulls out the cable of `jack`. True when there was one.
    pub(super) fn disconnect(&mut self, patch: &mut RackCvPatch, jack: Jack) -> bool {
        match cable_at(patch, jack) {
            Some(c) => {
                self.unplug(patch, c);
                true
            }
            None => false,
        }
    }

    fn take_color(&mut self) -> u8 {
        let c = self.next_color;
        self.next_color = (self.next_color + 1) % CV_COLORS.len() as u8;
        c
    }

    /// Gives each plugged cable that has none a color (cables loaded from a file or the
    /// settings), and forgets the colors of empty slots.
    fn sync_colors(&mut self, patch: &RackCvPatch) {
        for (slot, c) in patch.slots().iter().enumerate() {
            match (c, self.colors[slot]) {
                (Some(_), None) => self.colors[slot] = Some(self.take_color()),
                (None, Some(_)) => self.colors[slot] = None,
                _ => {}
            }
        }
    }

    /// The color of the cable out of `out`.
    pub(super) fn color(&self, out: CvSource) -> Color32 {
        CV_COLORS[self.colors[out.index()].unwrap_or(0) as usize % CV_COLORS.len()]
    }

    /// Where `jack` was drawn.
    pub(super) fn pos(&self, jack: Jack) -> Option<Pos2> {
        self.jacks.iter().find(|(j, _)| *j == jack).map(|&(_, p)| p)
    }

    /// The jack drawn nearest `p`, within [`DROP_RADIUS`].
    pub(super) fn jack_at(&self, p: Pos2) -> Option<Jack> {
        self.jacks
            .iter()
            .map(|&(j, c)| (j, c.distance(p)))
            .filter(|&(_, d)| d <= DROP_RADIUS)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(j, _)| j)
    }
}

/// The output and the input of a cable between `a` and `b` (one of each).
fn ends(a: Jack, b: Jack) -> (CvSource, ParamRef) {
    match (a, b) {
        (Jack::Out(o), Jack::In(i)) | (Jack::In(i), Jack::Out(o)) => (o, i),
        _ => unreachable!("a cable joins an output and an input"),
    }
}

// ---- the names ----------------------------------------------------------------------------

/// A unit's name in a sentence (`EQ` in `EQ band 3 freq`).
fn unit_name(unit: Unit) -> &'static str {
    match unit {
        Unit::Lfo => "LFO",
        Unit::Input => "Input",
        Unit::Eq => "EQ",
        Unit::Stereo => "Stereo",
        Unit::Vinyl => "Vinyl",
        Unit::Bitcrush => "Bitcrush",
        Unit::Rotary => "Rotary",
        Unit::Saturation => "Saturation",
        Unit::Compressor => "Compressor",
        Unit::ClassComp => "ClassComp",
        Unit::Limiter => "Limiter",
        Unit::Mixer => "Mixer",
    }
}

/// A control's name for the tooltips, from its registry key: `EQ band 3 freq`
/// (`eq.band3.freq`), `Input trim` (`input.trim_db`), `LFO 1 rate` (`lfo.lfo1.rate_hz`); a
/// copy's has its number: `EQ #2 band 3 freq` (`eq#2.band3.freq`).
pub(super) fn control_name(id: ParamRef) -> String {
    let p = id.param();
    let mut words: Vec<String> = Vec::new();
    for (k, seg) in p.key.split('.').enumerate() {
        if k == 0 {
            if id.inst() > 0 {
                words.push(format!("{} #{}", unit_name(p.unit), id.inst() + 1));
            } else if !(p.unit == Unit::Lfo && p.key.starts_with("lfo.lfo")) {
                // the LFO's own controls name their LFO instead (`LFO 1 rate`)
                words.push(unit_name(p.unit).to_string());
            }
            continue;
        }
        let seg = ["_db", "_ms", "_hz", "_deg", "_s"]
            .iter()
            .find_map(|s| seg.strip_suffix(s))
            .unwrap_or(seg);
        let seg = if seg == "enabled" { "on" } else { seg };
        let mut word = String::new();
        let mut prev_digit = None;
        for ch in seg.chars() {
            let digit = ch.is_ascii_digit();
            if prev_digit == Some(!digit) && !word.ends_with(' ') {
                word.push(' ');
            }
            word.push(if ch == '_' { ' ' } else { ch });
            prev_digit = (ch != '_').then_some(digit);
        }
        if let Some(rest) = word.strip_prefix("lfo ") {
            word = format!("LFO {rest}");
        }
        words.push(word);
    }
    words.join(" ")
}

/// A trim as the tooltips show it: `+50%`.
fn fmt_trim(trim: f32) -> String {
    format!("{:+.0}%", trim * 100.0)
}

/// The text of an input jack's tooltip: `CV into EQ band 3 freq, trim +50%`.
pub(super) fn input_tip(patch: &RackCvPatch, ui_state: &PatchUi, id: ParamRef) -> String {
    let mut tip = format!(
        "CV into {}, trim {}",
        control_name(id),
        fmt_trim(ui_state.trim(patch, id))
    );
    match patch.cable_into(id) {
        Some(c) => tip += &format!("\nCable from {}", source_name(c.from)),
        None => tip += "\nNo cable: drag here from an LFO output",
    }
    tip
}

/// The text of an output jack's tooltip.
pub(super) fn output_tip(patch: &RackCvPatch, out: CvSource) -> String {
    match patch.cable_from(out) {
        Some(c) => format!(
            "{}: CV into {}, trim {}",
            source_name(out),
            control_name(c.to),
            fmt_trim(c.trim)
        ),
        None => format!("{}: no cable, drag to a CV input", source_name(out)),
    }
}

// ---- the layout ---------------------------------------------------------------------------

/// The CV inputs of rear plate `plate`, in the order of their jacks.
pub(super) fn plate_inputs(plate: Plate) -> Vec<ParamRef> {
    plate
        .cv_unit()
        .into_iter()
        .flat_map(|(unit, inst)| params::refs_of(unit, inst))
        .collect()
}

/// The instance of the ORB-LFO2000 whose outputs are on `plate`.
fn lfo_inst(plate: Plate) -> Option<u8> {
    plate
        .module()
        .filter(|m| m.kind == ModuleKind::Lfo)
        .map(|m| m.inst)
}

/// A CV input's cell in the strip: the jack, the trim knob and the label under both.
const CELL_W: f32 = 64.0;
const ROW_H: f32 = 32.0;
/// The strip's title row, its foot and its margins at the sides of the plate.
const STRIP_HEAD: f32 = 14.0;
const STRIP_FOOT: f32 = 6.0;
const STRIP_SIDE: f32 = 22.0;
/// The jack's and the trim knob's places in a cell, and the jack's radius.
const JACK_DX: f32 = 24.0;
const TRIM_DX: f32 = 16.0;
const JACK_R: f32 = 6.0;
/// The radius of the glow of a jack that can take the cable in the hand (the tests count them).
pub(super) const LIGHT_R: f32 = JACK_R + 5.0;
/// The radius of the hole of a CV jack (the tests count them).
pub(super) const HOLE_R: f32 = 2.2;
/// The trim knob's size.
const TRIM_SIZE: f32 = 15.0;
/// How near a jack the pointer must be to press it, and to drop a cable on it.
const JACK_HIT: f32 = 8.0;
const DROP_RADIUS: f32 = 11.0;

/// The CV inputs in a row of a plate `width` wide.
fn per_row(width: f32) -> usize {
    (((width - 2.0 * STRIP_SIDE) / CELL_W).floor() as usize).max(1)
}

/// The height of the CV strip of `n` inputs on a plate `width` wide.
pub(super) fn strip_height(n: usize, width: f32) -> f32 {
    if n == 0 {
        return 0.0;
    }
    let rows = n.div_ceil(per_row(width));
    STRIP_HEAD + rows as f32 * ROW_H + STRIP_FOOT
}

/// The least height of rear plate `plate` when it is `width` wide: its upper part and its CV
/// strip (0 for the header and the meters). The front's unit grows to it too.
pub(super) fn needed_height(plate: Plate, width: f32) -> f32 {
    plate.upper_min() + strip_height(plate_inputs(plate).len(), width)
}

/// The CV strip of plate `plate` drawn in `r`: its bottom.
pub(super) fn strip_rect(plate: Plate, r: Rect) -> Rect {
    let h = strip_height(plate_inputs(plate).len(), r.width());
    Rect::from_min_max(pos2(r.left(), r.bottom() - h), r.max)
}

/// The part of plate `plate` drawn in `r` above its CV strip.
pub(super) fn upper_rect(plate: Plate, r: Rect) -> Rect {
    Rect::from_min_max(r.min, pos2(r.right(), strip_rect(plate, r).top()))
}

/// Where the jack of the `k`-th input of a strip is.
fn input_pos(strip: Rect, k: usize) -> Pos2 {
    let n = per_row(strip.width());
    let (row, col) = (k / n, k % n);
    pos2(
        strip.left() + STRIP_SIDE + col as f32 * CELL_W + JACK_DX,
        strip.top() + STRIP_HEAD + row as f32 * ROW_H + 10.0,
    )
}

/// The output groups on ORB-LFO2000's plate: their labels and their first jacks.
const OUT_GROUPS: [(&str, usize); 5] = [
    ("LFO 1 OUT", 0),
    ("LFO 1 INV", 4),
    ("LFO 2 OUT", 8),
    ("LFO 2 INV", 12),
    ("SUM", 16),
];
/// The outputs' spacing, the gap between their groups, and where the first is.
const OUT_DX: f32 = 26.0;
const OUT_GAP: f32 = 20.0;
const OUT_LEFT: f32 = 130.0;

/// Where output `out` is on ORB-LFO2000's plate, whose upper part is `upper`.
fn output_pos(upper: Rect, out: CvOutput) -> Pos2 {
    let i = out.index();
    let group = (i / CvOutput::JACKS).min(4);
    pos2(
        upper.left() + OUT_LEFT + i as f32 * OUT_DX + group as f32 * OUT_GAP,
        upper.center().y + 8.0,
    )
}

// ---- drawing and interaction --------------------------------------------------------------

/// The pointer in the coordinates of `ui`'s layer (the zoomed rack's).
fn pointer(ui: &Ui) -> Option<Pos2> {
    let p = ui.input(|i| i.pointer.latest_pos())?;
    Some(match ui.ctx().layer_transform_from_global(ui.layer_id()) {
        Some(t) => t * p,
        None => p,
    })
}

/// A CV jack: a nut (cream for an output, steel for an input), the socket and its hole.
fn jack_art(p: &Painter, c: Pos2, output: bool) {
    let nut = if output {
        Color32::from_rgb(0xc8, 0xbc, 0x98)
    } else {
        Color32::from_rgb(0x8c, 0x8e, 0x92)
    };
    p.circle_filled(c, JACK_R, nut);
    p.circle_filled(c, JACK_R - 1.5, Color32::from_rgb(0x2a, 0x2b, 0x2e));
    p.circle_filled(c, HOLE_R, Color32::BLACK);
}

/// The light around a jack a cable in the hand can go to (brighter under the pointer).
fn jack_light(p: &Painter, c: Pos2, hot: bool) {
    let a = if hot { 1.0 } else { 0.55 };
    p.circle_filled(c, LIGHT_R, LIT.gamma_multiply(0.18 * a));
    p.circle_stroke(c, JACK_R + 2.5, Stroke::new(1.5, LIT.gamma_multiply(a)));
}

/// The strip's recessed panel and its title.
fn strip_art(p: &Painter, strip: Rect, title: &str) {
    let panel = Rect::from_min_max(
        pos2(strip.left() + 16.0, strip.top() + 2.0),
        pos2(strip.right() - 16.0, strip.bottom() - 4.0),
    );
    p.rect_filled(panel, 3.0, Color32::from_black_alpha(70));
    p.rect_stroke(panel, 3.0, Stroke::new(1.0, PLATE_EDGE), StrokeKind::Inside);
    p.text(
        panel.left_top() + vec2(6.0, 2.0),
        Align2::LEFT_TOP,
        title,
        FontId::proportional(8.0),
        CREAM,
    );
}

/// What a jack's press or menu asks for.
enum Act {
    Grab(Jack),
    Disconnect(Jack),
}

/// Draws the CV sections of the rear plates in `plates` (the inputs' strips with their trims,
/// the LFOs' outputs) and handles their jacks and knobs. Returns whether the cables changed.
pub(super) fn jacks_ui(ui: &mut Ui, rack: &mut MasterRack, plates: &[(Plate, Rect)]) -> bool {
    let mut changed = false;
    rack.cv.sync_colors(&rack.settings.cv);
    let p = ui.painter().clone();
    let hover = pointer(ui);
    let grab = rack.cv.grab;
    let mut jacks = Vec::new();
    let mut acts = Vec::new();
    for &(plate, r) in plates {
        let inputs = plate_inputs(plate);
        if inputs.is_empty() {
            continue;
        }
        if let Some(inst) = lfo_inst(plate) {
            let upper = upper_rect(plate, r);
            outputs_art(&p, upper);
            for out in CvOutput::all() {
                let from = CvSource::new(inst, out).expect("an instance of the patch");
                jacks.push((Jack::Out(from), output_pos(upper, out)));
            }
        }
        let strip = strip_rect(plate, r);
        strip_art(&p, strip, "CV INPUT");
        for (k, &id) in inputs.iter().enumerate() {
            let c = input_pos(strip, k);
            p.text(
                c + vec2(TRIM_DX / 2.0, JACK_R + 2.0),
                Align2::CENTER_TOP,
                id.param().label,
                FontId::proportional(7.5),
                LABEL,
            );
            changed |= trim_knob(ui, rack, id, c + vec2(TRIM_DX, 0.0));
            jacks.push((Jack::In(id), c));
        }
    }
    for &(jack, c) in &jacks {
        jack_art(&p, c, jack.is_output());
        if let Some(g) = grab
            && accepts(&rack.settings.cv, g, jack)
        {
            let hot = hover.is_some_and(|h| h.distance(c) <= DROP_RADIUS);
            jack_light(&p, c, hot);
        }
        let key = match jack {
            Jack::Out(o) => o.key(),
            Jack::In(id) => id.key(),
        };
        let resp = ui.interact(
            Rect::from_center_size(c, Vec2::splat(2.0 * JACK_HIT)),
            egui::Id::unique(("master_rack_cv_jack", key)),
            Sense::click_and_drag(),
        );
        if resp.drag_started_by(PointerButton::Primary) && grab.is_none() {
            acts.push(Act::Grab(jack));
        }
        let patch = &rack.settings.cv;
        let plugged = cable_at(patch, jack).is_some();
        resp.context_menu(|ui| {
            if ui
                .add_enabled(plugged, egui::Button::new("Disconnect"))
                .clicked()
            {
                acts.push(Act::Disconnect(jack));
                ui.close();
            }
        });
        if rack.cv.grab.is_none() {
            let tip = match jack {
                Jack::Out(o) => output_tip(patch, o),
                Jack::In(id) => input_tip(patch, &rack.cv, id),
            };
            resp.on_hover_text(format!(
                "{tip}\nDrag: patch or move. Right click: Disconnect."
            ));
        }
    }
    rack.cv.jacks = jacks;
    for act in acts {
        match act {
            Act::Grab(jack) => rack.cv.grab = Some(grab_of(rack, jack)),
            Act::Disconnect(jack) => {
                changed |= rack.cv.disconnect(&mut rack.settings.cv, jack);
            }
        }
    }
    changed
}

fn grab_of(rack: &MasterRack, jack: Jack) -> Grab {
    grab(&rack.settings.cv, jack)
}

/// ORB-LFO2000's output groups: a well around each, its label, and the jacks' numbers.
fn outputs_art(p: &Painter, upper: Rect) {
    let first = output_pos(upper, CvOutput::all().next().expect("17 outputs"));
    p.text(
        first + vec2(-OUT_DX / 2.0, -34.0),
        Align2::LEFT_BOTTOM,
        "CV OUTPUT",
        FontId::proportional(9.0),
        CREAM,
    );
    for (k, &(label, start)) in OUT_GROUPS.iter().enumerate() {
        let end = OUT_GROUPS.get(k + 1).map_or(CvOutput::COUNT, |g| g.1);
        let a = output_pos(upper, CvOutput::from_index(start).expect("an output"));
        let b = output_pos(upper, CvOutput::from_index(end - 1).expect("an output"));
        let well = Rect::from_min_max(a + vec2(-12.0, -12.0), b + vec2(12.0, 20.0));
        p.rect_stroke(well, 3.0, Stroke::new(1.0, PLATE_EDGE), StrokeKind::Inside);
        p.text(
            pos2(well.center().x, well.top() - 3.0),
            Align2::CENTER_BOTTOM,
            label,
            FontId::proportional(8.0),
            CREAM,
        );
        for i in start..end {
            let c = output_pos(upper, CvOutput::from_index(i).expect("an output"));
            let n = if i == 16 {
                "1+2".to_string()
            } else {
                (i % 4 + 1).to_string()
            };
            p.text(
                c + vec2(0.0, JACK_R + 2.0),
                Align2::CENTER_TOP,
                n,
                FontId::proportional(7.5),
                LABEL,
            );
        }
    }
}

/// The small trim knob of `id`'s input at `c`: drag up or down (Shift: fine), the wheel, a
/// double click for 50 %. True when the trim of a plugged cable changed.
fn trim_knob(ui: &mut Ui, rack: &mut MasterRack, id: ParamRef, c: Pos2) -> bool {
    let rect = Rect::from_center_size(c, Vec2::splat(TRIM_SIZE));
    let resp = ui.interact(
        rect,
        egui::Id::unique(("master_rack_cv_trim", id.key())),
        Sense::click_and_drag(),
    );
    let before = rack.cv.trim(&rack.settings.cv, id);
    let mut t = (before + 1.0) / 2.0;
    let fine = ui.input(|i| i.modifiers.shift);
    if resp.dragged() {
        t -= resp.drag_delta().y * if fine { 1.0 / 800.0 } else { 1.0 / 160.0 };
    }
    if resp.hovered() {
        let wheel = ui.input(|i| i.smooth_scroll_delta.y);
        if wheel != 0.0 {
            t += wheel * if fine { 0.0004 } else { 0.0016 };
            ui.input_mut(|i| i.smooth_scroll_delta = Vec2::ZERO);
        }
    }
    let mut trim = (t.clamp(0.0, 1.0) * 2.0 - 1.0).clamp(-1.0, 1.0);
    if resp.double_clicked() {
        trim = CV_DEFAULT_TRIM;
    }
    let mut changed = false;
    if trim != before {
        changed = rack.cv.set_trim(&mut rack.settings.cv, id, trim);
    }
    let texture = rack.texture;
    let now = rack.cv.trim(&rack.settings.cv, id);
    // the zero mark at the top
    ui.painter().line_segment(
        [
            c - vec2(0.0, TRIM_SIZE / 2.0 + 2.5),
            c - vec2(0.0, TRIM_SIZE / 2.0),
        ],
        Stroke::new(1.0, LABEL),
    );
    paint_knob_art(ui, texture, rect, (now + 1.0) / 2.0);
    resp.on_hover_text(format!(
        "Trim of the CV into {}: {}\nDrag or wheel: turn. Shift: fine. Double click: +50%.",
        control_name(id),
        fmt_trim(now)
    ));
    changed
}

/// Draws the CV cables over the audio cables (each swinging as `swing` gives for its slot),
/// the cable in the hand following the pointer, and drops it when the button is let go.
/// Returns whether the cables changed.
pub(super) fn cables_ui(
    ui: &mut Ui,
    rack: &mut MasterRack,
    swing: impl Fn(usize) -> Swing,
) -> bool {
    let held = rack.cv.grab.and_then(|g| g.moving);
    for (slot, c) in rack.settings.cv.slots().iter().enumerate() {
        let Some(c) = c else { continue };
        let (out, inp) = (Jack::Out(c.from), Jack::In(c.to));
        if held == Some(out) || held == Some(inp) {
            continue;
        }
        let (Some(a), Some(b)) = (rack.cv.pos(out), rack.cv.pos(inp)) else {
            continue;
        };
        back::cable(ui, a, b, rack.cv.color(c.from), swing(slot), CV_CABLE_SCALE);
    }
    let Some(g) = rack.cv.grab else {
        return false;
    };
    let at = pointer(ui);
    if let (Some(a), Some(b)) = (rack.cv.pos(g.fixed), at) {
        let color = match (g.moving, g.fixed) {
            (Some(_), _) => {
                cable_at(&rack.settings.cv, g.fixed).map_or(CV_COLORS[0], |c| rack.cv.color(c.from))
            }
            (None, _) => CV_COLORS[rack.cv.next_color as usize % CV_COLORS.len()],
        };
        back::cable(ui, a, b, color, Swing::default(), CV_CABLE_SCALE);
    }
    ui.ctx().request_repaint();
    if ui.input(|i| i.pointer.primary_down()) {
        return false;
    }
    // let go: plug it where it was dropped
    rack.cv.grab = None;
    let target = at.and_then(|p| rack.cv.jack_at(p));
    rack.cv.drop(&mut rack.settings.cv, g, target)
}

#[cfg(test)]
mod tests {
    use orb_engine::master_rack::RackPatch;

    use super::super::plate::{UPPER_MIN, plates};
    use super::*;

    fn id(key: &str) -> ParamRef {
        ParamRef::from_key(key).unwrap()
    }

    fn out(i: usize) -> CvSource {
        CvSource::from_index(i).unwrap()
    }

    fn module(kind: ModuleKind, inst: u8) -> Plate {
        Plate::Module(ModuleRef::new(kind, inst))
    }

    /// Every control of the registry has its jack on exactly one plate of the default patch,
    /// and a copy brings the jacks of its instance; the plates of the header, the meters and
    /// MASTER OUT have none, and only an LFO plate has outputs. The mixer's controls
    /// (task-213) have no jack until the UI shows the mixer's front (task-208).
    #[test]
    fn every_control_has_one_jack() {
        let inputs = |patch: &RackPatch| -> Vec<ParamRef> {
            plates(patch).into_iter().flat_map(plate_inputs).collect()
        };
        let mut patch = RackPatch::default();
        let first = inputs(&patch);
        for id in params::ids() {
            let n = first.iter().filter(|&&r| r == ParamRef::first(id)).count();
            let want = usize::from(id.param().unit != Unit::Mixer);
            assert_eq!(n, want, "{}", id.key());
        }
        patch.insert(ModuleKind::Eq, 0).unwrap();
        patch.insert(ModuleKind::Mixer, 0).unwrap();
        let with_copy = inputs(&patch);
        // ORB-EQ1's 38 and SUB CLEAN's 2 (task-235)
        assert_eq!(with_copy.len(), first.len() + 40);
        for id in params::refs_of(Unit::Eq, 1) {
            assert!(with_copy.contains(&id), "{}", id.key());
        }
        for p in [Plate::Header, Plate::Meters, Plate::MasterOut] {
            assert!(plate_inputs(p).is_empty());
        }
        assert_eq!(plate_inputs(Plate::MasterIn).len(), 1);
        assert_eq!(plate_inputs(module(ModuleKind::Lfo, 0)).len(), 19);
        assert_eq!(lfo_inst(module(ModuleKind::Lfo, 2)), Some(2));
        assert_eq!(lfo_inst(module(ModuleKind::Eq, 0)), None);
    }

    #[test]
    fn the_controls_read_well() {
        assert_eq!(control_name(id("eq.band3.freq")), "EQ band 3 freq");
        assert_eq!(control_name(id("eq.band3.gain_db")), "EQ band 3 gain");
        assert_eq!(control_name(id("input.trim_db")), "Input trim");
        assert_eq!(control_name(id("lfo.lfo1.rate_hz")), "LFO 1 rate");
        assert_eq!(control_name(id("lfo.cross")), "LFO cross");
        assert_eq!(control_name(id("eq.low_cut.steep")), "EQ low cut steep");
        assert_eq!(control_name(id("eq.sub_clean.enabled")), "EQ sub clean on");
        assert_eq!(
            control_name(id("eq#2.sub_clean.cutoff_hz")),
            "EQ #2 sub clean cutoff"
        );
        assert_eq!(control_name(id("eq#2.band3.freq")), "EQ #2 band 3 freq");
        assert_eq!(control_name(id("lfo#2.lfo1.rate_hz")), "LFO #2 LFO 1 rate");
        assert_eq!(source_name(out(17)), "ORB-LFO2000 #2 LFO 1 OUT 1");
        let mut patch = RackCvPatch::default();
        let ui_state = PatchUi::default();
        let b3 = id("eq.band3.freq");
        assert!(input_tip(&patch, &ui_state, b3).starts_with("CV into EQ band 3 freq, trim +50%"));
        patch
            .plug(RackCvCable {
                from: out(1),
                to: b3,
                trim: -0.25,
            })
            .unwrap();
        let tip = input_tip(&patch, &ui_state, b3);
        assert_eq!(
            tip,
            "CV into EQ band 3 freq, trim -25%\nCable from LFO 1 OUT 2"
        );
        assert_eq!(
            output_tip(&patch, out(1)),
            "LFO 1 OUT 2: CV into EQ band 3 freq, trim -25%"
        );
    }

    /// A cable is made from an output to an input or the other way, with the input's trim and
    /// a new color each.
    #[test]
    fn a_cable_is_made_both_ways() {
        let mut patch = RackCvPatch::default();
        let mut s = PatchUi::default();
        let b3 = id("eq.band3.freq");
        let g = grab(&patch, Jack::Out(out(0)));
        assert_eq!(g.moving, None);
        assert!(accepts(&patch, g, Jack::In(b3)));
        assert!(
            !accepts(&patch, g, Jack::Out(out(1))),
            "an output to an output"
        );
        assert!(s.drop(&mut patch, g, Some(Jack::In(b3))));
        assert_eq!(patch.cable_into(b3).unwrap().from, out(0));
        assert_eq!(patch.cable_into(b3).unwrap().trim, CV_DEFAULT_TRIM);
        // from an input to an output, with that input's knob turned first
        let lim = id("limiter.ceiling_db");
        assert!(
            !s.set_trim(&mut patch, lim, -0.75),
            "no cable: no sound change"
        );
        let g = grab(&patch, Jack::In(lim));
        assert!(s.drop(&mut patch, g, Some(Jack::Out(out(16)))));
        assert_eq!(patch.cable_from(out(16)).unwrap().trim, -0.75);
        assert_ne!(
            s.color(out(0)),
            s.color(out(16)),
            "each new cable its color"
        );
        // dropped on nothing or on its own jack: nothing
        let g = grab(&patch, Jack::Out(out(2)));
        assert!(!s.drop(&mut patch, g, None));
        assert!(!s.drop(&mut patch, g, Some(Jack::Out(out(2)))));
        assert_eq!(patch.cables().count(), 2);
    }

    /// One cable per jack: a jack with a cable takes no other, and a dragged end only goes to
    /// a free jack.
    #[test]
    fn one_cable_per_jack() {
        let mut patch = RackCvPatch::default();
        let mut s = PatchUi::default();
        let (a, b) = (id("eq.band1.gain_db"), id("eq.band2.gain_db"));
        let g = grab(&patch, Jack::Out(out(0)));
        assert!(s.drop(&mut patch, g, Some(Jack::In(a))));
        let g = grab(&patch, Jack::Out(out(1)));
        assert!(!accepts(&patch, g, Jack::In(a)), "the input is taken");
        assert!(!s.drop(&mut patch, g, Some(Jack::In(a))));
        assert!(s.drop(&mut patch, g, Some(Jack::In(b))));
        // the end of a's cable dropped on b's input (taken) goes back
        let g = grab(&patch, Jack::In(a));
        assert_eq!(g.fixed, Jack::Out(out(0)));
        assert!(!s.drop(&mut patch, g, Some(Jack::In(b))));
        assert_eq!(patch.cable_into(a).unwrap().from, out(0));
        // a new cable from a taken output cannot start: pressing it picks up its end
        assert_eq!(
            grab(&patch, Jack::Out(out(0))).moving,
            Some(Jack::Out(out(0)))
        );
        assert_eq!(patch.cables().count(), 2);
    }

    /// A plugged end moves to a free jack of its kind (the output keeps the trim and the
    /// color; a moved input takes its new knob's trim), and dropped on nothing it is pulled
    /// out, its trim kept on its knob.
    #[test]
    fn an_end_moves_or_comes_out() {
        let mut patch = RackCvPatch::default();
        let mut s = PatchUi::default();
        let (a, b) = (id("vinyl.wow"), id("vinyl.mix"));
        s.set_trim(&mut patch, a, 0.3);
        s.set_trim(&mut patch, b, -0.6);
        let g = grab(&patch, Jack::Out(out(3)));
        assert!(s.drop(&mut patch, g, Some(Jack::In(a))));
        let color = s.color(out(3));
        // the output end to output 9
        let g = grab(&patch, Jack::Out(out(3)));
        assert!(s.drop(&mut patch, g, Some(Jack::Out(out(9)))));
        let c = patch.cable_into(a).unwrap();
        assert_eq!((c.from, c.trim), (out(9), 0.3));
        assert_eq!(s.color(out(9)), color);
        assert!(patch.cable_from(out(3)).is_none());
        // the input end to b: b's knob
        let g = grab(&patch, Jack::In(a));
        assert!(s.drop(&mut patch, g, Some(Jack::In(b))));
        let c = patch.cable_from(out(9)).unwrap();
        assert_eq!((c.to, c.trim), (b, -0.6));
        // turning the knob turns the cable
        assert!(s.set_trim(&mut patch, b, 1.0));
        assert_eq!(patch.cable_into(b).unwrap().trim, 1.0);
        // pulled out by dropping it on nothing
        let g = grab(&patch, Jack::In(b));
        assert!(s.drop(&mut patch, g, None));
        assert!(patch.is_empty());
        assert_eq!(s.trim(&patch, b), 1.0, "the knob keeps the trim");
        // Disconnect
        let g = grab(&patch, Jack::Out(out(0)));
        assert!(s.drop(&mut patch, g, Some(Jack::In(a))));
        assert!(s.disconnect(&mut patch, Jack::In(a)));
        assert!(!s.disconnect(&mut patch, Jack::In(a)));
        assert!(patch.is_empty());
    }

    /// Each instance keeps its own trims, and a module taken out leaves the default ones.
    #[test]
    fn the_trims_are_the_instances() {
        let mut patch = RackCvPatch::default();
        let mut s = PatchUi::default();
        let (a, b) = (id("eq.band3.freq"), id("eq#2.band3.freq"));
        s.set_trim(&mut patch, a, 0.25);
        s.set_trim(&mut patch, b, -1.0);
        assert_eq!((s.trim(&patch, a), s.trim(&patch, b)), (0.25, -1.0));
        s.grab = Some(grab(&patch, Jack::In(b)));
        s.forget(ModuleRef::new(ModuleKind::Eq, 1));
        assert_eq!(s.grab, None);
        assert_eq!(
            (s.trim(&patch, a), s.trim(&patch, b)),
            (0.25, CV_DEFAULT_TRIM)
        );
    }

    /// The strip grows a row at a time, and a plate's part above it keeps its least height.
    #[test]
    fn the_strips_wrap_into_rows() {
        let w = 880.0;
        assert_eq!(per_row(w), 13);
        assert_eq!(strip_height(0, w), 0.0);
        assert_eq!(strip_height(13, w), STRIP_HEAD + ROW_H + STRIP_FOOT);
        assert_eq!(strip_height(14, w), STRIP_HEAD + 2.0 * ROW_H + STRIP_FOOT);
        let eq = module(ModuleKind::Eq, 0);
        // ORB-EQ1's 40 jacks (SUB CLEAN's 2 among them, task-235): four rows
        assert_eq!(strip_height(40, w), STRIP_HEAD + 4.0 * ROW_H + STRIP_FOOT);
        assert_eq!(needed_height(eq, w), UPPER_MIN + strip_height(40, w));
        assert_eq!(needed_height(Plate::Header, w), 0.0);
        let r = Rect::from_min_size(Pos2::ZERO, vec2(w, 300.0));
        assert_eq!(upper_rect(eq, r).height(), 300.0 - strip_height(40, w));
        // the cells stay inside the plate's strip
        let strip = strip_rect(eq, r);
        for k in 0..40 {
            let c = input_pos(strip, k);
            assert!(strip.contains(c) && c.x + TRIM_DX + TRIM_SIZE / 2.0 < strip.right() - 16.0);
        }
    }
}
