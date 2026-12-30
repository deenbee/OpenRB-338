//! The CV patching on the back of the Master Rack (task-196). Each unit's rear plate has a CV
//! INPUT strip at its bottom (MASTER IN's one input is in its audio jacks' row instead,
//! task-265): one small jack per control of the parameter registry (in the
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
//!
//! The audio cables (task-208) are patched with the same hand: the stereo jacks of the patch's
//! ports (MASTER IN's three outputs, MASTER OUT's input, every module's ports; both jacks of a
//! pair take the drag) are `Jack::AudioOut` and `Jack::AudioIn`, and a cable is a cable of
//! `RackPatch` (`connect`, `disconnect`): one per port at both ends, from an output to an
//! input. A free input that would close a loop takes no cable: while a cable is in the hand it
//! is ringed in red instead of lit, and a cable dropped on it is refused with the reason in the
//! status bar (`MasterRack::notice`). The fixed cables (ReBirth into MASTER IN, MASTER OUT to
//! the audio output and to the meters) are not patched.

use eframe::egui::{
    self, Align2, Color32, FontId, Painter, PointerButton, Pos2, Rect, Sense, Stroke, StrokeKind,
    Ui, Vec2, pos2, vec2,
};
use orb_engine::master_rack::params::{self, ParamRef, Unit};
use orb_engine::master_rack::{
    CV_DEFAULT_TRIM, CvOutput, CvSource, MASTER_IN_KEY808, MASTER_IN_KEY909, ModuleKind, ModuleRef,
    PatchError, PortRef, RackCvCable, RackCvPatch, RackSettings, SPLITTER_OUT_B,
};

use super::back::{self, Swing};
use super::lfo::source_name;
use super::plate::{Plate, module_name};
use super::{CREAM, LABEL, MasterRack, PLATE_EDGE, paint_knob_art};
use crate::rack_file::{Cable, CableColor, CableColors, CableShade, RackCvTrims};

/// A jack on the back: a CV output of an ORB-LFO2000 or the CV input of a control, each of its
/// instance, or an audio port of the patch (both jacks of its stereo pair).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Jack {
    Out(CvSource),
    In(ParamRef),
    AudioOut(PortRef),
    AudioIn(PortRef),
}

impl Jack {
    fn is_output(self) -> bool {
        matches!(self, Jack::Out(_) | Jack::AudioOut(_))
    }

    pub(super) fn is_audio(self) -> bool {
        matches!(self, Jack::AudioOut(_) | Jack::AudioIn(_))
    }
}

/// Whether a jack can take the cable in the hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fit {
    /// A free jack of the other end's kind (or the jack the end was picked up from).
    Takes,
    /// A free audio jack of the right kind where the cable would close a loop.
    Loop,
    /// A taken jack, or one of the wrong kind.
    No,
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

/// The size of a CV cable's plugs against an audio cable's (they fit the small jacks), and
/// the thickness of its line (a bit thinner than the plugs, 0.4, task-239): the `scale` and
/// `line` of [`back::cable`].
const CV_CABLE_SCALE: (f32, f32) = (0.6, 0.4);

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
    /// The colors the user chose, audio and CV.
    pub(super) chosen: CableColors,
    /// The cable the right click's menu on the back is for.
    pub(super) menu: Option<Cable>,
    /// The cables as last drawn on the back, bottom to top.
    pub(super) leads: Vec<back::Lead>,
    /// The automatic color of the cable in each output's slot (an index into [`CV_COLORS`]).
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
            chosen: CableColors::default(),
            menu: None,
            leads: Vec::new(),
            colors: [None; CvSource::COUNT],
            next_color: 0,
            grab: None,
            jacks: Vec::new(),
        }
    }
}

/// The CV cable plugged into `jack` (none for an audio jack).
fn cable_at(patch: &RackCvPatch, jack: Jack) -> Option<RackCvCable> {
    match jack {
        Jack::Out(o) => patch.cable_from(o),
        Jack::In(id) => patch.cable_into(id),
        Jack::AudioOut(_) | Jack::AudioIn(_) => None,
    }
}

/// The jack at the other end of `jack`'s cable, if it has one.
pub(super) fn other_end(s: &RackSettings, jack: Jack) -> Option<Jack> {
    match jack {
        Jack::Out(o) => s.cv.cable_from(o)?.to.param().map(Jack::In),
        Jack::In(id) => s.cv.cable_into(id).map(|c| Jack::Out(c.from)),
        Jack::AudioOut(p) => s.patch.target(p).map(Jack::AudioIn),
        Jack::AudioIn(p) => s.patch.source(p).map(Jack::AudioOut),
    }
}

/// The patch's cable plugged into `jack`.
pub(super) fn cable_of(s: &RackSettings, jack: Jack) -> Option<Cable> {
    match jack {
        Jack::Out(_) | Jack::In(_) => Cable::cv(cable_at(&s.cv, jack)?),
        Jack::AudioOut(p) => s.patch.target(p).map(|to| Cable::Audio(p, to)),
        Jack::AudioIn(p) => s.patch.source(p).map(|from| Cable::Audio(from, p)),
    }
}

/// Picks up `jack`: the end of its cable if it has one, else a new cable from it.
pub(super) fn grab(s: &RackSettings, jack: Jack) -> Grab {
    match other_end(s, jack) {
        Some(fixed) => Grab {
            fixed,
            moving: Some(jack),
        },
        None => Grab {
            fixed: jack,
            moving: None,
        },
    }
}

/// The output and the input of an audio cable between `a` and `b` (one of each).
fn audio_ends(a: Jack, b: Jack) -> Option<(PortRef, PortRef)> {
    match (a, b) {
        (Jack::AudioOut(o), Jack::AudioIn(i)) | (Jack::AudioIn(i), Jack::AudioOut(o)) => {
            Some((o, i))
        }
        _ => None,
    }
}

