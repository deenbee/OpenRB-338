//! The plates of the Master Rack, top to bottom (docs/modular_rack.md 2.1): the header, the
//! meters, MASTER IN, the four machines, the patch's modules in their order, and MASTER OUT. The
//! front (`rack_ui`) and the back (`back.rs`) draw the same list, so a plate is at the same place
//! on both whatever the patch. A module's plate is its kind's with its instance: the bank it
//! edits, the meters it shows and the `#2` of its name.

use eframe::egui::{self, Align2, FontId, RichText, Sense, Stroke, Ui, pos2, vec2};
use orb_engine::master_rack::params::Unit;
use orb_engine::master_rack::{
    INPUT_TRIM_MAX_DB, INPUT_TRIM_MIN_DB, MIXER_MAX_DB, MIXER_OFF_DB, ModuleKind, ModuleRef,
    RackPatch,
};

use super::{
    AMBER, CELL, CREAM, LABEL, MasterRack, PLATE_EDGE, Spec, bitcrush_unit, classcomp,
    compressor_unit, eq_unit, fmt_db, fmt_hz, header_unit, knob, led_switch, led_switch_tip, lfo,
    limiter_unit, machine, meters_unit, rotary, saturation_unit, slider, trim_slider_id, unit,
    unit_row, vinyl_unit,
};
use crate::rack_file::RackModules;

/// One plate of the rack. `Module` is a movable module of the patch; the others are fixed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Plate {
    Header,
    Meters,
    MasterIn,
    /// One of ReBirth's machines (0 to 3), in every rack (`machine.rs`, task-275).
    Machine(u8),
    Module(ModuleRef),
    MasterOut,
}

/// The plates of `patch`, top to bottom.
pub(super) fn plates(patch: &RackPatch) -> Vec<Plate> {
    let mut v = vec![Plate::Header, Plate::Meters, Plate::MasterIn];
    v.extend(machine::plates());
    v.extend(patch.modules().iter().map(|&m| Plate::Module(m)));
    v.push(Plate::MasterOut);
    v
}

/// The least height of a rear plate above its CV strip: the vents, the name and the audio
/// jacks; less on the small plates (MASTER IN, MASTER OUT, STEREO, the splitter and the mixer),
/// which have little more than their jacks.
pub(super) const UPPER_MIN: f32 = 100.0;
pub(super) const UPPER_MIN_SMALL: f32 = 78.0;

impl Plate {
    /// The module of a movable plate.
    pub(super) fn module(self) -> Option<ModuleRef> {
        match self {
            Plate::Module(m) => Some(m),
            _ => None,
        }
    }

    /// A number of its own, whatever the patch: its serial number and its cables' colors.
    pub(super) fn number(self) -> usize {
        match self {
            Plate::Header => 0,
            Plate::Meters => 1,
            Plate::MasterIn => 2,
            Plate::MasterOut => 3,
            Plate::Machine(k) => 4 + ModuleRef::machine(k.into()).node(),
            Plate::Module(m) => 4 + m.node(),
        }
    }

    /// The registry unit whose CV inputs are on its back, and the instance (the mixer's LEVEL
    /// and PAN of each channel, task-208; the splitter has no controls).
    pub(super) fn cv_unit(self) -> Option<(Unit, u8)> {
        match self {
            Plate::MasterIn => Some((Unit::Input, 0)),
            Plate::Module(m) => m.kind.unit().map(|u| (u, m.inst)),
            _ => None,
        }
    }

    /// The least height of its back above the CV strip; none for the header and the meters,
    /// whose fronts are tall enough.
    pub(super) fn upper_min(self) -> f32 {
        match self {
            Plate::Header | Plate::Meters => 0.0,
            Plate::MasterIn | Plate::Machine(_) | Plate::MasterOut => UPPER_MIN_SMALL,
            Plate::Module(m) => match m.kind {
                ModuleKind::Stereo | ModuleKind::Splitter | ModuleKind::Mixer => UPPER_MIN_SMALL,
                _ => UPPER_MIN,
            },
        }
    }

    /// Its height, with the gap under it, until its front has been drawn once: what the front
    /// draws in the window at its normal width (a test keeps them equal).
    pub(super) fn default_height(self) -> f32 {
        match self {
            Plate::Header => 103.0,
            Plate::Meters => 154.0,
            Plate::MasterIn => 84.0,
            Plate::Machine(_) => machine::HEIGHT,
            Plate::MasterOut => 84.0,
            Plate::Module(m) => match m.kind {
                ModuleKind::Lfo => 190.0,
                ModuleKind::Stereo => 136.0,
                ModuleKind::Eq => 388.0,
                ModuleKind::Vinyl => 191.0,
                ModuleKind::Bitcrush => 238.0,
                ModuleKind::Rotary => 244.0,
                ModuleKind::Saturation => 158.0,
                ModuleKind::Compressor | ModuleKind::ClassComp => 162.0,
                ModuleKind::Limiter => 178.0,
                ModuleKind::Splitter => 84.0,
                ModuleKind::Mixer => 148.0,
                // not movable, so never a module's plate
                ModuleKind::MasterIn | ModuleKind::Machine | ModuleKind::MasterOut => 84.0,
                // the UI puts none in the rack yet (task-253)
                ModuleKind::Ext => 84.0,
            },
        }
    }

    /// The name printed on its back.
    pub(super) fn back_name(self) -> String {
        let m = match self {
            Plate::Header => return "MASTERING RACK".to_string(),
            Plate::Meters => return "ORB-METER 9700".to_string(),
            Plate::MasterIn => return MASTER_IN.to_string(),
            Plate::Machine(k) => return machine::name(k).to_string(),
            Plate::MasterOut => return MASTER_OUT.to_string(),
            Plate::Module(m) => m,
        };
        let base = match m.kind {
            ModuleKind::Vinyl => "VINYL SIMULATOR",
            ModuleKind::Bitcrush => "F38-BCSH BITCRUSH",
            ModuleKind::Rotary => "ORB-ROTARY SPEAKER",
            ModuleKind::Saturation => SATURATION_TITLE,
            ModuleKind::Compressor => COMPRESSOR_TITLE,
            ModuleKind::ClassComp => "ORB-CLASSCOMP",
            k => kind_name(k),
        };
        numbered(base, m.inst)
    }
}

/// The titles on the front and the print on the back: the module column's name, then what it is
/// (task-266).
pub(super) const SATURATION_TITLE: &str = "SATURATION  (TAPE / TRANSFORMER)";
pub(super) const COMPRESSOR_TITLE: &str = "ORB-VCA200  (VCA BUS COMPRESSOR)";

const MASTER_IN: &str = "MASTER IN";
const MASTER_OUT: &str = "MASTER OUT";

/// A kind's short name: the module column's, and the name in messages.
pub(super) fn kind_name(kind: ModuleKind) -> &'static str {
    match kind {
        ModuleKind::MasterIn => MASTER_IN,
        ModuleKind::Lfo => "ORB-LFO2000",
        ModuleKind::Eq => "ORB-EQ1",
        ModuleKind::Stereo => "STEREO",
        ModuleKind::Vinyl => "ORB-Vinyl",
        ModuleKind::Bitcrush => "F38-BCSH",
        ModuleKind::Rotary => "ORB-Rotary",
        ModuleKind::Saturation => "SATURATION",
        ModuleKind::Compressor => "ORB-VCA200",
        ModuleKind::ClassComp => "ORB-ClassComp",
        ModuleKind::Limiter => "ORB-LIMAX",
        ModuleKind::Splitter => "SPLITTER",
        ModuleKind::Mixer => "MIXER",
        // each has its own ([`module_name`])
        ModuleKind::Machine => "MACHINE",
        ModuleKind::MasterOut => MASTER_OUT,
        ModuleKind::Ext => "MODULE",
    }
}

/// `title` with the instance's number after its name: `ORB-EQ1 #2  (6-BAND ...)`. The first
/// copy keeps the plain title, as its keys do (docs/modular_rack.md 7.2).
pub(super) fn numbered(title: &str, inst: u8) -> String {
    if inst == 0 {
        return title.to_string();
    }
    let (name, rest) = title.split_at(title.find("  (").unwrap_or(title.len()));
    format!("{name} #{}{rest}", inst + 1)
}