/// Pulls the audio cable of `jack` out of `patch`; the input it came out of.
fn unplug_audio(patch: &mut orb_engine::master_rack::RackPatch, jack: Jack) -> Option<PortRef> {
    match jack {
        Jack::AudioOut(p) => patch.disconnect_output(p),
        Jack::AudioIn(p) => patch.disconnect(p).map(|_| p),
        _ => None,
    }
}

/// Whether the cable end in the hand can be plugged into `jack`: a free jack of the same
/// signal and the other kind than the fixed end (or the jack it was picked up from), and for
/// audio one where the cable closes no loop (the cable in the hand taken out first).
pub(super) fn fit(s: &RackSettings, g: Grab, jack: Jack) -> Fit {
    if g.moving == Some(jack) {
        return Fit::Takes;
    }
    if jack.is_audio() != g.fixed.is_audio()
        || jack.is_output() == g.fixed.is_output()
        || other_end(s, jack).is_some()
    {
        return Fit::No;
    }
    let Some((from, to)) = audio_ends(g.fixed, jack) else {
        return Fit::Takes;
    };
    let mut patch = s.patch;
    if let Some(m) = g.moving {
        unplug_audio(&mut patch, m);
    }
    match patch.connect(from, to) {
        Ok(()) => Fit::Takes,
        Err(PatchError::Cycle) => Fit::Loop,
        Err(_) => Fit::No,
    }
}