/// A module's name in a message: `ORB-EQ1 #2`, `303 A`.
pub(crate) fn module_name(m: ModuleRef) -> String {
    if m.kind == ModuleKind::Machine {
        return machine::name(m.inst).to_string();
    }
    // a third-party module's number is its slot; its name is the file's ([`name_in`])
    if m.kind == ModuleKind::Ext {
        return kind_name(m.kind).to_string();
    }
    numbered(kind_name(m.kind), m.inst)
}

/// [`module_name`], with a third-party module of `patch` by the name `modules` has of it.
pub(crate) fn name_in(patch: &RackPatch, modules: &RackModules, m: ModuleRef) -> String {
    modules
        .get(patch, m)
        .map_or_else(|| module_name(m), |s| s.title())
}

/// The plate of a third-party module (task-252): its name and that it does not run. Its front
/// and jacks are task-253's and task-254's.
fn ext_unit(ui: &mut Ui, rack: &MasterRack, m: ModuleRef) -> bool {
    let saved = rack.third_party().get(&rack.settings.patch, m);
    let name = name_in(&rack.settings.patch, rack.third_party(), m);
    let version = saved.map_or("", |s| s.version.as_str());
    let text = if version.is_empty() {
        "NOT INSTALLED".to_string()
    } else {
        format!("NOT INSTALLED  (version {version})")
    };
    unit_row(ui, &name, |ui| {
        ui.add_space(24.0);
        ui.label(RichText::new(text).size(10.0).color(LABEL));
        false
    })
}

/// Draws the front of `plate`; whether one of its controls changed.
pub(super) fn front_ui(ui: &mut Ui, rack: &mut MasterRack, plate: Plate) -> bool {
    match plate {
        Plate::Header => header_unit(ui, rack),
        Plate::Meters => meters_unit(ui, rack),
        Plate::MasterIn => master_in_unit(ui, rack),
        Plate::Machine(k) => machine::machine_unit(ui, rack, k),
        Plate::Module(m) => module_front(ui, rack, m),
        Plate::MasterOut => plain_unit(ui, MASTER_OUT, "What you hear and what is exported."),
    }
}

/// Draws the front of module `m`, whose settings are its instance's bank.
pub(super) fn module_front(ui: &mut Ui, rack: &mut MasterRack, m: ModuleRef) -> bool {
    let i = usize::from(m.inst);
    match m.kind {
        ModuleKind::Lfo => lfo::lfo_unit(ui, rack, i),
        ModuleKind::Eq => eq_unit(ui, rack, i),
        ModuleKind::Stereo => stereo_unit(ui, rack, i),
        ModuleKind::Vinyl => vinyl_unit(ui, rack, i),
        ModuleKind::Bitcrush => bitcrush_unit(ui, rack, i),
        ModuleKind::Rotary => rotary::rotary_unit(ui, rack, i),
        ModuleKind::Saturation => saturation_unit(ui, rack, i),
        ModuleKind::Compressor => compressor_unit(ui, rack, i),
        ModuleKind::ClassComp => classcomp::classcomp_unit(ui, rack, i),
        ModuleKind::Limiter => limiter_unit(ui, rack, i),
        ModuleKind::Splitter => splitter_unit(ui, m),
        ModuleKind::Mixer => mixer_unit(ui, rack, i),
        // the fixed ones are no modules of the patch
        ModuleKind::MasterIn | ModuleKind::Machine | ModuleKind::MasterOut => false,
        ModuleKind::Ext => ext_unit(ui, rack, m),
    }
}

/// MASTER IN: what comes out of ReBirth, through the input trim (task-212) and the PAD.
fn master_in_unit(ui: &mut Ui, rack: &mut MasterRack) -> bool {
    let s = &mut rack.settings.banks[0];
    unit_row(ui, MASTER_IN, |ui| {
        // the plate's width: the row's, the frame's margins (16 + 16) and stroke (1 + 1)
        // (never less than its cap needs, on a very narrow rack)
        let width = (TRIM_SLIDER_W * (ui.max_rect().width() + 34.0)).max(32.0);
        ui.spacing_mut().item_spacing.x = 0.0;
        let spec = Spec::lin("TRIM", INPUT_TRIM_MIN_DB, INPUT_TRIM_MAX_DB, 0.0, fmt_db);
        ui.add_space(24.0);
        ui.label(RichText::new(spec.label).size(10.0).color(LABEL));
        ui.add_space(10.0);
        let changed = slider(ui, trim_slider_id(), width, &mut s.input_trim_db, &spec);
        // the value next to the slider's right end; the rest of the plate stays plain
        let (r, _) = ui.allocate_exact_size(vec2(64.0, 20.0), Sense::hover());
        ui.painter().text(
            r.left_center() + vec2(8.0, 0.0),
            Align2::LEFT_CENTER,
            (spec.fmt)(s.input_trim_db),
            FontId::monospace(10.5),
            AMBER,
        );
        // PAD at the right end of the row, as the ACTIVE switches are (task-268)
        let right = egui::Layout::right_to_left(egui::Align::Center);
        let pad = ui.with_layout(right, |ui| {
            led_switch_tip(ui, PAD_LABEL, &mut s.input_pad, PAD_TIP)
        });
        changed | pad.inner
    })
}

const PAD_LABEL: &str = "PAD -10 dB";
const PAD_TIP: &str = "Takes 10 dB off the level going into the rack, on top of TRIM.";

/// The width of MASTER IN's slider, as a part of the plate's.
const TRIM_SLIDER_W: f32 = 0.3;

fn stereo_unit(ui: &mut Ui, rack: &mut MasterRack, inst: usize) -> bool {
    let s = &mut rack.settings.banks[inst].stereo;
    let mut enabled = s.enabled;
    let title = numbered(kind_name(ModuleKind::Stereo), inst as u8);
    let changed = unit(ui, &title, Some(&mut enabled), |ui| {
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let spec = Spec::lin("WIDTH", 0.0, 2.0, 1.0, |v| format!("{:.0} %", v * 100.0));
            changed |= knob(ui, &spec, &mut s.width, None, !s.enabled);
            ui.add_space(12.0);
            ui.vertical(|ui| {
                ui.add_space(20.0);
                changed |= led_switch(ui, "BASS MONO", &mut s.bass_mono_enabled);
            });
            let spec = Spec::lin("FREQ", 60.0, 200.0, 100.0, fmt_hz);
            let locked = !s.enabled || !s.bass_mono_enabled;
            changed |= knob(ui, &spec, &mut s.bass_mono_freq, None, locked);
        });
        changed
    });
    s.enabled = enabled;
    changed
}

/// The splitter's front (task-208): no controls, only the flow printed on the plate, IN
/// forking to OUT A and OUT B as the jacks on its back are named.
fn splitter_unit(ui: &mut Ui, m: ModuleRef) -> bool {
    unit(ui, &module_name(m), None, |ui| {
        let (r, _) = ui.allocate_exact_size(vec2(200.0, 36.0), Sense::hover());
        let p = ui.painter();
        let ink = Stroke::new(1.2, LABEL);
        let font = FontId::proportional(9.0);
        let y = r.center().y;
        let left = r.left() + 4.0;
        p.text(
            pos2(left, y),
            Align2::LEFT_CENTER,
            "IN",
            font.clone(),
            LABEL,
        );
        let fork = pos2(left + 64.0, y);
        p.line_segment([pos2(left + 20.0, y), fork], ink);
        p.circle_filled(fork, 2.2, LABEL);
        for (dy, name) in [(-10.0, "OUT A"), (10.0, "OUT B")] {
            let bend = pos2(fork.x + 18.0, y + dy);
            let end = pos2(bend.x + 40.0, y + dy);
            p.line_segment([fork, bend], ink);
            p.line_segment([bend, end], ink);
            let at = end + vec2(6.0, 0.0);
            p.text(at, Align2::LEFT_CENTER, name, font.clone(), LABEL);
        }
        false
    })
}