/// Whether the cable end in the hand can be plugged into `jack` ([`fit`]).
pub(super) fn accepts(s: &RackSettings, g: Grab, jack: Jack) -> bool {
    fit(s, g, jack) == Fit::Takes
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
            if let Some(to) = c.to.param() {
                self.keep(to, c.trim);
            }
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
        if m.kind == ModuleKind::Ext {
            self.trims.forget_ext(m.inst);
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
        if let Some(to) = c.to.param() {
            self.keep(to, c.trim);
        }
        self.colors[c.from.index()] = None;
    }

    /// Plugs a cable from `out` into `to` with the trim of `to`'s knob.
    fn plug(&mut self, patch: &mut RackCvPatch, out: CvSource, to: ParamRef) -> bool {
        let trim = self.kept(to);
        patch
            .plug(RackCvCable {
                from: out,
                to: to.into(),
                trim,
            })
            .is_ok()
    }

    /// Drops the cable end in the hand on `target` (`None`: on no jack). True when the cables
    /// changed. A moved end takes its cable's chosen color along, and a cable that goes into or
    /// out of an ORB-ClassComp's KEY IN turns its KEY.
    pub(super) fn drop(&mut self, s: &mut RackSettings, g: Grab, target: Option<Jack>) -> bool {
        let old = g.moving.and_then(|m| cable_of(s, m));
        let before = s.patch;
        let changed = self.plug_or_pull(s, g, target);
        s.follow_key_ins(&before);
        if changed {
            let new = target.and_then(|t| cable_of(s, t));
            if let (Some(old), Some(new)) = (old, new) {
                self.chosen.moved(old, new);
            }
            self.chosen.retain(s);
        }
        changed
    }

    /// The cables' part of [`Self::drop`].
    fn plug_or_pull(&mut self, s: &mut RackSettings, g: Grab, target: Option<Jack>) -> bool {
        let valid = target.filter(|&t| accepts(s, g, t));
        if g.fixed.is_audio() {
            return drop_audio(&mut s.patch, g, target, valid);
        }
        let patch = &mut s.cv;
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
    pub(super) fn disconnect(&mut self, s: &mut RackSettings, jack: Jack) -> bool {
        let before = s.patch;
        let changed = self.pull(s, jack);
        s.follow_key_ins(&before);
        self.chosen.retain(s);
        changed
    }

    fn pull(&mut self, s: &mut RackSettings, jack: Jack) -> bool {
        if jack.is_audio() {
            return unplug_audio(&mut s.patch, jack).is_some();
        }
        let patch = &mut s.cv;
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

    /// The color of the CV cable `c`: the chosen one, else the automatic one of its output.
    pub(super) fn color(&self, c: RackCvCable) -> Color32 {
        match Cable::cv(c).and_then(|c| self.chosen.get(c)) {
            Some(color) => color.color32(),
            None => self.auto_color(c.from),
        }
    }

    /// The automatic color of the cable out of `out`.
    fn auto_color(&self, out: CvSource) -> Color32 {
        CV_COLORS[self.colors[out.index()].unwrap_or(0) as usize % CV_COLORS.len()]
    }

    /// Where `jack` was drawn (an audio port: its L jack).
    pub(super) fn pos(&self, jack: Jack) -> Option<Pos2> {
        self.jacks.iter().find(|(j, _)| *j == jack).map(|&(_, p)| p)
    }

    /// Where the jacks of `jack` were drawn: one for CV, L and R for audio.
    fn places(&self, jack: Jack) -> impl Iterator<Item = Pos2> + '_ {
        self.jacks
            .iter()
            .filter(move |(j, _)| *j == jack)
            .map(|&(_, p)| p)
    }

    /// The jack drawn nearest `p`, within [`DROP_RADIUS`] ([`AUDIO_DROP_RADIUS`] for audio).
    pub(super) fn jack_at(&self, p: Pos2) -> Option<Jack> {
        self.jacks
            .iter()
            .map(|&(j, c)| (j, c.distance(p)))
            .filter(|&(j, d)| d <= drop_radius(j))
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

/// [`PatchUi::drop`] of an audio cable end, `valid` the target when it takes it.
fn drop_audio(
    patch: &mut orb_engine::master_rack::RackPatch,
    g: Grab,
    target: Option<Jack>,
    valid: Option<Jack>,
) -> bool {
    let plug = |patch: &mut orb_engine::master_rack::RackPatch, t: Jack| {
        audio_ends(g.fixed, t).is_some_and(|(from, to)| patch.connect(from, to).is_ok())
    };
    match (g.moving, valid) {
        // a new cable dropped on a free input or output where it closes no loop
        (None, Some(t)) => plug(patch, t),
        (None, None) => false,
        // a plugged end put back where it was
        (Some(m), Some(t)) if m == t => false,
        // a plugged end moved to another free jack of its kind
        (Some(m), Some(t)) => {
            let before = *patch;
            unplug_audio(patch, m);
            if !plug(patch, t) {
                // cannot happen (`fit` tried the same cable); should it, nothing changes
                debug_assert!(false, "a moved audio cable end was refused: {m:?} to {t:?}");
                *patch = before;
                return false;
            }
            true
        }
        // a plugged end dropped on nothing is pulled out; on a jack that cannot take it, it
        // goes back
        (Some(m), None) => target.is_none() && unplug_audio(patch, m).is_some(),
    }
}

// ---- the audio ports' names ---------------------------------------------------------------

/// The name of an audio port on its plate's back: `MIX OUT`, `OUT A`, `IN 3`, `AUDIO IN`.
pub(super) fn port_label(p: PortRef, output: bool) -> String {
    let label = match (p.module.kind, output) {
        (ModuleKind::MasterIn, true) => match p.port {
            MASTER_IN_KEY808 => "808 KEY OUT",
            MASTER_IN_KEY909 => "909 KEY OUT",
            _ => "MIX OUT",
        },
        (ModuleKind::Splitter, true) => {
            if p.port == SPLITTER_OUT_B {
                "OUT B"
            } else {
                "OUT A"
            }
        }
        (ModuleKind::Mixer, false) => return format!("IN {}", p.port + 1),
        (_, false) if p.is_key() => "KEY IN",
        (_, true) => "AUDIO OUT",
        (_, false) => "AUDIO IN",
    };
    label.to_string()
}

/// An audio port by its module and its name: `ORB-EQ1 #2 AUDIO IN`.
pub(super) fn port_name(p: PortRef, output: bool) -> String {
    format!("{} {}", module_name(p.module), port_label(p, output))
}

/// The text of an audio jack's tooltip: where its cable goes or comes from.
pub(super) fn audio_tip(s: &RackSettings, jack: Jack) -> String {
    let tip = cable_tip(s, jack);
    match jack {
        Jack::AudioIn(p) if p.is_key() => {
            tip + "\nThe compressor listens to it (KEY on IN) and does not play it."
        }
        _ => tip,
    }
}

fn cable_tip(s: &RackSettings, jack: Jack) -> String {
    match jack {
        // a machine's says where the machine is heard, as its light on the front
        Jack::AudioOut(p) if p.module.kind == ModuleKind::Machine => {
            super::machine::light_tip(s, p.module.inst)
        }
        Jack::AudioOut(p) => match s.patch.target(p) {
            Some(to) => format!("{}: audio to {}", port_name(p, true), port_name(to, false)),
            None => format!("{}: no cable, drag to an audio input", port_name(p, true)),
        },
        Jack::AudioIn(p) => match s.patch.source(p) {
            Some(from) => format!(
                "{}: audio from {}",
                port_name(p, false),
                port_name(from, true)
            ),
            None => format!(
                "{}: no cable, drag here from an audio output",
                port_name(p, false)
            ),
        },
        _ => String::new(),
    }
}

/// What the status bar says of a cable refused because it would close a loop.
pub(super) fn loop_notice(g: Grab, target: Jack) -> String {
    match audio_ends(g.fixed, target) {
        Some((from, to)) => format!(
            "Not patched: {} to {} would close a loop",
            port_name(from, true),
            port_name(to, false)
        ),
        None => String::new(),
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
        Unit::Compressor => "ORB-VCA200",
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
            c.to.param()
                .map_or_else(|| "a third-party module".into(), control_name),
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
/// The same for an audio jack (radius [`back::AUDIO_JACK_R`]; the pair's jacks are 30 apart).
const AUDIO_JACK_HIT: f32 = 10.0;
const AUDIO_DROP_RADIUS: f32 = 14.0;
/// The radius of the glow of an audio jack that can take the cable in the hand, and of the red
/// ring of one where it would close a loop (the tests count them).
pub(super) const AUDIO_LIGHT_R: f32 = back::AUDIO_JACK_R + 5.0;
pub(super) const LOOP_R: f32 = back::AUDIO_JACK_R + 3.0;
/// The ring of a jack where the cable in the hand would close a loop.
pub(super) const LOOP_RED: Color32 = Color32::from_rgb(0xf0, 0x4c, 0x3c);

fn drop_radius(j: Jack) -> f32 {
    if j.is_audio() {
        AUDIO_DROP_RADIUS
    } else {
        DROP_RADIUS
    }
}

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

/// The CV inputs in the strip of `plate`: all of them, but none on MASTER IN, whose two are in
/// the audio jacks' row ([`row_input_pos`]).
fn strip_count(plate: Plate) -> usize {
    match plate {
        Plate::MasterIn => 0,
        _ => plate_inputs(plate).len(),
    }
}

/// The least height of rear plate `plate` when it is `width` wide: its upper part and its CV
/// strip (0 for the header and the meters). The front's unit grows to it too.
pub(super) fn needed_height(plate: Plate, width: f32) -> f32 {
    plate.upper_min() + strip_height(strip_count(plate), width)
}

/// The CV strip of plate `plate` drawn in `r`: its bottom.
pub(super) fn strip_rect(plate: Plate, r: Rect) -> Rect {
    let h = strip_height(strip_count(plate), r.width());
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

/// How far left of the middle of the AUDIO IN jacks the middle of MASTER IN's last CV input is,
/// the jack and its trim pot [`TRIM_DX`] apart around it.
const ROW_CELL_DX: f32 = 62.0;
/// The width of each of MASTER IN's CV inputs in the audio jacks' row.
const ROW_CELL_W: f32 = 48.0;

/// Where the jack of MASTER IN's `k`-th CV input of `n` is on its plate's upper part `upper`:
/// in the audio jacks' row, side by side at the left of AUDIO IN.
fn row_input_pos(upper: Rect, k: usize, n: usize) -> Pos2 {
    let after = (n - 1 - k) as f32 * ROW_CELL_W;
    pos2(
        upper.left() + upper.width() * back::IN_X - ROW_CELL_DX - after - TRIM_DX / 2.0,
        upper.center().y + 6.0,
    )
}

/// The heading and the recess of MASTER IN's `n` CV inputs.
fn row_input_art(p: &Painter, upper: Rect, n: usize) {
    let first = row_input_pos(upper, 0, n);
    let last = row_input_pos(upper, n - 1, n);
    let mid = first.lerp(last, 0.5) + vec2(TRIM_DX / 2.0, 0.0);
    p.text(
        mid - vec2(0.0, 22.0),
        Align2::CENTER_BOTTOM,
        "CV INPUT",
        FontId::proportional(8.0),
        CREAM,
    );
    let width = n as f32 * ROW_CELL_W;
    let well = Rect::from_center_size(mid + vec2(0.0, 2.0), vec2(width, 40.0));
    p.rect_stroke(well, 3.0, Stroke::new(1.0, PLATE_EDGE), StrokeKind::Inside);
}

/// The output groups on ORB-LFO2000's plate: their labels and their first jacks.
const OUT_GROUPS: [(&str, usize); 5] = [
    ("LFO 1 OUT", 0),
    ("LFO 1 INV", 4),
    ("LFO 2 OUT", 8),
    ("LFO 2 INV", 12),
    ("SUM", 16),
];
/// The outputs' spacing, the gap between their groups, and where the first is: as far right as
/// the serial sticker allows (outputs are at the right of a plate).
const OUT_DX: f32 = 26.0;
const OUT_GAP: f32 = 20.0;
const OUT_LEFT: f32 = 210.0;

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
pub(super) fn pointer(ui: &Ui) -> Option<Pos2> {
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

/// The light around a jack a cable in the hand can go to (brighter under the pointer); `jack_r`
/// is the jack's radius and `light_r` the glow's.
fn jack_light(p: &Painter, c: Pos2, hot: bool, jack_r: f32, light_r: f32) {
    let a = if hot { 1.0 } else { 0.55 };
    p.circle_filled(c, light_r, LIT.gamma_multiply(0.18 * a));
    p.circle_stroke(c, jack_r + 2.5, Stroke::new(1.5, LIT.gamma_multiply(a)));
}

/// The red ring of a free audio jack where the cable in the hand would close a loop (stronger
/// under the pointer).
fn loop_ring(p: &Painter, c: Pos2, hot: bool) {
    let a = if hot { 1.0 } else { 0.6 };
    p.circle_stroke(c, LOOP_R, Stroke::new(2.0, LOOP_RED.gamma_multiply(a)));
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
    Color(Cable, Option<CableColor>),
}

/// The colors of a cable's menu: the eight by name with their swatch and `Automatic`, the
/// present one marked. The choice made, if one was.
pub(super) fn color_menu(ui: &mut Ui, now: Option<CableColor>) -> Option<Option<CableColor>> {
    let mut choice = None;
    let choices = CableColor::ALL.into_iter().map(Some).chain([None]);
    for color in choices {
        let name = color.map_or("Automatic", CableColor::label);
        // the room for the swatch before the name
        let button = egui::Button::selectable(now == color, format!("       {name}"));
        let resp = ui.add(button.min_size(vec2(120.0, 0.0)));
        if let Some(color) = color {
            let c = pos2(resp.rect.left() + 13.0, resp.rect.center().y);
            let swatch = Rect::from_center_size(c, vec2(14.0, 10.0));
            ui.painter().rect_filled(swatch, 2.0, color.color32());
        }
        if resp.clicked() {
            choice = Some(color);
            ui.close();
        }
    }
    choice
}

/// A jack's right click menu: the colors of its cable, if it has one, and Disconnect.
fn jack_menu(
    ui: &mut Ui,
    jack: Jack,
    cable: Option<(Cable, Option<CableColor>)>,
    acts: &mut Vec<Act>,
) {
    if let Some((cable, now)) = cable {
        if let Some(color) = color_menu(ui, now) {
            acts.push(Act::Color(cable, color));
        }
        ui.separator();
    }
    if ui
        .add_enabled(cable.is_some(), egui::Button::new("Disconnect"))
        .clicked()
    {
        acts.push(Act::Disconnect(jack));
        ui.close();
    }
}

/// Draws the CV sections of the rear plates in `plates` (the inputs' strips with their trims,
/// the LFOs' outputs) and handles their jacks and knobs, and the audio jacks `audio` (drawn by
/// `back`: each port's L and R jack, `side` 0 and 1). Returns whether the cables changed.
pub(super) fn jacks_ui(
    ui: &mut Ui,
    rack: &mut MasterRack,
    plates: &[(Plate, Rect)],
    audio: &[(Jack, Pos2, u8)],
) -> bool {
    let mut changed = false;
    rack.cv.sync_colors(&rack.settings.cv);
    let p = ui.painter().clone();
    let hover = pointer(ui);
    let grab = rack.cv.grab;
    let mut jacks = Vec::new();
    let mut acts = Vec::new();
    for &(jack, c, side) in audio {
        if let Some(g) = grab {
            let hot = hover.is_some_and(|h| h.distance(c) <= AUDIO_DROP_RADIUS);
            match fit(&rack.settings, g, jack) {
                Fit::Takes => jack_light(&p, c, hot, back::AUDIO_JACK_R, AUDIO_LIGHT_R),
                Fit::Loop => loop_ring(&p, c, hot),
                Fit::No => {}
            }
        }
        let (Jack::AudioOut(port) | Jack::AudioIn(port)) = jack else {
            continue;
        };
        let resp = ui.interact(
            Rect::from_center_size(c, Vec2::splat(2.0 * AUDIO_JACK_HIT)),
            egui::Id::unique(("master_rack_audio_jack", port, jack.is_output(), side)),
            Sense::click_and_drag(),
        );
        if resp.drag_started_by(PointerButton::Primary) && grab.is_none() {
            acts.push(Act::Grab(jack));
        }
        let cable = cable_of(&rack.settings, jack).map(|c| (c, rack.cv.chosen.get(c)));
        resp.context_menu(|ui| jack_menu(ui, jack, cable, &mut acts));
        if grab.is_none() {
            let tip = audio_tip(&rack.settings, jack);
            resp.on_hover_text(format!(
                "{tip}\nDrag: patch or move. Right click: color, Disconnect."
            ));
        }
        jacks.push((jack, c));
    }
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
        let in_row = plate == Plate::MasterIn;
        if in_row {
            row_input_art(&p, upper_rect(plate, r), inputs.len());
        } else {
            strip_art(&p, strip, "CV INPUT");
        }
        for (k, &id) in inputs.iter().enumerate() {
            let c = if in_row {
                row_input_pos(upper_rect(plate, r), k, inputs.len())
            } else {
                input_pos(strip, k)
            };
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
        let key = match jack {
            Jack::Out(o) => o.key(),
            Jack::In(id) => id.key(),
            // done above
            Jack::AudioOut(_) | Jack::AudioIn(_) => continue,
        };
        jack_art(&p, c, jack.is_output());
        if let Some(g) = grab
            && accepts(&rack.settings, g, jack)
        {
            let hot = hover.is_some_and(|h| h.distance(c) <= DROP_RADIUS);
            jack_light(&p, c, hot, JACK_R, LIGHT_R);
        }
        let resp = ui.interact(
            Rect::from_center_size(c, Vec2::splat(2.0 * JACK_HIT)),
            egui::Id::unique(("master_rack_cv_jack", key)),
            Sense::click_and_drag(),
        );
        if resp.drag_started_by(PointerButton::Primary) && grab.is_none() {
            acts.push(Act::Grab(jack));
        }
        let patch = &rack.settings.cv;
        let cable = cable_of(&rack.settings, jack).map(|c| (c, rack.cv.chosen.get(c)));
        resp.context_menu(|ui| jack_menu(ui, jack, cable, &mut acts));
        if rack.cv.grab.is_none() {
            let tip = match jack {
                Jack::Out(o) => output_tip(patch, o),
                Jack::In(id) => input_tip(patch, &rack.cv, id),
                Jack::AudioOut(_) | Jack::AudioIn(_) => String::new(),
            };
            resp.on_hover_text(format!(
                "{tip}\nDrag: patch or move. Right click: color, Disconnect."
            ));
        }
    }
    rack.cv.jacks = jacks;
    for act in acts {
        match act {
            Act::Grab(jack) => rack.cv.grab = Some(grab_of(rack, jack)),
            Act::Disconnect(jack) => {
                changed |= rack.cv.disconnect(&mut rack.settings, jack);
            }
            Act::Color(cable, color) => {
                // its "changed" is not `changed`: a color sends the player nothing, and
                // `RackMark` sees the edit
                rack.cv.chosen.set(cable, color);
            }
        }
    }
    changed
}

fn grab_of(rack: &MasterRack, jack: Jack) -> Grab {
    grab(&rack.settings, jack)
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

/// The CV cables as they are drawn over the audio cables (each swinging as `swing` gives for
/// its slot), but the one whose end is in the hand.
pub(super) fn cv_leads(rack: &MasterRack, swing: impl Fn(usize) -> Swing) -> Vec<back::Lead> {
    let held = rack.cv.grab.and_then(|g| g.moving);
    let mut leads = Vec::new();
    for (slot, c) in rack.settings.cv.slots().iter().enumerate() {
        let Some(c) = *c else { continue };
        // no jack is drawn for a third-party module's control yet
        let Some(to) = c.to.param() else { continue };
        let (out, inp) = (Jack::Out(c.from), Jack::In(to));
        if held == Some(out) || held == Some(inp) {
            continue;
        }
        let (Some(a), Some(b)) = (rack.cv.pos(out), rack.cv.pos(inp)) else {
            continue;
        };
        leads.push(back::Lead {
            cable: Cable::Cv(c.from, to),
            a,
            b,
            color: rack.cv.color(c),
            swing: swing(slot),
            size: CV_CABLE_SCALE,
        });
    }
    leads
}

/// Draws the cable in the hand following the pointer, and drops it when the button is let go.
/// Returns whether the cables changed.
pub(super) fn hand_cable_ui(ui: &mut Ui, rack: &mut MasterRack) -> bool {
    let Some(g) = rack.cv.grab else {
        return false;
    };
    // Escape lets the cable go where it was, as a module's (when the rack is on top)
    if crate::escape::take(ui.ctx(), super::window_id()) {
        rack.cv.grab = None;
        return false;
    }
    let at = pointer(ui);
    if g.fixed.is_audio() {
        // a stereo cable: a lead from each jack of the fixed pair, in the color of its output
        let under = at.and_then(|p| rack.cv.jack_at(p));
        let from = held_audio_source(g, under);
        let chosen = g
            .moving
            .and_then(|m| cable_of(&rack.settings, m))
            .and_then(|c| rack.cv.chosen.get(c));
        if let Some(b) = at {
            let ends: Vec<Pos2> = rack.cv.places(g.fixed).collect();
            for (side, &a) in ends.iter().enumerate() {
                let off = vec2((side as f32 - 0.5) * back::PAIR, 0.0);
                let color = match chosen {
                    Some(c) => back::lead_shade(c.color32(), side),
                    None => back::audio_color(from, side),
                };
                back::cable(ui, a, b + off, color, Swing::default(), (1.0, 1.0));
            }
        }
    } else if let (Some(a), Some(b)) = (rack.cv.pos(g.fixed), at) {
        let color = match (g.moving, g.fixed) {
            (Some(_), _) => {
                cable_at(&rack.settings.cv, g.fixed).map_or(CV_COLORS[0], |c| rack.cv.color(c))
            }
            (None, _) => CV_COLORS[rack.cv.next_color as usize % CV_COLORS.len()],
        };
        back::cable(ui, a, b, color, Swing::default(), CV_CABLE_SCALE);
    }
    ui.ctx().request_repaint();
    if ui.input(|i| i.pointer.primary_down()) {
        return false;
    }
    // let go: plug it where it was dropped; a cable that would close a loop is refused, and
    // the status bar says why
    rack.cv.grab = None;
    // let go outside the view (beyond its edges, where the rack scrolls, task-282) changes
    // nothing: a picked-up end goes back to its jack, a new cable is dropped
    let Some(at) = at.filter(|&p| ui.clip_rect().contains(p)) else {
        return false;
    };
    let target = rack.cv.jack_at(at);
    if let Some(t) = target
        && fit(&rack.settings, g, t) == Fit::Loop
    {
        rack.notice = Some(loop_notice(g, t));
    }
    rack.cv.drop(&mut rack.settings, g, target)
}

/// The module whose output colors the audio cable in the hand: the color it gets once
/// dropped. A cable held from an output, or picked up from an input (its output end stays),
/// has its source; one started on a free input takes the module of the output under the
/// pointer, and while over none keeps the input's own module.
fn held_audio_source(g: Grab, under: Option<Jack>) -> ModuleRef {
    match (g.fixed, g.moving) {
        (Jack::AudioOut(p), _) | (_, Some(Jack::AudioOut(p))) => p.module,
        (Jack::AudioIn(p), _) => match under {
            Some(Jack::AudioOut(o)) => o.module,
            _ => p.module,
        },
        _ => ModuleRef::MASTER_IN,
    }
}

#[cfg(test)]
mod tests {
    use orb_engine::master_rack::RackPatch;

    use super::super::plate::{UPPER_MIN, plates};
    use super::*;

    /// The rack's settings with the CV cables `patch` (and the default audio patch).
    fn with(patch: &RackCvPatch) -> RackSettings {
        RackSettings {
            cv: *patch,
            ..RackSettings::default()
        }
    }

    /// [`super::grab`] of a CV jack, the CV cables alone.
    fn grab(patch: &RackCvPatch, jack: Jack) -> Grab {
        super::grab(&with(patch), jack)
    }

    /// [`super::accepts`] of a CV jack, the CV cables alone.
    fn accepts(patch: &RackCvPatch, g: Grab, jack: Jack) -> bool {
        super::accepts(&with(patch), g, jack)
    }

    /// The drop and the Disconnect of a CV cable, the CV cables alone.
    impl PatchUi {
        fn drop_cv(&mut self, patch: &mut RackCvPatch, g: Grab, target: Option<Jack>) -> bool {
            let mut s = with(patch);
            let changed = self.drop(&mut s, g, target);
            *patch = s.cv;
            changed
        }

        fn disconnect_cv(&mut self, patch: &mut RackCvPatch, jack: Jack) -> bool {
            let mut s = with(patch);
            let changed = self.disconnect(&mut s, jack);
            *patch = s.cv;
            changed
        }
    }

    fn id(key: &str) -> ParamRef {
        ParamRef::from_key(key).unwrap()
    }

    /// A cable held from an input is drawn in the color of the output it gets when dropped
    /// (task-239): the output under the pointer, or the picked-up cable's own source.
    #[test]
    fn a_cable_held_from_an_input_has_the_color_of_its_output() {
        let stereo = ModuleRef::new(ModuleKind::Stereo, 0);
        let eq = ModuleRef::new(ModuleKind::Eq, 0);
        let new = Grab {
            fixed: Jack::AudioIn(eq.input(0)),
            moving: None,
        };
        let over = Some(Jack::AudioOut(stereo.output(0)));
        assert_eq!(held_audio_source(new, over), stereo);
        assert_eq!(held_audio_source(new, None), eq);
        assert_eq!(held_audio_source(new, Some(Jack::AudioIn(eq.input(1)))), eq);
        // picked up from the input: the output end stays, and gives the color
        let picked = Grab {
            fixed: Jack::AudioOut(stereo.output(0)),
            moving: Some(Jack::AudioIn(eq.input(0))),
        };
        assert_eq!(held_audio_source(picked, None), stereo);
        assert_ne!(
            back::audio_color(stereo, 0),
            back::audio_color(eq, 0),
            "the two modules have different colors"
        );
    }

    fn out(i: usize) -> CvSource {
        CvSource::from_index(i).unwrap()
    }

    fn module(kind: ModuleKind, inst: u8) -> Plate {
        Plate::Module(ModuleRef::new(kind, inst))
    }

    /// Every control of the registry has its jack on exactly one plate of a patch with a mixer
    /// (the default patch: all but the mixer's), and a copy brings the jacks of its instance;
    /// the plates of the header, the meters, MASTER OUT and the splitter have none, and only an
    /// LFO plate has outputs. The mixer has its LEVEL and PAN of each channel (task-208).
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
        patch.insert(ModuleKind::Mixer, 0).unwrap();
        let with_mixer = inputs(&patch);
        for id in params::ids() {
            let n = with_mixer
                .iter()
                .filter(|&&r| r == ParamRef::first(id))
                .count();
            assert_eq!(n, 1, "{}", id.key());
        }
        assert_eq!(plate_inputs(module(ModuleKind::Mixer, 0)).len(), 8);
        assert!(plate_inputs(module(ModuleKind::Splitter, 0)).is_empty());
        patch.insert(ModuleKind::Eq, 0).unwrap();
        let with_copy = inputs(&patch);
        // ORB-EQ1's 38 and SUB CLEAN's 2 (task-235)
        assert_eq!(with_copy.len(), first.len() + 8 + 40);
        for id in params::refs_of(Unit::Eq, 1) {
            assert!(with_copy.contains(&id), "{}", id.key());
        }
        for p in [Plate::Header, Plate::Meters, Plate::MasterOut] {
            assert!(plate_inputs(p).is_empty());
        }
        assert_eq!(plate_inputs(Plate::MasterIn).len(), 2);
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
                to: b3.into(),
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
        assert!(s.drop_cv(&mut patch, g, Some(Jack::In(b3))));
        assert_eq!(patch.cable_into(b3).unwrap().from, out(0));
        assert_eq!(patch.cable_into(b3).unwrap().trim, CV_DEFAULT_TRIM);
        // from an input to an output, with that input's knob turned first
        let lim = id("limiter.ceiling_db");
        assert!(
            !s.set_trim(&mut patch, lim, -0.75),
            "no cable: no sound change"
        );
        let g = grab(&patch, Jack::In(lim));
        assert!(s.drop_cv(&mut patch, g, Some(Jack::Out(out(16)))));
        assert_eq!(patch.cable_from(out(16)).unwrap().trim, -0.75);
        assert_ne!(
            s.auto_color(out(0)),
            s.auto_color(out(16)),
            "each new cable its color"
        );
        // dropped on nothing or on its own jack: nothing
        let g = grab(&patch, Jack::Out(out(2)));
        assert!(!s.drop_cv(&mut patch, g, None));
        assert!(!s.drop_cv(&mut patch, g, Some(Jack::Out(out(2)))));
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
        assert!(s.drop_cv(&mut patch, g, Some(Jack::In(a))));
        let g = grab(&patch, Jack::Out(out(1)));
        assert!(!accepts(&patch, g, Jack::In(a)), "the input is taken");
        assert!(!s.drop_cv(&mut patch, g, Some(Jack::In(a))));
        assert!(s.drop_cv(&mut patch, g, Some(Jack::In(b))));
        // the end of a's cable dropped on b's input (taken) goes back
        let g = grab(&patch, Jack::In(a));
        assert_eq!(g.fixed, Jack::Out(out(0)));
        assert!(!s.drop_cv(&mut patch, g, Some(Jack::In(b))));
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
        assert!(s.drop_cv(&mut patch, g, Some(Jack::In(a))));
        let color = s.auto_color(out(3));
        // the output end to output 9
        let g = grab(&patch, Jack::Out(out(3)));
        assert!(s.drop_cv(&mut patch, g, Some(Jack::Out(out(9)))));
        let c = patch.cable_into(a).unwrap();
        assert_eq!((c.from, c.trim), (out(9), 0.3));
        assert_eq!(s.auto_color(out(9)), color);
        assert!(patch.cable_from(out(3)).is_none());
        // the input end to b: b's knob
        let g = grab(&patch, Jack::In(a));
        assert!(s.drop_cv(&mut patch, g, Some(Jack::In(b))));
        let c = patch.cable_from(out(9)).unwrap();
        assert_eq!((c.to, c.trim), (b.into(), -0.6));
        // turning the knob turns the cable
        assert!(s.set_trim(&mut patch, b, 1.0));
        assert_eq!(patch.cable_into(b).unwrap().trim, 1.0);
        // pulled out by dropping it on nothing
        let g = grab(&patch, Jack::In(b));
        assert!(s.drop_cv(&mut patch, g, None));
        assert!(patch.is_empty());
        assert_eq!(s.trim(&patch, b), 1.0, "the knob keeps the trim");
        // Disconnect
        let g = grab(&patch, Jack::Out(out(0)));
        assert!(s.drop_cv(&mut patch, g, Some(Jack::In(a))));
        assert!(s.disconnect_cv(&mut patch, Jack::In(a)));
        assert!(!s.disconnect_cv(&mut patch, Jack::In(a)));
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

    /// A splitter, ORB-EQ1 and the mixer cabled in series from an empty rack.
    fn audio_rack() -> (RackSettings, ModuleRef, ModuleRef, ModuleRef) {
        let mut s = RackSettings {
            patch: RackPatch::empty(),
            ..RackSettings::default()
        };
        let split = s.patch.insert(ModuleKind::Splitter, 0).unwrap().module;
        let eq = s.patch.insert(ModuleKind::Eq, 1).unwrap().module;
        let mix = s.patch.insert(ModuleKind::Mixer, 2).unwrap().module;
        assert_eq!(s.patch.source(mix.input(0)), Some(eq.output(0)));
        (s, split, eq, mix)
    }

    /// An audio cable is made from a free output to a free input (or the other way) of the
    /// patch, one per port; a CV cable takes no audio jack and an audio cable no CV jack.
    #[test]
    fn an_audio_cable_is_made_one_per_port() {
        let (mut s, split, eq, mix) = audio_rack();
        let mut ui_state = PatchUi::default();
        let (out_b, in2) = (split.output(SPLITTER_OUT_B), mix.input(1));
        let g = super::grab(&s, Jack::AudioOut(out_b));
        assert_eq!(g.moving, None);
        assert_eq!(fit(&s, g, Jack::AudioIn(in2)), Fit::Takes);
        assert_eq!(fit(&s, g, Jack::AudioIn(mix.input(0))), Fit::No, "taken");
        assert_eq!(
            fit(&s, g, Jack::AudioOut(eq.output(0))),
            Fit::No,
            "an output"
        );
        assert_eq!(
            fit(&s, g, Jack::In(id("eq.output_db"))),
            Fit::No,
            "a CV input"
        );
        let cv = super::grab(&s, Jack::Out(out(0)));
        assert_eq!(fit(&s, cv, Jack::AudioIn(in2)), Fit::No, "a CV cable");
        // from the input to the output works the same
        let back = super::grab(&s, Jack::AudioIn(in2));
        assert_eq!(fit(&s, back, Jack::AudioOut(out_b)), Fit::Takes);
        assert!(ui_state.drop(&mut s, g, Some(Jack::AudioIn(in2))));
        assert_eq!(s.patch.source(in2), Some(out_b));
        assert_eq!(
            audio_tip(&s, Jack::AudioIn(in2)),
            "MIXER IN 2: audio from SPLITTER OUT B"
        );
        assert_eq!(
            audio_tip(
                &s,
                Jack::AudioOut(ModuleRef::MASTER_IN.output(MASTER_IN_KEY808))
            ),
            "MASTER IN 808 KEY OUT: no cable, drag to an audio input"
        );
        // a second cable into the same input cannot be made
        let key = super::grab(
            &s,
            Jack::AudioOut(ModuleRef::MASTER_IN.output(MASTER_IN_KEY909)),
        );
        assert_eq!(fit(&s, key, Jack::AudioIn(in2)), Fit::No);
        assert!(!ui_state.drop(&mut s, key, Some(Jack::AudioIn(in2))));
        assert_eq!(s.patch.cables().count(), 5);
    }

    /// A cable that would close a loop is refused: the jack is a `Loop`, the drop changes
    /// nothing, and the status bar's text names the cable. Moving an end checks the loop with
    /// the moved cable out.
    #[test]
    fn a_cable_that_closes_a_loop_is_refused() {
        let (mut s, split, eq, mix) = audio_rack();
        let mut ui_state = PatchUi::default();
        // free the splitter's input and the mixer's output
        assert!(ui_state.disconnect(&mut s, Jack::AudioIn(split.input(0))));
        assert!(ui_state.disconnect(&mut s, Jack::AudioOut(mix.output(0))));
        assert!(!ui_state.disconnect(&mut s, Jack::AudioOut(mix.output(0))));
        let before = s.patch;
        let g = super::grab(&s, Jack::AudioOut(mix.output(0)));
        let (into_split, out) = (
            Jack::AudioIn(split.input(0)),
            Jack::AudioIn(ModuleRef::MASTER_OUT.input(0)),
        );
        assert_eq!(fit(&s, g, into_split), Fit::Loop);
        assert_eq!(fit(&s, g, out), Fit::Takes);
        assert!(!ui_state.drop(&mut s, g, Some(into_split)));
        assert_eq!(s.patch, before);
        assert_eq!(
            loop_notice(g, into_split),
            "Not patched: MIXER AUDIO OUT to SPLITTER AUDIO IN would close a loop"
        );
        // the output end of eq -> mixer moved to the mixer's own output: a loop
        let g = super::grab(&s, Jack::AudioOut(eq.output(0)));
        assert_eq!(g.fixed, Jack::AudioIn(mix.input(0)));
        assert_eq!(fit(&s, g, Jack::AudioOut(mix.output(0))), Fit::Loop);
        // the input end of master in -> nothing: MASTER IN feeds no loop
        let g = super::grab(&s, Jack::AudioOut(ModuleRef::MASTER_IN.output(0)));
        assert_eq!(fit(&s, g, into_split), Fit::Takes);
        assert!(ui_state.drop(&mut s, g, Some(into_split)));
    }

    /// A plugged audio end moves to a free jack of its kind, goes back from a taken one, and
    /// comes out when dropped on nothing.
    #[test]
    fn an_audio_end_moves_or_comes_out() {
        let (mut s, split, eq, mix) = audio_rack();
        let mut ui_state = PatchUi::default();
        let g = super::grab(&s, Jack::AudioIn(mix.input(0)));
        assert_eq!(
            (g.fixed, g.moving),
            (
                Jack::AudioOut(eq.output(0)),
                Some(Jack::AudioIn(mix.input(0)))
            )
        );
        assert_eq!(
            fit(&s, g, Jack::AudioIn(mix.input(0))),
            Fit::Takes,
            "back where it was"
        );
        assert!(!ui_state.drop(&mut s, g, Some(Jack::AudioIn(mix.input(0)))));
        assert!(ui_state.drop(&mut s, g, Some(Jack::AudioIn(mix.input(3)))));
        assert_eq!(s.patch.source(mix.input(3)), Some(eq.output(0)));
        assert_eq!(s.patch.source(mix.input(0)), None);
        // onto a taken input: it goes back
        let g = super::grab(&s, Jack::AudioIn(mix.input(3)));
        assert!(!ui_state.drop(&mut s, g, Some(Jack::AudioIn(eq.input(0)))));
        assert_eq!(s.patch.source(mix.input(3)), Some(eq.output(0)));
        // the output end to the splitter's OUT B
        let g = super::grab(&s, Jack::AudioOut(eq.output(0)));
        assert!(ui_state.drop(
            &mut s,
            g,
            Some(Jack::AudioOut(split.output(SPLITTER_OUT_B)))
        ));
        assert_eq!(
            s.patch.source(mix.input(3)),
            Some(split.output(SPLITTER_OUT_B))
        );
        // dropped on nothing: out
        let g = super::grab(&s, Jack::AudioIn(mix.input(3)));
        assert!(ui_state.drop(&mut s, g, None));
        assert_eq!(s.patch.target(split.output(SPLITTER_OUT_B)), None);
    }

    /// The names of the ports are those printed on the plates' backs.
    #[test]
    fn the_audio_ports_are_named_as_on_the_back() {
        let mi = ModuleRef::MASTER_IN;
        assert_eq!(port_label(mi.output(0), true), "MIX OUT");
        assert_eq!(port_label(mi.output(MASTER_IN_KEY909), true), "909 KEY OUT");
        assert_eq!(
            port_label(ModuleRef::MASTER_OUT.input(0), false),
            "AUDIO IN"
        );
        let mix = ModuleRef::new(ModuleKind::Mixer, 1);
        assert_eq!(port_label(mix.input(3), false), "IN 4");
        assert_eq!(port_name(mix.output(0), true), "MIXER #2 AUDIO OUT");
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