/// The 4-channel mixer's front (task-208, docs/modular_rack.md 1.5): per input LEVEL (-60 dB,
/// shown OFF, to +6 dB) and PAN (a balance), under the input's name as on the back.
fn mixer_unit(ui: &mut Ui, rack: &mut MasterRack, inst: usize) -> bool {
    let s = &mut rack.settings.banks[inst].mixer;
    let title = numbered(kind_name(ModuleKind::Mixer), inst as u8);
    unit(ui, &title, None, |ui| {
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for (k, ch) in s.ch.iter_mut().enumerate() {
                if k > 0 {
                    // a thin engraved line between the channels
                    let (r, _) = ui.allocate_exact_size(vec2(24.0, CELL.y + 14.0), Sense::hover());
                    let x = r.center().x;
                    ui.painter().line_segment(
                        [pos2(x, r.top() + 4.0), pos2(x, r.bottom() - 4.0)],
                        Stroke::new(1.0, PLATE_EDGE),
                    );
                }
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let (r, _) = ui.allocate_exact_size(vec2(2.0 * CELL.x, 14.0), Sense::hover());
                    ui.painter().text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        format!("IN {}", k + 1),
                        FontId::proportional(10.0),
                        CREAM,
                    );
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        let spec = Spec::lin("LEVEL", MIXER_OFF_DB, MIXER_MAX_DB, 0.0, fmt_level);
                        changed |= knob(ui, &spec, &mut ch.level_db, None, false);
                        let spec = Spec::lin("PAN", -1.0, 1.0, 0.0, fmt_pan);
                        changed |= knob(ui, &spec, &mut ch.pan, None, false);
                    });
                });
            }
        });
        changed
    })
}

/// A mixer channel's LEVEL: `OFF` at -60 dB (a gain of exactly zero), else in dB.
fn fmt_level(v: f32) -> String {
    if v <= MIXER_OFF_DB {
        "OFF".to_string()
    } else {
        fmt_db(v)
    }
}

/// A mixer channel's PAN: `C` in the middle, else the side and how far (`L 40`, `R 100`).
fn fmt_pan(v: f32) -> String {
    let n = (v * 100.0).round();
    if n == 0.0 {
        "C".to_string()
    } else if n < 0.0 {
        format!("L {:.0}", -n)
    } else {
        format!("R {n:.0}")
    }
}

/// A plate without controls: its name and what it does.
fn plain_unit(ui: &mut Ui, title: &str, text: &str) -> bool {
    unit(ui, title, None, |ui| {
        ui.label(RichText::new(text).size(9.5).color(LABEL));
        false
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The plates of the default patch are the design's (docs/modular_rack.md 2.1), and a
    /// patch's modules are between the machines, under MASTER IN, and MASTER OUT in its order.
    #[test]
    fn the_plates_follow_the_patch() {
        let mut patch = RackPatch::default();
        let p = plates(&patch);
        assert_eq!(p[..3], [Plate::Header, Plate::Meters, Plate::MasterIn]);
        assert_eq!(p[3..7], [0, 1, 2, 3].map(Plate::Machine));
        assert_eq!(p.last(), Some(&Plate::MasterOut));
        let names: Vec<String> = p
            .iter()
            .filter_map(|p| p.module())
            .map(module_name)
            .collect();
        assert_eq!(
            names,
            [
                "ORB-LFO2000",
                "ORB-EQ1",
                "STEREO",
                "ORB-Vinyl",
                "F38-BCSH",
                "ORB-Rotary",
                "SATURATION",
                "ORB-VCA200",
                "ORB-ClassComp",
                "ORB-LIMAX"
            ]
        );
        patch.insert(ModuleKind::Eq, 0).unwrap();
        let p = plates(&patch);
        assert_eq!(p[3..7], [0, 1, 2, 3].map(Plate::Machine));
        assert_eq!(p[7], Plate::Module(ModuleRef::new(ModuleKind::Eq, 1)));
        // every plate has its own number
        let mut numbers: Vec<usize> = p.iter().map(|p| p.number()).collect();
        numbers.sort_unstable();
        numbers.dedup();
        assert_eq!(numbers.len(), p.len());
    }

    #[test]
    fn a_copy_has_its_number_after_its_name() {
        assert_eq!(numbered("ORB-EQ1  (6-BAND)", 0), "ORB-EQ1  (6-BAND)");
        assert_eq!(numbered("ORB-EQ1  (6-BAND)", 1), "ORB-EQ1 #2  (6-BAND)");
        assert_eq!(numbered("STEREO", 3), "STEREO #4");
        let eq2 = Plate::Module(ModuleRef::new(ModuleKind::Eq, 1));
        assert_eq!(eq2.back_name(), "ORB-EQ1 #2");
        assert_eq!(eq2.cv_unit(), Some((Unit::Eq, 1)));
    }
}
