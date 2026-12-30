//! The Master Rack window: a 19" mastering console for the post-master processing of
//! `orb_engine::master_rack`.
//!
//! The faceplate follows the look of the classic mastering consoles: dark brushed plates with
//! screws, round knobs (the panel's knob art: the TR-808's red knob with TEXTURE OFF, the
//! TR-909's with TEXTURE 1, the TB-303's with TEXTURE 2), a live EQ curve with draggable band
//! handles, LED meters, and the wood cheeks of the main panel at both sides in the wood the
//! user chose in the settings. While the rack is in bypass the classic ReBirth sound is
//! untouched (see `docs/master_rack.md`).
//!
//! The rack is modular (docs/modular_rack.md): the plates are the patch's modules between the
//! fixed ones (`plate.rs`), and the module column at the left of the rack (`column.rs`) is where
//! modules are dragged from and back to.

use std::collections::HashMap;
use std::time::Duration;

use eframe::egui::{
    self, Align2, Color32, FontId, Margin, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind,
    Ui, Vec2, pos2, vec2,
};
use orb_engine::master_rack::{
    BitcrushSettings, Cartridge, CrushMode, CutSettings, EQ_BANDS, EqTarget, MAX_COPIES,
    MasterEqSettings, MasterRackMeters, MasterRackSettings, RackSettings, VinylSettings,
    band_response_db, response_db,
};

mod arrows;
mod back;
mod classcomp;
#[cfg(test)]
mod colors_test;
mod column;
#[cfg(test)]
mod docs_page_test;
mod edge_scroll;
mod gr_meter;
mod lfo;
mod lfo_skin;
mod live;
mod machine;
mod mark;
#[cfg(test)]
mod master_in_test;
mod patch;
mod plate;
mod rotary;

pub(crate) use machine::{Control, Move};
pub(crate) use mark::RackMark;
pub(crate) use plate::name_in;
use plate::{Plate, numbered};

// the ZOOM's range and steps, shared with ORB-TKR (task-223)
use crate::zoom::{self, ZOOM_MAX, ZOOM_MIN, clamp_zoom, zoom_step};

use crate::app::{paint_part, paint_part_rotated};
use crate::settings::RackTexture;
use crate::{art, behavior};

// ---- colors -------------------------------------------------------------------------------

const BG: Color32 = Color32::from_rgb(0x14, 0x15, 0x17);
const PLATE: Color32 = Color32::from_rgb(0x26, 0x28, 0x2c);
const PLATE_EDGE: Color32 = Color32::from_rgb(0x44, 0x47, 0x4d);
const PLATE_LIGHT: Color32 = Color32::from_rgb(0x3a, 0x3d, 0x43);
const WELL: Color32 = Color32::from_rgb(0x10, 0x11, 0x13);
const CREAM: Color32 = Color32::from_rgb(0xe9, 0xe2, 0xd0);
const LABEL: Color32 = Color32::from_rgb(0xa8, 0xa3, 0x96);
const AMBER: Color32 = Color32::from_rgb(0xe8, 0xa8, 0x4c);
const GREEN: Color32 = Color32::from_rgb(0x4c, 0xd0, 0x5c);
const YELLOW: Color32 = Color32::from_rgb(0xf0, 0xc8, 0x30);
const RED: Color32 = Color32::from_rgb(0xe2, 0x41, 0x3b);
const OFF_LED: Color32 = Color32::from_rgb(0x2c, 0x2f, 0x33);
/// The colors of the six EQ bands.
const BAND_COLORS: [Color32; EQ_BANDS] = [
    Color32::from_rgb(0xe2, 0x6a, 0x4c),
    Color32::from_rgb(0xe8, 0xa8, 0x4c),
    Color32::from_rgb(0xd4, 0xd0, 0x4c),
    Color32::from_rgb(0x4c, 0xd0, 0x8c),
    Color32::from_rgb(0x4c, 0xa8, 0xe8),
    Color32::from_rgb(0xa0, 0x7c, 0xe8),
];
const BAND_NAMES: [&str; EQ_BANDS] = [
    "LOW SHELF",
    "BELL 1",
    "BELL 2",
    "BELL 3",
    "BELL 4",
    "HIGH SHELF",
];

/// Width of a wood cheek, in points.
const WOOD_W: f32 = 22.0;
/// The knob art's size on the faceplate, in points.
const KNOB_SIZE: f32 = 42.0;
/// A knob's cell: the knob, its name and its value.
const CELL: Vec2 = vec2(70.0, 88.0);
/// The room between a row of knobs and a row of switches under it: the knobs' values hang a
/// little below their cells, and this leaves them 6 points clear (task-266).
const UNDER_KNOBS_GAP: f32 = 8.0;

// ---- state --------------------------------------------------------------------------------

/// A factory or user preset for the Master Rack.
#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub name: &'static str,
    pub description: &'static str,
    pub settings: MasterRackSettings,
}

/// A request of the rack window for the app: the app owns the file browser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileRequest {
    /// Choose a `.rbr` file and load it.
    Load,
    /// Choose a name and save the rack as a `.rbr` file.
    Save,
}

/// The views of the ORB-METER 9700: the input meters only, the output meters only (both make
/// the unit shorter), or every meter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum MeterView {
    In,
    Out,
    #[default]
    All,
}

impl MeterView {
    pub const ALL: [MeterView; 3] = [MeterView::In, MeterView::Out, MeterView::All];

    pub fn label(self) -> &'static str {
        match self {
            MeterView::In => "IN",
            MeterView::Out => "OUT",
            MeterView::All => "ALL",
        }
    }
}

/// The CV inputs' trim knobs of every instance.
pub use crate::rack_file::RackCvTrims as RackTrims;
use crate::rack_file::{CableColors, RackModules, RackRead};

/// A rack kept in the preset list (STORE) for the session.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Stored {
    name: String,
    settings: RackSettings,
    trims: RackTrims,
    colors: CableColors,
    modules: RackModules,
}

#[derive(Clone, Debug)]
pub struct MasterRack {
    pub open: bool,
    pub bypass: bool,
    /// What the player gets: the bank of each instance, the patch and the CV cables.
    pub settings: RackSettings,
    /// The third-party modules of `settings`, as the `.rbr` keeps them.
    modules: RackModules,
    pub selected_preset: usize,
    /// The racks kept with STORE for the session: they survive a new song (task-215).
    pub(crate) user_presets: Vec<Stored>,
    pub new_preset_name: String,
    pub meters: MasterRackMeters,
    /// The EQ band the band panel of each ORB-EQ1 shows.
    eq_band: [usize; MAX_COPIES],
    /// What the window asks the app for (the Load and Save buttons).
    pub request: Option<FileRequest>,
    /// What the app's status bar is to say (a cable the auto-route skipped).
    pub notice: Option<String>,
    /// The module plates' surface (the TEXTURE switch; the setting `rack_texture`).
    pub texture: RackTexture,
    /// The peak holds of the output meters (dB): left, right.
    hold: [f32; 2],
    /// The limiter's output meter shows VU (RMS, slow) instead of peaks.
    meter_vu: bool,
    /// What the ORB-METER 9700 shows (its IN / OUT / ALL switch).
    pub meter_view: MeterView,
    /// The limiter meter's levels (dB) with their ballistics: left, right.
    meter_db: [f32; 2],
    /// How long the OVER light stays on, in seconds.
    over: f32,
    /// The rack shows its back: the jacks and the cables between the units (Tab, or the FLIP
    /// RACK button).
    pub flipped: bool,
    /// The heights of the units (with the gap under them) as the front last drew them: the back
    /// draws its plates at the same heights, so the units stay where they are.
    unit_heights: HashMap<Plate, f32>,
    /// When the last flip started (egui time), for the turning animation.
    flip_start: Option<f64>,
    /// The rack's zoom, [`ZOOM_MIN`] to [`ZOOM_MAX`] (the top bar's ZOOM; the setting
    /// `rack_zoom`).
    pub zoom: f32,
    /// The cables swing when the rack is turned around (the top bar's CABLES ANIM; the setting
    /// `rack_cable_anim`); off, they hang still.
    pub cable_anim: bool,
    /// The size of the rack's contents at zoom 1 as last drawn: the zoomed rack takes this
    /// times the zoom in the scroll area.
    content_size: Vec2,
    /// The patching on the back: the trims kept for the CV inputs without a cable, the CV
    /// cables' colors and the cable end in the hand, CV (task-196) or audio (task-208).
    cv: patch::PatchUi,
    /// The plates as last drawn, front or back, top to bottom (in the rack's layer).
    plates: Vec<(Plate, Rect)>,
    /// The module column and the module in the hand.
    column: column::Column,
    /// The vertical offset the rack's scroll area takes in the next frame, while what is held
    /// scrolls it ([`edge_scroll`]).
    edge_scroll: Option<f32>,
    arrows: arrows::Arrows,
    /// The machine plates' LEVEL, PAN and meters: the panel's (task-275).
    pub(crate) machines: machine::MachineStrips,
}

impl Default for MasterRack {
    fn default() -> Self {
        Self {
            open: false,
            bypass: true, // Always start in BYPASS for all songs!
            settings: RackSettings::default(),
            modules: RackModules::default(),
            selected_preset: CUSTOM,
            user_presets: Vec::new(),
            new_preset_name: String::new(),
            meters: MasterRackMeters::default(),
            eq_band: [1; MAX_COPIES],
            request: None,
            notice: None,
            texture: RackTexture::default(),
            hold: [-90.0; 2],
            meter_vu: false,
            meter_view: MeterView::All,
            meter_db: [-90.0; 2],
            over: 0.0,
            flipped: false,
            unit_heights: HashMap::new(),
            // no turning animation when the window first opens
            flip_start: Some(f64::NEG_INFINITY),
            zoom: 1.0,
            cable_anim: true,
            content_size: vec2(WINDOW_W - 16.0, WINDOW_H),
            cv: patch::PatchUi::default(),
            plates: Vec::new(),
            column: column::Column::default(),
            edge_scroll: None,
            arrows: arrows::Arrows::default(),
            machines: machine::MachineStrips::default(),
        }
    }
}

impl MasterRack {
    /// Turns the rack around: front to back or back to front.
    pub fn flip(&mut self) {
        self.flipped = !self.flipped;
        self.flip_start = None;
        // a cable in the hand is let go where it was
        self.cv.grab = None;
    }
}

/// `selected_preset` of settings that are no preset's.
const CUSTOM: usize = usize::MAX;

impl MasterRack {
    /// Makes `settings` the rack's: the default patch with them in bank 1 (a factory preset is
    /// one bank). `settings.active` says on or bypass.
    pub fn apply(&mut self, settings: MasterRackSettings) {
        self.apply_rack(RackSettings::from_panel(&settings));
    }

    /// Makes `settings` the rack's, the patch and every instance included. The trims of the CV
    /// inputs go back to the default, but for the plugged cables' (a file's are set after this,
    /// [`Self::set_rack_trims`]), and a module or a cable in the hand is let go: it was the
    /// rack's of before. Each ORB-EQ1 shows its band as a new rack's does (task-221).
    pub fn apply_rack(&mut self, settings: RackSettings) {
        self.settings = settings;
        self.modules = RackModules::default();
        self.eq_band = [1; MAX_COPIES];
        self.bypass = !settings.active;
        self.selected_preset = CUSTOM;
        self.column.let_go();
        self.cv.grab = None;
        self.set_rack_trims(RackTrims::default());
        self.cv.chosen = CableColors::default();
    }

    /// Makes a preset file's rack the window's: its settings, trims, cable colors and
    /// third-party modules.
    pub fn apply_read(&mut self, read: RackRead) {
        self.apply_rack(read.settings);
        self.modules = read.modules;
        self.set_rack_trims(read.trims);
        self.set_cable_colors(read.colors);
    }

    /// The third-party modules of the rack, for its file.
    pub fn third_party(&self) -> &RackModules {
        &self.modules
    }

    /// The colors the user gave to cables.
    pub fn cable_colors(&self) -> &CableColors {
        &self.cv.chosen
    }

    /// Sets the cables' colors; those of cables the rack does not have are dropped.
    pub fn set_cable_colors(&mut self, colors: CableColors) {
        self.cv.chosen = colors;
        self.cv.chosen.retain(&self.settings);
    }

    /// Keeps the rack as it is in the preset list under `name` (STORE), for the session, and
    /// selects it.
    pub(crate) fn store(&mut self, name: String) {
        self.user_presets.push(Stored {
            name,
            settings: self.settings,
            trims: self.cv.trims.clone(),
            colors: self.cv.chosen.clone(),
            modules: self.modules.clone(),
        });
        self.selected_preset = factory_presets().len() + self.user_presets.len() - 1;
    }

    /// The trim knobs of the CV inputs of every instance (with the plugged cables' trims).
    pub fn rack_trims(&self) -> &RackTrims {
        &self.cv.trims
    }

    /// Sets the trim knobs of the CV inputs of every instance; the plugged cables' trims win.
    pub fn set_rack_trims(&mut self, trims: RackTrims) {
        self.cv.trims = trims;
        self.cv.take_cable_trims(&self.settings.cv);
    }

    /// The height of `plate` with the gap under it, as its front last drew it.
    fn plate_height(&self, plate: Plate) -> f32 {
        self.unit_heights
            .get(&plate)
            .copied()
            .unwrap_or(plate.default_height())
    }
}

// ---- factory presets ----------------------------------------------------------------------

fn band(s: &mut MasterRackSettings, i: usize, freq: f32, gain_db: f32, q: f32) {
    let b = &mut s.eq.bands[i];
    b.enabled = true;
    b.freq = freq;
    b.gain_db = gain_db;
    b.q = q;
}

fn compressor(
    s: &mut MasterRackSettings,
    thr: f32,
    ratio: f32,
    attack: f32,
    release: f32,
    makeup: f32,
    mix: f32,
) {
    let c = &mut s.compressor;
    c.threshold_db = thr;
    c.ratio = ratio;
    c.attack_ms = attack;
    c.release_ms = release;
    c.makeup_db = makeup;
    c.mix = mix;
}

fn on(f: impl FnOnce(&mut MasterRackSettings)) -> MasterRackSettings {
    let mut s = MasterRackSettings {
        active: true,
        ..Default::default()
    };
    f(&mut s);
    s
}

/// A factory preset of the EQ unit alone: it replaces the EQ's settings and leaves the rest of
/// the rack as it is. There are no user EQ presets: what is stored is the whole rack.
#[derive(Clone, Debug, PartialEq)]
pub struct EqPreset {
    pub name: &'static str,
    pub description: &'static str,
    pub eq: MasterEqSettings,
}

/// An EQ from the defaults (every band on and flat, cuts off), changed by `f`.
fn eq_with(f: impl FnOnce(&mut MasterEqSettings)) -> MasterEqSettings {
    let mut eq = MasterEqSettings::default();
    f(&mut eq);
    eq
}

/// Sets EQ band `i` (0 low shelf, 1 to 4 bells, 5 high shelf).
fn eq_band(eq: &mut MasterEqSettings, i: usize, freq: f32, gain_db: f32, q: f32) {
    let b = &mut eq.bands[i];
    b.enabled = true;
    b.freq = freq;
    b.gain_db = gain_db;
    b.q = q;
}

/// Switches a cut filter of the EQ on.
fn eq_cut(cut: &mut CutSettings, freq: f32, steep: bool) {
    cut.enabled = true;
    cut.freq = freq;
    cut.steep = steep;
}

/// The EQ unit's factory presets; the first is the flat EQ.
pub fn eq_presets() -> Vec<EqPreset> {
    vec![
        EqPreset {
            name: "Flat",
            description: "Every band at 0 dB, no cuts.",
            eq: MasterEqSettings::default(),
        },
        EqPreset {
            name: "Smile (Loudness)",
            description: "Lows and highs up, a wide dip in the mids.",
            eq: eq_with(|eq| {
                eq_band(eq, 0, 80.0, 3.5, 0.71);
                eq_band(eq, 2, 900.0, -2.0, 0.6);
                eq_band(eq, 5, 10_000.0, 3.5, 0.71);
            }),
        },
        EqPreset {
            name: "Warm Low End",
            description: "A round bottom, less boxiness, softer top.",
            eq: eq_with(|eq| {
                eq_band(eq, 0, 90.0, 2.5, 0.71);
                eq_band(eq, 1, 250.0, -1.5, 1.0);
                eq_band(eq, 5, 11_000.0, -1.0, 0.71);
            }),
        },
        EqPreset {
            name: "Air & Sparkle",
            description: "Open top end, the sub rumble cut.",
            eq: eq_with(|eq| {
                eq_cut(&mut eq.low_cut, 30.0, false);
                eq_band(eq, 4, 4_500.0, 1.0, 0.9);
                eq_band(eq, 5, 12_000.0, 3.0, 0.71);
            }),
        },
        EqPreset {
            name: "Acid Bite (303)",
            description: "The 303's squelch forward: upper mids up, low mids down.",
            eq: eq_with(|eq| {
                eq_band(eq, 0, 80.0, 1.0, 0.71);
                eq_band(eq, 1, 300.0, -2.0, 1.0);
                eq_band(eq, 2, 1_200.0, 2.5, 1.2);
                eq_band(eq, 3, 3_200.0, 2.0, 1.4);
            }),
        },
        EqPreset {
            name: "808 Sub Boom",
            description: "Deep sub, a clean low end, the mud taken out.",
            eq: eq_with(|eq| {
                eq_cut(&mut eq.low_cut, 25.0, true);
                eq_band(eq, 0, 60.0, 3.5, 0.71);
                eq_band(eq, 1, 200.0, -2.0, 1.2);
            }),
        },
        EqPreset {
            name: "909 Punch",
            description: "Kick weight and click, less cardboard.",
            eq: eq_with(|eq| {
                eq_band(eq, 1, 100.0, 2.0, 1.4);
                eq_band(eq, 2, 450.0, -2.0, 1.0);
                eq_band(eq, 4, 3_500.0, 2.5, 1.2);
            }),
        },
        EqPreset {
            name: "Mud Cleanup",
            description: "Low mids cut, the infrasonics gone.",
            eq: eq_with(|eq| {
                eq_cut(&mut eq.low_cut, 35.0, false);
                eq_band(eq, 1, 300.0, -3.0, 0.9);
                eq_band(eq, 2, 600.0, -1.5, 1.2);
            }),
        },
        EqPreset {
            name: "Wide Top (Mid/Side)",
            description: "The sides brighter, the bass of the sides down (mono low end).",
            eq: eq_with(|eq| {
                eq_band(eq, 0, 120.0, -3.0, 0.71);
                eq.bands[0].target = EqTarget::Side;
                eq_band(eq, 4, 6_500.0, 2.5, 0.8);
                eq.bands[4].target = EqTarget::Side;
                eq_band(eq, 5, 12_000.0, 2.0, 0.71);
                eq.bands[5].target = EqTarget::Side;
            }),
        },
        EqPreset {
            name: "Dark Tape",
            description: "Rolled-off highs, a little body.",
            eq: eq_with(|eq| {
                eq_band(eq, 0, 100.0, 1.5, 0.71);
                eq_band(eq, 3, 2_500.0, -1.0, 1.0);
                eq_band(eq, 5, 8_000.0, -4.0, 0.71);
            }),
        },
        EqPreset {
            name: "Lo-Fi Radio",
            description: "A narrow band with a nasal peak.",
            eq: eq_with(|eq| {
                eq_cut(&mut eq.low_cut, 300.0, true);
                eq_cut(&mut eq.high_cut, 4_000.0, true);
                eq_band(eq, 2, 1_500.0, 4.0, 1.0);
            }),
        },
        EqPreset {
            name: "Telephone",
            description: "The phone line's band, 400 Hz to 3.4 kHz.",
            eq: eq_with(|eq| {
                eq_cut(&mut eq.low_cut, 400.0, true);
                eq_cut(&mut eq.high_cut, 3_400.0, true);
                eq_band(eq, 3, 1_800.0, 6.0, 1.0);
            }),
        },
    ]
}

/// A factory preset of the ORB-Vinyl unit alone: it replaces the unit's settings (its ACTIVE
/// switch aside) and leaves the rest of the rack as it is. Like the EQ's, there are no user
/// ones: what is stored is the whole rack.
#[derive(Clone, Debug, PartialEq)]
pub struct VinylPreset {
    pub name: &'static str,
    pub description: &'static str,
    pub vinyl: VinylSettings,
}

/// The ORB-Vinyl unit's settings: the cartridge, the knobs in the order CRACKLE, DENSITY, HISS,
/// RUMBLE, WOW, FLUTTER, WEAR, and the speed (mix 100 %, the unit on).
fn vinyl(cartridge: Cartridge, knobs: [f32; 7], rpm45: bool) -> VinylSettings {
    let [crackle, density, hiss, rumble, wow, flutter, wear] = knobs;
    VinylSettings {
        enabled: true,
        cartridge,
        crackle,
        density,
        hiss,
        rumble,
        wow,
        flutter,
        wear,
        rpm45,
        mix: 1.0,
    }
}

/// The ORB-Vinyl unit's factory presets; the first is the unit's defaults.
pub fn vinyl_presets() -> Vec<VinylPreset> {
    use Cartridge::*;
    vec![
        VinylPreset {
            name: "Default",
            description: "A played record on a good deck.",
            vinyl: VinylSettings {
                enabled: true,
                ..VinylSettings::default()
            },
        },
        VinylPreset {
            name: "Clean Pressing",
            description: "A new record: a few ticks, almost no hiss.",
            vinyl: vinyl(MovingCoil, [0.1, 0.2, 0.1, 0.05, 0.1, 0.1, 0.0], false),
        },
        VinylPreset {
            name: "Dusty Crate",
            description: "A thrift-shop find: steady crackle and some hiss.",
            vinyl: vinyl(MovingMagnet, [0.55, 0.5, 0.3, 0.2, 0.3, 0.25, 0.35], false),
        },
        VinylPreset {
            name: "Lo-Fi Beats",
            description: "Warm, wobbly and soft on top.",
            vinyl: vinyl(
                MovingMagnet,
                [0.6, 0.35, 0.35, 0.25, 0.45, 0.35, 0.5],
                false,
            ),
        },
        VinylPreset {
            name: "Warped Record",
            description: "A record left in the sun: the pitch sways every turn.",
            vinyl: vinyl(MovingMagnet, [0.4, 0.4, 0.25, 0.3, 0.9, 0.4, 0.4], false),
        },
        VinylPreset {
            name: "Portable Player",
            description: "A ceramic cartridge in a suitcase player at 45.",
            vinyl: vinyl(Ceramic, [0.5, 0.5, 0.4, 0.35, 0.5, 0.55, 0.45], true),
        },
        VinylPreset {
            name: "Shellac 78",
            description: "An old shellac disc: a narrow band and a lot of surface noise.",
            vinyl: vinyl(Shellac, [0.8, 0.7, 0.7, 0.3, 0.35, 0.35, 0.6], true),
        },
        VinylPreset {
            name: "Worn Out",
            description: "Played a thousand times: crackle everywhere, the highs gone.",
            vinyl: vinyl(MovingMagnet, [0.9, 0.85, 0.6, 0.4, 0.4, 0.4, 1.0], false),
        },
        VinylPreset {
            name: "Crackle Only",
            description: "Just the crackle: no hiss, rumble or pitch movement.",
            vinyl: vinyl(MovingCoil, [0.7, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0], false),
        },
    ]
}

/// The factory racks. ORB-LFO2000 is on in all of them (task-266): they have no cables, so no
/// control is modulated.
pub fn factory_presets() -> Vec<Preset> {
    vec![
        Preset {
            name: "Default (Bypass: classic ReBirth)",
            description: "No processing: the 1998 ReBirth sound, bit for bit.",
            settings: MasterRackSettings::default(),
        },
        Preset {
            name: "Console Glue (TG style)",
            description: "Broad shelves, warm console saturation, slow bus compression.",
            settings: on(|s| {
                s.sub_clean.cutoff_hz = 25.0;
                band(s, 0, 100.0, 2.0, 0.6);
                band(s, 2, 1200.0, -0.8, 0.8);
                band(s, 5, 10_000.0, 2.0, 0.6);
                s.saturation.drive = 3.5;
                s.saturation.warmth = 0.6;
                s.saturation.mix = 0.5;
                compressor(s, -10.0, 2.0, 30.0, -1.0, 1.5, 1.0);
                s.compressor.knee_db = 9.0;
                s.limiter.boost_db = 1.0;
            }),
        },
        Preset {
            name: "Acid Club Punch",
            description: "Solid sub bass, 303 presence, fast VCA glue, +3 dB into the limiter.",
            settings: on(|s| {
                s.sub_clean.cutoff_hz = 25.0;
                band(s, 0, 80.0, 3.0, 0.71);
                band(s, 1, 320.0, -1.5, 0.9);
                band(s, 3, 3000.0, 2.5, 0.9);
                band(s, 5, 11_000.0, 3.0, 0.71);
                s.stereo.width = 1.15;
                s.saturation.drive = 3.0;
                s.saturation.warmth = 0.8;
                s.saturation.mix = 0.6;
                compressor(s, -14.0, 4.0, 10.0, 150.0, 3.0, 1.0);
                s.limiter.boost_db = 3.0;
            }),
        },
        Preset {
            name: "90s Warehouse Rave",
            description: "Heavy tape drive, hard bass punch, stereo width 125%.",
            settings: on(|s| {
                s.sub_clean.cutoff_hz = 30.0;
                band(s, 0, 60.0, 4.0, 0.71);
                band(s, 1, 400.0, -2.0, 0.9);
                band(s, 3, 2500.0, 1.5, 0.9);
                band(s, 5, 10_000.0, 2.0, 0.71);
                s.stereo.width = 1.25;
                s.saturation.drive = 5.0;
                s.saturation.warmth = 0.9;
                s.saturation.mix = 0.75;
                compressor(s, -16.0, 4.0, 3.0, 200.0, 4.0, 0.85);
                s.limiter.boost_db = 4.0;
            }),
        },
        Preset {
            name: "Wide & Loud (Club)",
            description: "Mid/side EQ: tight center, open sides; bass mono at 120 Hz.",
            settings: on(|s| {
                s.sub_clean.cutoff_hz = 30.0;
                band(s, 1, 250.0, -1.0, 1.0);
                s.eq.bands[1].target = EqTarget::Mid;
                band(s, 3, 5000.0, 2.5, 0.8);
                s.eq.bands[3].target = EqTarget::Side;
                band(s, 5, 12_000.0, 2.0, 0.71);
                s.stereo.width = 1.3;
                s.stereo.bass_mono_freq = 120.0;
                s.saturation.drive = 2.5;
                compressor(s, -12.0, 3.0, 8.0, -1.0, 2.5, 1.0);
                s.limiter.boost_db = 5.0;
            }),
        },
        Preset {
            name: "Clean & Transparent Master",
            description: "Sub clean, 1.5:1 compression, light shelves, transparent maximizer.",
            settings: on(|s| {
                s.sub_clean.cutoff_hz = 30.0;
                band(s, 0, 80.0, 1.0, 0.71);
                band(s, 5, 12_000.0, 1.5, 0.71);
                s.stereo.width = 1.05;
                s.saturation.drive = 1.0;
                s.saturation.warmth = 0.5;
                s.saturation.mix = 0.3;
                compressor(s, -10.0, 1.5, 30.0, -1.0, 1.5, 1.0);
                s.limiter.boost_db = 1.5;
            }),
        },
        Preset {
            name: "Warm Analog Tape",
            description: "Deep warmth, softened 303 resonances, smooth glue.",
            settings: on(|s| {
                s.sub_clean.cutoff_hz = 25.0;
                band(s, 0, 80.0, 2.0, 0.71);
                band(s, 3, 3200.0, -1.0, 0.9);
                band(s, 5, 10_000.0, 1.0, 0.71);
                s.saturation.drive = 4.5;
                s.saturation.warmth = 1.0;
                s.saturation.mix = 0.85;
                compressor(s, -12.0, 2.0, 10.0, 300.0, 2.5, 0.9);
                s.limiter.boost_db = 2.0;
                s.limiter.ceiling_db = -0.2;
            }),
        },
    ]
}

// ---- small widgets ------------------------------------------------------------------------

fn fmt_db(v: f32) -> String {
    format!("{v:+.1} dB")
}

fn fmt_hz(v: f32) -> String {
    if v >= 1000.0 {
        format!("{:.2} kHz", v / 1000.0)
    } else {
        format!("{v:.0} Hz")
    }
}

fn fmt_ms(v: f32) -> String {
    if v >= 100.0 {
        format!("{v:.0} ms")
    } else {
        format!("{v:.1} ms")
    }
}

/// What a knob turns.
struct Spec<'a> {
    label: &'a str,
    min: f32,
    max: f32,
    log: bool,
    default: f32,
    fmt: fn(f32) -> String,
}

impl<'a> Spec<'a> {
    fn lin(label: &'a str, min: f32, max: f32, default: f32, fmt: fn(f32) -> String) -> Self {
        Self {
            label,
            min,
            max,
            log: false,
            default,
            fmt,
        }
    }

    fn log(label: &'a str, min: f32, max: f32, default: f32, fmt: fn(f32) -> String) -> Self {
        Self {
            label,
            min,
            max,
            log: true,
            default,
            fmt,
        }
    }

    fn to_t(&self, v: f32) -> f32 {
        let t = if self.log {
            (v.max(self.min) / self.min).ln() / (self.max / self.min).ln()
        } else {
            (v - self.min) / (self.max - self.min)
        };
        t.clamp(0.0, 1.0)
    }

    fn value_at(&self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        if self.log {
            self.min * (self.max / self.min).powf(t)
        } else {
            self.min + t * (self.max - self.min)
        }
    }
}

/// A round knob: the panel's knob art after the TEXTURE switch (OFF the TR-808's red knob,
/// 1 the TR-909's, 2 the TB-303's) with a turning pointer. Drag up or down to turn
/// (Shift: fine), the wheel turns it too, a double click sets the default. `text` replaces the
/// value text (the AUTO of the release); a knob that is `locked` does not turn. Returns whether
/// the value changed.
fn knob(ui: &mut Ui, spec: &Spec, value: &mut f32, text: Option<&str>, locked: bool) -> bool {
    knob_with(ui, spec, value, text, locked, &KnobExtra::default())
}

/// What [`knob_with`] adds to a plain knob.
#[derive(Default)]
struct KnobExtra<'a> {
    /// The knob's full name for its value tooltip (`LFO2 to LFO1 Rate`): the tooltip reads
    /// `name: value`.
    tip: Option<&'a str>,
    /// The key of the control the knob edits (with its instance), for a knob whose value is not
    /// the control's field itself (the division index of a synced LFO); else the control is
    /// found by the address of the value.
    key: Option<&'a str>,
    /// Whether the knob is drawn as ORB-LFO2000's own (`lfo_skin`).
    lfo_look: bool,
}

/// [`knob`] with a value tooltip, and a live ring and a driver in the tooltip when a cable
/// modulates the control it edits (see [`live`]).
fn knob_with(
    ui: &mut Ui,
    spec: &Spec,
    value: &mut f32,
    text: Option<&str>,
    locked: bool,
    extra: &KnobExtra,
) -> bool {
    let live = live::find(ui, std::ptr::from_ref(value) as usize, extra.key);
    let sense = if locked {
        Sense::hover()
    } else {
        Sense::click_and_drag()
    };
    let (cell, resp) = ui.allocate_exact_size(CELL, sense);
    let mut t = spec.to_t(*value);
    let before = *value;
    if !locked {
        let fine = ui.input(|i| i.modifiers.shift);
        if resp.dragged() {
            let step = if fine { 1.0 / 800.0 } else { 1.0 / 160.0 };
            t -= resp.drag_delta().y * step;
        }
        if resp.hovered() {
            let wheel = ui.input(|i| i.smooth_scroll_delta.y);
            t += wheel * if fine { 0.0004 } else { 0.0016 };
        }
        let reset = resp.double_clicked();
        if reset {
            t = spec.to_t(spec.default);
        }
        t = t.clamp(0.0, 1.0);
        if reset {
            // the default itself, not its way there and back through a log scale
            *value = spec.default;
        } else if t != spec.to_t(before) {
            *value = spec.value_at(t);
        }
    }
    let center = pos2(cell.center().x, cell.top() + KNOB_SIZE / 2.0 + 8.0);
    if extra.lfo_look {
        let shown = text.map_or_else(|| (spec.fmt)(*value), str::to_string);
        let live_at = live.as_ref().map(|l| l.norm);
        lfo_skin::knob(ui, cell, t, live_at, spec.label, &shown);
        knob_tip(resp, spec, *value, live.as_ref(), locked, extra);
        return *value != before;
    }
    let painter = ui.painter();
    // the scale: eleven ticks over the 270 degrees, lit up to the value
    let lit = (t * 10.0 + 0.001).floor() as i32;
    for i in 0..=10 {
        let a = (-135.0 + 27.0 * i as f32).to_radians();
        let dir = vec2(a.sin(), -a.cos());
        let r0 = KNOB_SIZE / 2.0 + 4.0;
        let color = if !locked && i <= lit { AMBER } else { OFF_LED };
        let width = if i == 0 || i == 10 { 2.0 } else { 1.2 };
        painter.line_segment(
            [center + dir * r0, center + dir * (r0 + 3.5)],
            Stroke::new(width, color),
        );
    }
    if let Some(l) = &live {
        // in the gap between the knob art (radius 21) and the scale ticks (from 25)
        live::ring(painter, center, KNOB_SIZE / 2.0 + 1.8, t, l.norm);
    }
    let knob_rect = Rect::from_center_size(center, Vec2::splat(KNOB_SIZE));
    let texture = ui
        .data(|d| d.get_temp::<RackTexture>(texture_id()))
        .unwrap_or(RackTexture::Off);
    paint_knob_art(ui, texture, knob_rect, t);
    let painter = ui.painter();
    painter.text(
        pos2(cell.center().x, cell.top() + KNOB_SIZE + 24.0),
        Align2::CENTER_TOP,
        spec.label,
        FontId::proportional(10.0),
        LABEL,
    );
    let shown = text.map_or_else(|| (spec.fmt)(*value), str::to_string);
    painter.text(
        pos2(cell.center().x, cell.top() + KNOB_SIZE + 36.0),
        Align2::CENTER_TOP,
        shown,
        FontId::monospace(10.5),
        if locked { LABEL } else { AMBER },
    );
    knob_tip(resp, spec, *value, live.as_ref(), locked, extra);
    *value != before
}

fn knob_tip(
    resp: egui::Response,
    spec: &Spec,
    value: f32,
    live: Option<&live::Live>,
    locked: bool,
    extra: &KnobExtra,
) {
    let mut tip = String::new();
    if let Some(name) = extra.tip {
        tip = format!("{name}: {}", (spec.fmt)(value));
    }
    if let Some(l) = live {
        let eff = (spec.fmt)(l.effective);
        if !tip.is_empty() {
            tip.push('\n');
        }
        tip += &format!("Driven by {}: now {eff} (ring)", l.driver);
    }
    if !locked {
        if !tip.is_empty() {
            tip.push('\n');
        }
        tip += "Drag or wheel: turn. Shift: fine. Double click: reset.";
    }
    if !tip.is_empty() {
        resp.on_hover_text(tip);
    }
}

/// The panel's knob art in `rect` after the TEXTURE switch (OFF the 808's red knob, 1 the
/// 909's, 2 the 303's; the 303's or `knob_22` when the skin lacks it), its pointer at `t` (0 to
/// 1 over the knob's travel). The front's knobs and the back's trim knobs.
fn paint_knob_art(ui: &Ui, texture: RackTexture, rect: Rect, t: f32) {
    let wanted = match texture {
        RackTexture::Off => "knob_808_red",
        RackTexture::Grain => "knob_909",
        RackTexture::Desk => "knob_303",
    };
    let design_name = [wanted, "knob_303"]
        .into_iter()
        .find(|name| art::part(&format!("{name}_body")).is_some())
        .unwrap_or("knob_22");
    let design = art::knob_design(design_name);
    paint_part(ui, &format!("{}_body", design.name), rect);
    let angle = behavior::knob_angle((t * behavior::KNOB_MAX as f32).round() as i32);
    paint_part_rotated(
        ui,
        &format!("{}_pointer", design.name),
        rect,
        Some((
            angle.to_radians(),
            vec2(design.cx / design.w, design.cy / design.h),
        )),
    );
}

/// A switch with an LED. Returns whether it was clicked.
fn led_switch(ui: &mut Ui, label: &str, on: &mut bool) -> bool {
    led_switch_resp(ui, label, on).0
}

/// [`led_switch`] with a tooltip.
fn led_switch_tip(ui: &mut Ui, label: &str, on: &mut bool, tip: &str) -> bool {
    let (clicked, resp) = led_switch_resp(ui, label, on);
    resp.on_hover_text(tip);
    clicked
}

/// [`led_switch`] that also gives its response.
fn led_switch_resp(ui: &mut Ui, label: &str, on: &mut bool) -> (bool, egui::Response) {
    let font = FontId::proportional(11.0);
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, CREAM);
    let size = vec2(galley.size().x + 26.0, 20.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let painter = ui.painter();
    painter.rect_filled(rect, 3.0, if resp.hovered() { PLATE_LIGHT } else { PLATE });
    painter.rect_stroke(rect, 3.0, Stroke::new(1.0, PLATE_EDGE), StrokeKind::Inside);
    let led = pos2(rect.left() + 11.0, rect.center().y);
    if *on {
        painter.circle_filled(led, 6.0, AMBER.gamma_multiply(0.25));
    }
    painter.circle_filled(led, 3.5, if *on { AMBER } else { OFF_LED });
    painter.galley(
        pos2(rect.left() + 21.0, rect.center().y - galley.size().y / 2.0),
        galley,
        CREAM,
    );
    let clicked = resp.clicked();
    if clicked {
        *on = !*on;
    }
    (clicked, resp)
}

/// A row of exclusive buttons; returns the index clicked.
fn choice(ui: &mut Ui, labels: &[&str], current: usize) -> Option<usize> {
    let mut hit = None;
    for (i, label) in labels.iter().enumerate() {
        let galley = ui.painter().layout_no_wrap(
            label.to_string(),
            FontId::proportional(10.5),
            if i == current { Color32::BLACK } else { CREAM },
        );
        let (rect, resp) =
            ui.allocate_exact_size(vec2(galley.size().x + 14.0, 20.0), Sense::click());
        let painter = ui.painter();
        let fill = if i == current {
            AMBER
        } else if resp.hovered() {
            PLATE_LIGHT
        } else {
            PLATE
        };
        painter.rect_filled(rect, 3.0, fill);
        painter.rect_stroke(rect, 3.0, Stroke::new(1.0, PLATE_EDGE), StrokeKind::Inside);
        painter.galley(rect.center() - galley.size() / 2.0, galley, CREAM);
        if resp.clicked() {
            hit = Some(i);
        }
    }
    hit
}

/// The head of a rack screw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ScrewHead {
    /// A flat slot.
    Slotted,
    /// A cross.
    Phillips,
}

/// The units whose plates are held by Phillips screws; the others have slotted ones.
const PHILLIPS_UNITS: [&str; 5] = [
    "METERS",
    "ORB-EQ1",
    "ORB-Vinyl",
    "ORB-VCA200",
    "ORB-ClassComp",
];

/// The head of the screws of the unit titled `title`.
fn screw_head(title: &str) -> ScrewHead {
    if PHILLIPS_UNITS.iter().any(|p| title.starts_with(p)) {
        ScrewHead::Phillips
    } else {
        ScrewHead::Slotted
    }
}

/// A screw's turn (egui temp data under the screw's id): the angle it is tight at, how far it
/// is loosened counterclockwise from there (radians; slightly negative while a clockwise drag
/// gives elastically) and its spin in radians a second (clockwise positive), which carries on
/// after a drag and slows down.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct ScrewTurn {
    tight: f32,
    loose: f32,
    spin: f32,
}

/// Radians a screw turns per point of vertical drag.
const SCREW_TURN_PER_POINT: f32 = 0.06;
/// How fast a spinning screw slows down (per second, exponential).
const SCREW_FRICTION: f32 = 2.5;
/// The elastic give of a tight screw, in radians (about 6 degrees): a clockwise drag turns it
/// at most this far past the tight position.
const SCREW_GIVE: f32 = 0.1;
/// How fast the give springs back once the screw is let go (per second, exponential).
const SCREW_SPRING: f32 = 20.0;

impl ScrewTurn {
    /// A tight screw at the angle its id gives, so the screws do not all line up.
    fn start(id: egui::Id) -> Self {
        Self {
            tight: (id.value() % 6283) as f32 / 1000.0,
            loose: 0.0,
            spin: 0.0,
        }
    }

    /// The angle it is drawn at, in radians.
    fn angle(&self) -> f32 {
        (self.tight - self.loose).rem_euclid(std::f32::consts::TAU)
    }

    /// One frame of `dt` seconds: `drag` is the vertical drag in points (up turns clockwise)
    /// while the screw is held, `None` once it is let go. Returns whether it still moves.
    fn step(&mut self, drag: Option<f32>, dt: f32) -> bool {
        match drag {
            Some(dy) => {
                let da = -dy * SCREW_TURN_PER_POINT;
                self.loose -= da;
                if self.loose < -SCREW_GIVE {
                    self.loose = -SCREW_GIVE;
                }
                // the spin it is let go with: the recent speed of the drag
                if dt > 0.0 {
                    self.spin = 0.6 * self.spin + 0.4 * da / dt;
                }
                if self.loose <= 0.0 && da >= 0.0 {
                    // held at the tight position (or its give), turning clockwise or not at
                    // all: no spin, whatever a drag the other way left
                    self.spin = 0.0;
                }
            }
            None => {
                self.loose -= self.spin * dt;
                self.spin *= (-SCREW_FRICTION * dt).exp();
                if self.spin.abs() < 0.05 {
                    self.spin = 0.0;
                }
                if self.loose <= 0.0 && self.spin > 0.0 {
                    // a free spin that reaches the tight position stops dead
                    self.loose = 0.0;
                    self.spin = 0.0;
                }
                if self.loose < 0.0 {
                    // the give springs back
                    self.loose *= (-SCREW_SPRING * dt).exp();
                    if self.loose > -1e-4 {
                        self.loose = 0.0;
                    }
                }
            }
        }
        drag.is_none() && (self.spin != 0.0 || self.loose < 0.0)
    }
}

/// The id of a widget that is one of a kind in the rack (a screw, an EQ handle): `key` itself.
/// In a picture of the module column (`column.rs` draws the fronts again, small and disabled)
/// it is under the picture's `ui`, apart from the rack's.
fn widget_id(ui: &Ui, key: impl std::hash::Hash + std::fmt::Debug) -> egui::Id {
    if ui.is_enabled() {
        egui::Id::unique(key)
    } else {
        ui.unique_id().with(key)
    }
}

/// A rack screw the mouse turns: drag up or down to turn it; let go while it turns and it spins
/// on, slowing down. Only the look: it holds nothing.
fn screw(ui: &mut Ui, c: Pos2, id: egui::Id, head: ScrewHead) {
    let resp = ui.interact(
        Rect::from_center_size(c, Vec2::splat(12.0)),
        id,
        Sense::drag(),
    );
    let dt = ui.input(|i| i.stable_dt).min(0.1);
    let mut turn = ui
        .data(|d| d.get_temp::<ScrewTurn>(id))
        .unwrap_or_else(|| ScrewTurn::start(id));
    let drag = resp.dragged().then(|| resp.drag_delta().y);
    if turn.step(drag, dt) {
        ui.ctx().request_repaint();
    }
    // the cursor stays the normal one: the screws are a hidden detail
    ui.data_mut(|d| d.insert_temp(id, turn));

    let painter = ui.painter();
    let face = if resp.hovered() || resp.dragged() {
        Color32::from_rgb(0x64, 0x67, 0x6e)
    } else {
        Color32::from_rgb(0x58, 0x5b, 0x61)
    };
    painter.circle_filled(c, 4.0, face);
    painter.circle_stroke(
        c,
        4.0,
        Stroke::new(1.0, Color32::from_rgb(0x1a, 0x1b, 0x1d)),
    );
    // the lamp's glint stays put while the head turns
    painter.circle_filled(c + vec2(-1.4, -1.5), 1.1, Color32::from_white_alpha(28));
    let angle = turn.angle();
    let dir = vec2(angle.cos(), angle.sin());
    let groove = Color32::from_rgb(0x20, 0x21, 0x24);
    match head {
        ScrewHead::Slotted => {
            painter.line_segment([c - dir * 2.9, c + dir * 2.9], Stroke::new(1.2, groove));
        }
        ScrewHead::Phillips => {
            let cross = vec2(-dir.y, dir.x);
            for d in [dir, cross] {
                painter.line_segment([c - d * 2.5, c + d * 2.5], Stroke::new(1.1, groove));
            }
            painter.circle_filled(c, 0.9, groove);
        }
    }
}

/// Where `rack_ui` leaves the TEXTURE switch for the units (egui temp data).
fn texture_id() -> egui::Id {
    egui::Id::unique("master_rack_texture")
}

/// Where `rack_ui` leaves the least height of the next unit's plate (egui temp data): the
/// height its rear plate needs, so the front and the back keep the same heights.
fn min_height_id() -> egui::Id {
    egui::Id::unique("master_rack_unit_min_height")
}

/// The lift over a textured plate, so the plate stands off the flat background (the desk's
/// gradient ends at about the background's color).
const PLATE_LIFT: Color32 = Color32::from_rgba_premultiplied(14, 14, 14, 14);

/// The panel's grain (`rack_grain`) in the Grain Tone.
fn grain_plate(ui: &Ui, r: Rect) -> Shape {
    // the panel's plates take the Grain Tone in the classic skin only (`paint_part_with`)
    let grain = if art::ui_variant() == crate::settings::UiVariant::Classic {
        art::grain()
    } else {
        art::GrainTransform::None
    };
    part_plate(ui, "rack_grain", 1.0, r, grain, PLATE)
}

/// The part `name`, a plate's face, drawn at `scale` points a pixel and cut to `r` without
/// stretching; `plain` is the color without it.
fn part_plate(
    ui: &Ui,
    name: &str,
    scale: f32,
    r: Rect,
    grain: art::GrainTransform,
    plain: Color32,
) -> Shape {
    let Some(part) = art::part(name) else {
        return Shape::rect_filled(r, 3.0, plain);
    };
    let units = vec2(part.w, part.h) * scale;
    // one texel per physical pixel, the zoom included (task-209)
    let pixels = (units * crate::app::layer_pixels_per_point(ui)).round();
    let options = egui::TextureOptions::LINEAR;
    let Some(tex) =
        crate::app::part_texture(ui.ctx(), part.uri, part.svg, pixels, units, options, grain)
    else {
        return Shape::rect_filled(r, 3.0, plain);
    };
    // a plate bigger than the art takes all of it, slightly stretched
    let uv = Rect::from_min_max(
        Pos2::ZERO,
        pos2(
            (r.width() / units.x).min(1.0),
            (r.height() / units.y).min(1.0),
        ),
    );
    let mut m = egui::Mesh::with_texture(tex.id);
    m.add_rect_with_uv(r, uv, Color32::WHITE);
    Shape::mesh(m)
}

/// One rack unit: a plate with screws, the unit's name and, when it has one, its on/off switch.
/// The plate is flat, the panel's grain in the Grain Tone (TEXTURE 1) or the desk's surface
/// (TEXTURE 2), after the rack's TEXTURE switch. `add` draws the unit's controls and says
/// whether one changed; the result is whether the switch or a control changed.
fn unit(
    ui: &mut Ui,
    title: &str,
    on: Option<&mut bool>,
    add: impl FnOnce(&mut Ui) -> bool,
) -> bool {
    unit_with(ui, title, on, |_| false, add)
}

/// [`unit`] with `header`: controls drawn at the right of the title row (after the on/off
/// switch, if any), such as the meter's view switch. It says whether one changed.
fn unit_with(
    ui: &mut Ui,
    title: &str,
    on: Option<&mut bool>,
    header: impl FnOnce(&mut Ui) -> bool,
    add: impl FnOnce(&mut Ui) -> bool,
) -> bool {
    unit_frame(ui, title, |ui| {
        let mut changed = false;
        ui.horizontal(|ui| {
            unit_title(ui, title);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(on) = on
                    && led_switch(ui, "ACTIVE", on)
                {
                    changed = true;
                }
                changed |= header(ui);
            });
        });
        ui.add_space(2.0);
        add(ui) | changed
    })
}

/// The height of a [`unit_row`]'s row: with the frame's margins the plate is 78 points high,
/// as the small rear plates are.
const UNIT_ROW_H: f32 = 60.0;

/// A plate that is one row, its title and then what `add` draws, all centered in it.
fn unit_row(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui) -> bool) -> bool {
    unit_frame(ui, title, |ui| {
        let size = vec2(ui.available_width(), UNIT_ROW_H);
        let layout = egui::Layout::left_to_right(egui::Align::Center);
        ui.allocate_ui_with_layout(size, layout, |ui| {
            ui.set_min_size(size);
            unit_title(ui, title);
            add(ui)
        })
        .inner
    })
}

fn unit_title(ui: &mut Ui, title: &str) {
    ui.label(RichText::new(title).size(12.0).strong().color(AMBER));
}

/// The plate of [`unit_with`] and [`unit_row`]: the frame, its surface, the screws of `title`
/// and the gap under it; `content` draws inside it and says whether something changed.
fn unit_frame(ui: &mut Ui, title: &str, content: impl FnOnce(&mut Ui) -> bool) -> bool {
    let texture = ui
        .data(|d| d.get_temp::<RackTexture>(texture_id()))
        .unwrap_or(RackTexture::Off);
    let textured = texture != RackTexture::Off;
    // the least height `rack_ui` asks for (the back's CV strip), taken by this unit only
    let min_h = ui
        .data_mut(|d| d.remove_temp::<f32>(min_height_id()))
        .unwrap_or(0.0);
    // the textured plate goes under the controls: its place is reserved now, filled once the
    // unit's size is known
    let surface = ui.painter().add(Shape::Noop);
    let out = egui::Frame::new()
        .fill(if textured {
            Color32::TRANSPARENT
        } else {
            PLATE
        })
        .stroke(Stroke::new(1.0, PLATE_EDGE))
        .corner_radius(3.0)
        .inner_margin(Margin::symmetric(16, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            // the plate's outer height: the content, the margins (8 + 8) and the stroke (1 + 1)
            ui.set_min_height((min_h - 18.0).max(0.0));
            content(ui)
        });
    let changed = out.inner;
    let r = out.response.rect;
    match texture {
        RackTexture::Off => {}
        RackTexture::Grain => ui.painter().set(surface, grain_plate(ui, r)),
        RackTexture::Desk => {
            let lift = Shape::rect_filled(r, 3.0, PLATE_LIFT);
            let plate = Shape::Vec(vec![crate::backdrop::surface_shape(ui, r), lift]);
            ui.painter().set(surface, plate);
        }
    }
    let painter = ui.painter();
    painter.line_segment(
        [
            r.left_top() + vec2(3.0, 1.0),
            r.right_top() + vec2(-3.0, 1.0),
        ],
        Stroke::new(1.0, PLATE_LIGHT),
    );
    let head = screw_head(title);
    for (k, c) in [
        r.left_top() + vec2(8.0, 8.0),
        r.right_top() + vec2(-8.0, 8.0),
        r.left_bottom() + vec2(8.0, -8.0),
        r.right_bottom() + vec2(-8.0, -8.0),
    ]
    .into_iter()
    .enumerate()
    {
        screw(ui, c, widget_id(ui, ("master_rack_screw", title, k)), head);
    }
    ui.add_space(PLATE_GAP);
    changed
}

/// The gap under each plate.
const PLATE_GAP: f32 = 6.0;

// ---- meters -------------------------------------------------------------------------------

fn to_db(linear: f32) -> f32 {
    20.0 * linear.max(1e-5).log10()
}

/// A horizontal LED bar of `db` between `lo` and `hi`; `from_right` fills it from the right (a
/// gain reduction meter). `hold` draws a marker.
fn led_bar(
    ui: &mut Ui,
    label: &str,
    db: f32,
    lo: f32,
    hi: f32,
    from_right: bool,
    hold: Option<f32>,
) {
    const SEGMENTS: usize = 48;
    ui.horizontal(|ui| {
        let (lab, _) = ui.allocate_exact_size(vec2(34.0, 12.0), Sense::hover());
        ui.painter().text(
            lab.left_center(),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(10.0),
            LABEL,
        );
        let width = (ui.available_width() - 64.0).clamp(80.0, 420.0);
        let (rect, _) = ui.allocate_exact_size(vec2(width, 11.0), Sense::hover());
        let painter = ui.painter();
        painter.rect_filled(rect.expand(2.0), 2.0, WELL);
        let seg_w = rect.width() / SEGMENTS as f32;
        for i in 0..SEGMENTS {
            let f = (i as f32 + 0.5) / SEGMENTS as f32;
            let span = hi - lo;
            let (lit, color) = if from_right {
                // the reduction in dB at this segment, counted from the right end
                let d = span * (1.0 - f);
                let color = if d < 3.0 {
                    GREEN
                } else if d < 8.0 {
                    YELLOW
                } else {
                    RED
                };
                (d <= db, color)
            } else {
                let level = lo + span * f;
                let color = if level < hi - 12.0 {
                    GREEN
                } else if level < hi - 3.0 {
                    YELLOW
                } else {
                    RED
                };
                (level <= db, color)
            };
            let x = rect.left() + i as f32 * seg_w;
            let seg =
                Rect::from_min_size(pos2(x + 0.5, rect.top()), vec2(seg_w - 1.0, rect.height()));
            painter.rect_filled(seg, 0.0, if lit { color } else { OFF_LED });
        }
        if let Some(h) = hold {
            let f = ((h - lo) / (hi - lo)).clamp(0.0, 1.0);
            let x = rect.left() + f * rect.width();
            painter.line_segment(
                [pos2(x, rect.top() - 1.0), pos2(x, rect.bottom() + 1.0)],
                Stroke::new(1.5, CREAM),
            );
        }
        ui.label(
            RichText::new(format!("{db:.1}"))
                .monospace()
                .size(10.5)
                .color(CREAM),
        );
    });
}

/// The loudness readout: big LED-like digits.
fn lufs_readout(ui: &mut Ui, label: &str, lufs: f32) {
    ui.vertical(|ui| {
        let text = if lufs <= -69.5 {
            "-inf".to_string()
        } else {
            format!("{lufs:.1}")
        };
        ui.label(RichText::new(text).monospace().size(24.0).color(GREEN));
        ui.label(RichText::new(label).size(9.5).color(LABEL));
    });
}

/// The phase correlation: -1 (out of phase) to +1 (mono).
fn correlation_bar(ui: &mut Ui, value: f32) {
    ui.horizontal(|ui| {
        let (lab, _) = ui.allocate_exact_size(vec2(34.0, 12.0), Sense::hover());
        ui.painter().text(
            lab.left_center(),
            Align2::LEFT_CENTER,
            "PHASE",
            FontId::proportional(10.0),
            LABEL,
        );
        let (rect, _) = ui.allocate_exact_size(vec2(140.0, 11.0), Sense::hover());
        let painter = ui.painter();
        painter.rect_filled(rect.expand(2.0), 2.0, WELL);
        let mid = rect.center().x;
        painter.line_segment(
            [pos2(mid, rect.top()), pos2(mid, rect.bottom())],
            Stroke::new(1.0, PLATE_EDGE),
        );
        let x = mid + value.clamp(-1.0, 1.0) * rect.width() / 2.0;
        let color = if value < 0.0 { RED } else { GREEN };
        painter.rect_filled(
            Rect::from_x_y_ranges(x.min(mid)..=x.max(mid), rect.y_range()),
            0.0,
            color,
        );
        ui.label(
            RichText::new(format!("{value:+.2}"))
                .monospace()
                .size(10.5)
                .color(CREAM),
        );
    });
}

// ---- the EQ -------------------------------------------------------------------------------

const GRAPH_H: f32 = 200.0;
const GRAPH_DB: f32 = 15.0;
const F_MIN: f32 = 20.0;
const F_MAX: f32 = 20_000.0;

fn freq_to_x(rect: Rect, f: f32) -> f32 {
    rect.left() + rect.width() * (f / F_MIN).ln() / (F_MAX / F_MIN).ln()
}

fn x_to_freq(rect: Rect, x: f32) -> f32 {
    let t = ((x - rect.left()) / rect.width()).clamp(0.0, 1.0);
    F_MIN * (F_MAX / F_MIN).powf(t)
}

fn db_to_y(rect: Rect, db: f32) -> f32 {
    rect.top() + rect.height() * (GRAPH_DB - db) / (2.0 * GRAPH_DB)
}

/// The response curve of ORB-EQ1 `inst` with a draggable handle per band. Returns whether a
/// setting changed.
fn eq_graph(ui: &mut Ui, rack: &mut MasterRack, inst: usize, width: f32) -> bool {
    let mut changed = false;
    let (rect, _) = ui.allocate_exact_size(vec2(width, GRAPH_H), Sense::hover());
    let painter = ui.painter_at(rect.expand(2.0));
    painter.rect_filled(rect, 3.0, WELL);
    // the grid
    for db in [-12.0f32, -6.0, 0.0, 6.0, 12.0] {
        let y = db_to_y(rect, db);
        let c = if db == 0.0 {
            PLATE_LIGHT
        } else {
            Color32::from_rgb(0x1e, 0x20, 0x23)
        };
        painter.line_segment(
            [pos2(rect.left(), y), pos2(rect.right(), y)],
            Stroke::new(1.0, c),
        );
        painter.text(
            pos2(rect.left() + 3.0, y - 1.0),
            Align2::LEFT_BOTTOM,
            format!("{db:+.0}"),
            FontId::proportional(8.5),
            LABEL,
        );
    }
    for (f, name) in [
        (50.0f32, "50"),
        (100.0, "100"),
        (200.0, "200"),
        (500.0, "500"),
        (1000.0, "1k"),
        (2000.0, "2k"),
        (5000.0, "5k"),
        (10_000.0, "10k"),
    ] {
        let x = freq_to_x(rect, f);
        painter.line_segment(
            [pos2(x, rect.top()), pos2(x, rect.bottom())],
            Stroke::new(1.0, Color32::from_rgb(0x1e, 0x20, 0x23)),
        );
        painter.text(
            pos2(x + 2.0, rect.bottom() - 2.0),
            Align2::LEFT_BOTTOM,
            name,
            FontId::proportional(8.5),
            LABEL,
        );
    }
    let s = rack.settings.banks[inst];
    let y0 = db_to_y(rect, 0.0);
    // the total curve, filled to the 0 dB line
    let n = (rect.width() / 2.0) as usize;
    let mut points = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let x = rect.left() + rect.width() * i as f32 / n as f32;
        let db = response_db(&s, x_to_freq(rect, x) as f64) as f32;
        let y = db_to_y(rect, db.clamp(-GRAPH_DB, GRAPH_DB));
        painter.line_segment(
            [pos2(x, y0), pos2(x, y)],
            Stroke::new(2.0, AMBER.gamma_multiply(0.14)),
        );
        points.push(pos2(x, y));
    }
    // the selected band's own curve
    let sel = rack.eq_band[inst].min(EQ_BANDS - 1);
    let band_color = BAND_COLORS[sel];
    let own: Vec<Pos2> = (0..=n)
        .map(|i| {
            let x = rect.left() + rect.width() * i as f32 / n as f32;
            let db = band_response_db(sel, &s.eq.bands[sel], x_to_freq(rect, x) as f64) as f32;
            pos2(x, db_to_y(rect, db.clamp(-GRAPH_DB, GRAPH_DB)))
        })
        .collect();
    painter.add(Shape::line(
        own,
        Stroke::new(1.0, band_color.gamma_multiply(0.8)),
    ));
    painter.add(Shape::line(points, Stroke::new(2.0, AMBER)));
    // the handles
    for i in 0..EQ_BANDS {
        let b = rack.settings.banks[inst].eq.bands[i];
        let pos = pos2(
            freq_to_x(rect, b.freq),
            db_to_y(rect, b.gain_db.clamp(-GRAPH_DB, GRAPH_DB)),
        );
        let hit = Rect::from_center_size(pos, Vec2::splat(18.0));
        let resp = ui.interact(
            hit,
            widget_id(ui, ("eq_handle", inst, i)),
            Sense::click_and_drag(),
        );
        if resp.clicked() || resp.drag_started() {
            rack.eq_band[inst] = i;
        }
        if resp.dragged()
            && let Some(p) = resp.interact_pointer_pos()
        {
            let band = &mut rack.settings.banks[inst].eq.bands[i];
            band.freq = x_to_freq(rect, p.x).clamp(F_MIN, F_MAX);
            let db = GRAPH_DB - (p.y - rect.top()) / rect.height() * 2.0 * GRAPH_DB;
            band.gain_db = ((db * 10.0).round() / 10.0).clamp(-12.0, 12.0);
            band.enabled = true;
            changed = true;
        }
        if resp.double_clicked() {
            rack.settings.banks[inst].eq.bands[i].gain_db = 0.0;
            changed = true;
        }
        let color = if b.enabled { BAND_COLORS[i] } else { OFF_LED };
        let chosen = i == rack.eq_band[inst];
        let radius = if chosen { 7.0 } else { 5.5 };
        painter.circle_filled(pos, radius, color);
        painter.circle_stroke(
            pos,
            radius,
            Stroke::new(if chosen { 2.0 } else { 1.0 }, Color32::BLACK),
        );
        painter.text(
            pos,
            Align2::CENTER_CENTER,
            (i + 1).to_string(),
            FontId::proportional(8.0),
            Color32::BLACK,
        );
        resp.on_hover_text(format!(
            "{}: drag to move, double click to zero",
            BAND_NAMES[i]
        ));
    }
    painter.rect_stroke(rect, 3.0, Stroke::new(1.0, PLATE_EDGE), StrokeKind::Inside);
    changed
}

/// The knobs of the selected band: gain, frequency, Q, and which signal it works on.
fn band_panel(ui: &mut Ui, rack: &mut MasterRack, inst: usize) -> bool {
    let mut changed = false;
    let i = rack.eq_band[inst].min(EQ_BANDS - 1);
    // the band's own frequency and Q as the engine has them, for a double click
    let default = MasterRackSettings::default().eq.bands[i];
    let b = &mut rack.settings.banks[inst].eq.bands[i];
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(BAND_NAMES[i])
                .strong()
                .size(12.0)
                .color(BAND_COLORS[i]),
        );
        ui.add_space(8.0);
        changed |= led_switch(ui, "ON", &mut b.enabled);
    });
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        changed |= knob(
            ui,
            &Spec::lin("GAIN", -12.0, 12.0, 0.0, fmt_db),
            &mut b.gain_db,
            None,
            false,
        );
        changed |= knob(
            ui,
            &Spec::log("FREQ", F_MIN, F_MAX, default.freq, fmt_hz),
            &mut b.freq,
            None,
            false,
        );
        changed |= knob(
            ui,
            &Spec::log("Q", 0.3, 10.0, default.q, |v| format!("{v:.2}")),
            &mut b.q,
            None,
            false,
        );
    });
    let cur = match b.target {
        EqTarget::Stereo => 0,
        EqTarget::Mid => 1,
        EqTarget::Side => 2,
    };
    ui.add_space(UNDER_KNOBS_GAP);
    ui.horizontal(|ui| {
        ui.label(RichText::new("WORKS ON").size(10.0).color(LABEL));
        if let Some(k) = choice(ui, &["STEREO", "MID", "SIDE"], cur) {
            b.target = [EqTarget::Stereo, EqTarget::Mid, EqTarget::Side][k];
            changed = true;
        }
    });
    changed
}

/// The six band buttons under the graph.
fn band_strip(ui: &mut Ui, rack: &mut MasterRack, inst: usize, width: f32) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let w = (width - 4.0 * (EQ_BANDS - 1) as f32) / EQ_BANDS as f32;
        for (i, color) in BAND_COLORS.iter().copied().enumerate().take(EQ_BANDS) {
            let (rect, resp) = ui.allocate_exact_size(vec2(w, 22.0), Sense::click());
            let b = rack.settings.banks[inst].eq.bands[i];
            let painter = ui.painter();
            let sel = i == rack.eq_band[inst];
            painter.rect_filled(rect, 3.0, if sel { PLATE_LIGHT } else { PLATE });
            painter.rect_stroke(
                rect,
                3.0,
                Stroke::new(
                    if sel { 1.5 } else { 1.0 },
                    if sel { color } else { PLATE_EDGE },
                ),
                StrokeKind::Inside,
            );
            painter.circle_filled(
                rect.left_center() + vec2(9.0, 0.0),
                3.5,
                if b.enabled { color } else { OFF_LED },
            );
            painter.text(
                rect.center() + vec2(6.0, 0.0),
                Align2::CENTER_CENTER,
                format!("{} {}", i + 1, fmt_db(b.gain_db)),
                FontId::proportional(10.0),
                CREAM,
            );
            if resp.clicked() {
                rack.eq_band[inst] = i;
            }
        }
    });
}

// ---- the window ---------------------------------------------------------------------------

/// The rack window's width, fixed: only its height can be changed. The module column adds its
/// own while it is shown (`column::COLUMN_W`).
pub const WINDOW_W: f32 = 960.0;
/// The rack window's height when it first opens (less on a short screen): the four machine plates
/// and what showed before them (task-275). And its least height.
const WINDOW_H: f32 = 780.0 + 4.0 * machine::HEIGHT;
const WINDOW_MIN_H: f32 = 420.0;
/// The window's least width: the top bar fits at any zoom.
const WINDOW_MIN_W: f32 = 600.0;
/// How far left of the panel's center the window first opens, in points: centered exactly, it
/// would sit too squarely on the panel.
pub const WINDOW_LEFT_OF_CENTER: f32 = 38.0;

/// The center the rack window first opens at: the panel's center, [`WINDOW_LEFT_OF_CENTER`] to
/// the left.
pub fn window_start_center(panel: Rect) -> Pos2 {
    panel.center() - vec2(WINDOW_LEFT_OF_CENTER, 0.0)
}

/// The id of the rack's window.
pub(crate) fn window_id() -> egui::Id {
    egui::Id::unique("master_rack_window")
}

/// Shows the window. `panel` is where the main panel is drawn (the window first opens centered
/// on it, a little to the left). Returns whether a setting changed (the app sends the rack to
/// the player).
pub fn show(ctx: &egui::Context, rack: &mut MasterRack, panel: Rect) -> bool {
    // the last frame's: dropped when this one draws no scroll area
    let scroll_to = rack.edge_scroll.take();
    if !rack.open {
        return false;
    }
    let mut changed = false;
    let mut open = true;
    // the peak holds fall 18 dB a second
    let dt = ctx.input(|i| i.stable_dt).min(0.1);
    let m = rack.meters;
    for (h, peak) in rack.hold.iter_mut().zip([m.output_peak_l, m.output_peak_r]) {
        *h = to_db(peak).max(*h - 18.0 * dt);
    }
    rack.meter_step(dt);
    let height = WINDOW_H.min(panel.height() - 40.0).max(WINDOW_MIN_H);
    rack.zoom = clamp_zoom(rack.zoom);
    // the module column widens the window while it is shown
    let column_w = rack.column.width();
    // the width follows the zoom, within the screen; the top bar always fits
    let room = ctx.content_rect().width() - 20.0;
    let width_with = |column: f32| {
        (WINDOW_W * rack.zoom + column)
            .min(room)
            .max(WINDOW_MIN_W + column)
    };
    let width = width_with(column_w);
    let grown = width_with(column::COLUMN_W) - width_with(0.0);
    let id = window_id();
    let mut window = egui::Window::new("OpenRB-F38  Master Rack")
        .id(id)
        .open(&mut open)
        // the first open only: afterwards the window stays where the user left it
        .pivot(Align2::CENTER_CENTER)
        .default_pos(window_start_center(panel))
        .default_height(height)
        // the width is set by the zoom; the height follows the user
        .min_width(width)
        .max_width(width)
        .min_height(WINDOW_MIN_H)
        .resizable([false, true]);
    // the column opens and closes to the left: the rack stays where it is on the screen
    let shift = rack.column.take_shift(grown);
    if shift != 0.0
        && let Some(at) = egui::AreaState::load(ctx, id).and_then(|s| s.pivot_pos)
    {
        // not movable in this frame, or the window takes back the place it had (a title bar
        // drag's way in egui 0.37)
        window = window.current_pos(at + vec2(shift, 0.0)).movable(false);
    }
    window.show(ctx, |ui| {
        // the fixed bar: it stays at the top while the rack scrolls under it
        top_bar(ui, rack);
        let all = ui.available_rect_before_wrap();
        if column_w > 0.0 {
            let right = all.left() + column_w - column::GAP;
            let r = Rect::from_min_max(all.min, pos2(right, all.bottom()));
            column::column_ui(ui, rack, r);
        }
        let rest = Rect::from_min_max(all.min + vec2(column_w, 0.0), all.max);
        let mut view = None;
        ui.scope_builder(egui::UiBuilder::new().max_rect(rest), |ui| {
            let mut area = egui::ScrollArea::both().auto_shrink([false, false]);
            if let Some(offset) = scroll_to {
                area = area.vertical_scroll_offset(offset);
            }
            let out = area.show(ui, |ui| {
                changed |= zoomed_rack_ui(ui, rack);
            });
            view = Some((out.inner_rect, out.content_size.y, out.state));
        });
        changed |= column::hand_ui(ui, rack);
        // after the hands, so that a drop or an Escape of this frame stops it at once
        let held = rack.column.holds() || rack.cv.grab.is_some();
        if let Some((view, content, state)) = view {
            let offset = state.clamped_offset().y;
            rack.edge_scroll = edge_scroll::next(ui.ctx(), held, view, content, offset);
        }
    });
    rack.open = open;
    if !open {
        rack.column.let_go();
    }
    if rack.open {
        // the meters move while the rack is on
        ctx.request_repaint_after(Duration::from_millis(33));
    }
    changed
}

/// The bar fixed above the rack, low and outside its scroll area: MODULES (the module column),
/// the skin (SKIN 1 flat, 2 the panel's grain, 3 the desk's texture), FLIP RACK, CABLES ANIM and
/// the ZOOM. The window's look only: no player change (the app saves the last ones as
/// `rack_texture`, `rack_cable_anim` and `rack_zoom`).
fn top_bar(ui: &mut Ui, rack: &mut MasterRack) {
    let frame = egui::Frame::new()
        .fill(BG)
        .stroke(Stroke::new(1.0, PLATE_EDGE))
        .corner_radius(3.0)
        .inner_margin(Margin::symmetric(8, 4));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let mut shown = rack.column.shown();
            let tip = "Show or hide the modules that can be dragged into the rack";
            if led_switch_tip(ui, "MODULES", &mut shown, tip) {
                rack.column.show(shown);
            }
            let mut lit = rack.texture != RackTexture::Off;
            if led_switch(ui, rack.texture.label(), &mut lit) {
                rack.texture = rack.texture.next();
            }
            let flip = egui::Button::new(RichText::new("FLIP RACK").size(11.0));
            if ui
                .add(flip)
                .on_hover_text("Turn the rack around to see the cables (Tab)")
                .clicked()
            {
                rack.flip();
            }
            let mut anim = rack.cable_anim;
            if led_switch(ui, "CABLES ANIM", &mut anim) {
                rack.cable_anim = anim;
            }
            ui.label(RichText::new("ZOOM").size(10.0).color(LABEL));
            // buttons, not a slider: a slider's value field would take the focus on Tab
            let out = egui::Button::new(RichText::new("−").size(13.0)).min_size(vec2(24.0, 20.0));
            if ui
                .add_enabled(rack.zoom > ZOOM_MIN + 1e-3, out)
                .on_hover_text("Zoom out")
                .clicked()
            {
                rack.zoom = zoom_step(rack.zoom, -1.0);
            }
            let value = RichText::new(format!("{:.2}x", rack.zoom))
                .size(11.0)
                .color(CREAM);
            if ui
                .add(egui::Label::new(value).sense(Sense::click()))
                .on_hover_text("The rack's size, 0.75x to 1.5x (click: 1x)")
                .clicked()
            {
                rack.zoom = 1.0;
            }
            let zin = egui::Button::new(RichText::new("+").size(13.0)).min_size(vec2(24.0, 20.0));
            if ui
                .add_enabled(rack.zoom < ZOOM_MAX - 1e-3, zin)
                .on_hover_text("Zoom in")
                .clicked()
            {
                rack.zoom = zoom_step(rack.zoom, 1.0);
            }
        });
    });
    ui.add_space(4.0);
}

/// The rack at its zoom. At 1x it is drawn in place; else it is laid out at its 1x width in a
/// layer above the window's that egui scales by the zoom (graphics and the pointer alike), and
/// the scroll area holds its scaled size. What is rasterized is rasterized at the size on the
/// screen (task-209): the parts' textures through `app::layer_pixels_per_point`, the text by
/// [`zoom::sharp_text`]; the layer starts on a physical pixel, so texels fall on pixels.
fn zoomed_rack_ui(ui: &mut Ui, rack: &mut MasterRack) -> bool {
    let zoom = rack.zoom;
    if (zoom - 1.0).abs() < 1e-3 {
        let top = ui.cursor().min;
        let width = ui.available_width();
        let changed = rack_ui(ui, rack);
        rack.content_size = vec2(width, ui.min_rect().bottom() - top.y);
        return changed;
    }
    let size = rack.content_size;
    let (rect, _) = ui.allocate_exact_size(size * zoom, Sense::hover());
    let layer = egui::LayerId::new(ui.layer_id().order, egui::Id::unique("master_rack_zoom"));
    let ctx = ui.ctx().clone();
    ctx.set_sublayer(ui.layer_id(), layer);
    let origin = egui::emath::GuiRounding::round_to_pixels(rect.min, ui.pixels_per_point());
    let to_window = egui::emath::TSTransform::new(origin.to_vec2(), zoom);
    ctx.set_transform_layer(layer, to_window);
    let mut inner = ui.new_child(
        egui::UiBuilder::new()
            .layer_id(layer)
            .max_rect(Rect::from_min_size(Pos2::ZERO, vec2(size.x, f32::INFINITY))),
    );
    inner.set_clip_rect(to_window.inverse() * ui.clip_rect());
    let changed = rack_ui(&mut inner, rack);
    rack.content_size.y = inner.min_rect().height();
    zoom::sharp_text(&ctx, layer, zoom);
    changed
}

fn rack_ui(ui: &mut Ui, rack: &mut MasterRack) -> bool {
    let mut changed = false;
    let (left, right) = art::wood_part_names();
    // the units read it to draw their plates on the desk texture
    ui.data_mut(|d| d.insert_temp(texture_id(), rack.texture));
    // the knobs read which controls the cables modulate
    live::publish(ui, rack);
    rack.column.see(ui);
    let frame = egui::Frame::new()
        .fill(BG)
        .inner_margin(Margin {
            left: WOOD_W as i8 + 10,
            right: WOOD_W as i8 + 10,
            top: 10,
            bottom: 10,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            if rack.flipped {
                changed |= back::back_ui(ui, rack);
                return;
            }
            let width = ui.available_width();
            let mut drawn = Vec::new();
            let mut remove = None;
            for p in plate::plates(&rack.settings.patch) {
                let top = ui.cursor().min;
                // the plate is at least as tall as its back needs (its CV strip)
                let min_h = patch::needed_height(p, width);
                ui.data_mut(|d| d.insert_temp(min_height_id(), min_h));
                // ids of its own: a module keeps its widgets' state when it moves
                changed |= ui.push_id(p, |ui| plate::front_ui(ui, rack, p)).inner;
                let h = ui.cursor().top() - top.y;
                rack.unit_heights.insert(p, h);
                let r = Rect::from_min_size(top, vec2(width, h - PLATE_GAP));
                drawn.push((p, r));
                if let Some(m) = p.module()
                    && column::handle(ui, rack, m, r)
                {
                    remove = Some(m);
                }
            }
            rack.plates = drawn;
            if let Some(m) = remove {
                changed |= rack.remove_module(m);
            }
        });
    back::flip_animation(ui, rack, frame.response.rect);
    let r = frame.response.rect;
    // the wood cheeks, in the wood the user chose
    paint_part(
        ui,
        left,
        Rect::from_min_size(r.min, vec2(WOOD_W, r.height())),
    );
    paint_part(
        ui,
        right,
        Rect::from_min_size(pos2(r.max.x - WOOD_W, r.min.y), vec2(WOOD_W, r.height())),
    );
    changed
}

fn header_unit(ui: &mut Ui, rack: &mut MasterRack) -> bool {
    let mut changed = false;
    let presets = factory_presets();
    changed |= unit(ui, "MASTERING RACK", None, |ui| {
        let mut changed = false;
        ui.horizontal(|ui| {
            let mut active = rack.settings.active;
            let label = if active { "POWER  ON" } else { "POWER  BYPASS" };
            if led_switch(ui, label, &mut active) {
                rack.settings.active = active;
                rack.bypass = !active;
                changed = true;
            }
            // SKIN and FLIP RACK are in the fixed bar above the rack (`top_bar`)
            ui.add_space(10.0);
            ui.label(RichText::new("PRESET").size(10.0).color(LABEL));
            let current = if rack.selected_preset < presets.len() {
                presets[rack.selected_preset].name.to_string()
            } else if let Some(stored) = rack
                .selected_preset
                .checked_sub(presets.len())
                .and_then(|i| rack.user_presets.get(i))
            {
                stored.name.clone()
            } else {
                "(custom)".to_string()
            };
            egui::ComboBox::from_id_salt("master_rack_preset")
                .selected_text(current)
                .width(240.0)
                .show_ui(ui, |ui| {
                    for (i, p) in presets.iter().enumerate() {
                        let item = ui.selectable_label(rack.selected_preset == i, p.name);
                        if item.on_hover_text(p.description).clicked() {
                            // the default patch with the preset's settings in bank 1
                            rack.apply(p.settings);
                            rack.selected_preset = i;
                            changed = true;
                        }
                    }
                    if !rack.user_presets.is_empty() {
                        ui.separator();
                    }
                    let mut picked = None;
                    for (k, s) in rack.user_presets.iter().enumerate() {
                        let i = presets.len() + k;
                        if ui
                            .selectable_label(rack.selected_preset == i, &s.name)
                            .clicked()
                        {
                            picked = Some((i, s.clone()));
                        }
                    }
                    if let Some((i, mut s)) = picked {
                        s.settings.active = true;
                        rack.apply_rack(s.settings);
                        rack.modules = s.modules;
                        rack.set_rack_trims(s.trims);
                        rack.set_cable_colors(s.colors);
                        rack.selected_preset = i;
                        changed = true;
                    }
                });
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("STORE").size(10.0).color(LABEL));
            ui.add(
                egui::TextEdit::singleline(&mut rack.new_preset_name)
                    .hint_text("preset name")
                    .desired_width(150.0),
            );
            let name = rack.new_preset_name.trim().to_string();
            if ui
                .add_enabled(!name.is_empty(), egui::Button::new("Keep in list"))
                .clicked()
            {
                rack.store(name);
                rack.new_preset_name.clear();
            }
            ui.add_space(14.0);
            if ui
                .button("Load .rbr…")
                .on_hover_text("Load a rack preset file (.rbr)")
                .clicked()
            {
                rack.request = Some(FileRequest::Load);
            }
            if ui
                .button("Save .rbr…")
                .on_hover_text("Save the rack as a preset file (.rbr)")
                .clicked()
            {
                rack.request = Some(FileRequest::Save);
            }
        });
        ui.add_space(2.0);
        ui.label(
            RichText::new(
                "Saving the song also saves its rack as NAME.rbr beside it, on or in bypass, and \
                 opening the song loads it as it was. A song that never used the rack gets no \
                 file. In bypass the sound is classic ReBirth.",
            )
            .size(9.5)
            .color(LABEL),
        );
        changed
    });
    changed
}

fn meters_unit(ui: &mut Ui, rack: &mut MasterRack) -> bool {
    let mut changed = false;
    let m = rack.meters;
    let hold = rack.hold;
    // a click on the switch shows from the next frame
    let shown = rack.meter_view;
    let view = &mut rack.meter_view;
    // the view switch, in the title row: the views right to left, so they read IN OUT ALL
    let header = |ui: &mut Ui| {
        for v in MeterView::ALL.into_iter().rev() {
            let mut on = *view == v;
            if led_switch(ui, v.label(), &mut on) {
                *view = v;
            }
            ui.add_space(4.0);
        }
        ui.label(RichText::new("VIEW").size(10.0).color(LABEL));
        false
    };
    changed |= unit_with(ui, "ORB-METER 9700", None, header, |ui| {
        let changed = false;
        let in_bars = |ui: &mut Ui| {
            led_bar(ui, "IN L", to_db(m.input_peak_l), -60.0, 0.0, false, None);
            ui.add_space(3.0);
            led_bar(ui, "IN R", to_db(m.input_peak_r), -60.0, 0.0, false, None);
        };
        let out_bars = |ui: &mut Ui| {
            led_bar(
                ui,
                "OUT L",
                to_db(m.output_peak_l),
                -60.0,
                0.0,
                false,
                Some(hold[0]),
            );
            ui.add_space(3.0);
            led_bar(
                ui,
                "OUT R",
                to_db(m.output_peak_r),
                -60.0,
                0.0,
                false,
                Some(hold[1]),
            );
        };
        match shown {
            MeterView::In => {
                in_bars(ui);
                return changed;
            }
            MeterView::Out => {
                out_bars(ui);
                return changed;
            }
            MeterView::All => {}
        }
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                in_bars(ui);
                ui.add_space(3.0);
                out_bars(ui);
            });
            ui.add_space(16.0);
            ui.vertical(|ui| {
                led_bar(ui, "COMP", m.compressor_gr_db, 0.0, 15.0, true, None);
                ui.add_space(3.0);
                led_bar(ui, "LIMIT", m.limiter_gr_db, 0.0, 15.0, true, None);
                ui.add_space(3.0);
                correlation_bar(ui, m.correlation);
                ui.add_space(3.0);
                ui.horizontal(|ui| {
                    lufs_readout(ui, "MOMENTARY LUFS", m.lufs_momentary);
                    ui.add_space(18.0);
                    lufs_readout(ui, "SHORT-TERM LUFS", m.lufs_short);
                });
            });
        });
        changed
    });
    changed
}

/// The EQ preset whose settings the EQ has now (its on switch aside), if any.
fn current_eq_preset(eq: &MasterEqSettings, presets: &[EqPreset]) -> Option<usize> {
    presets.iter().position(|p| {
        let mut want = p.eq;
        want.enabled = eq.enabled;
        want == *eq
    })
}

/// The preset list of ORB-EQ1 `inst`: a pick replaces that EQ's settings only (the rack's other
/// units stay, and so does the EQ's ACTIVE switch) and makes the rack's own preset "(custom)".
fn eq_preset_picker(ui: &mut Ui, rack: &mut MasterRack, inst: usize) -> bool {
    let mut changed = false;
    let presets = eq_presets();
    let eq = &mut rack.settings.banks[inst].eq;
    let current = current_eq_preset(eq, &presets);
    ui.horizontal(|ui| {
        ui.label(RichText::new("EQ PRESET").size(10.0).color(LABEL));
        let text = current.map_or("(custom)", |i| presets[i].name);
        egui::ComboBox::from_id_salt("master_rack_eq_preset")
            .selected_text(text)
            .width(200.0)
            .show_ui(ui, |ui| {
                for (i, p) in presets.iter().enumerate() {
                    let item = ui.selectable_label(current == Some(i), p.name);
                    if item.on_hover_text(p.description).clicked() {
                        let on = eq.enabled;
                        *eq = p.eq;
                        eq.enabled = on;
                        rack.selected_preset = CUSTOM;
                        changed = true;
                    }
                }
            });
        ui.label(
            RichText::new("Only the EQ changes. Store the whole rack to keep it.")
                .size(9.5)
                .color(LABEL),
        );
    });
    changed
}

fn eq_unit(ui: &mut Ui, rack: &mut MasterRack, inst: usize) -> bool {
    let mut changed = false;
    let mut enabled = rack.settings.banks[inst].eq.enabled;
    changed |= unit(
        ui,
        &numbered(
            "ORB-EQ1  (6-BAND PARAMETRIC, STEREO / MID / SIDE)",
            inst as u8,
        ),
        Some(&mut enabled),
        |ui| {
            let mut changed = false;
            changed |= eq_preset_picker(ui, rack, inst);
            ui.add_space(4.0);
            let side_w = 3.0 * CELL.x + 8.0;
            let graph_w = (ui.available_width() - side_w - 24.0).max(320.0);
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    changed |= eq_graph(ui, rack, inst, graph_w);
                    ui.add_space(4.0);
                    band_strip(ui, rack, inst, graph_w);
                });
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    changed |= band_panel(ui, rack, inst);
                });
            });
            ui.add_space(4.0);
            let bank = &mut rack.settings.banks[inst];
            let (sub, eq) = (&mut bank.sub_clean, &mut bank.eq);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                // SUB CLEAN, the EQ's input stage with its own switch (task-235): it works
                // with the EQ off too
                ui.vertical(|ui| {
                    ui.add_space(8.0);
                    changed |= led_switch(ui, "SUB CLEAN", &mut sub.enabled);
                });
                let spec = Spec::lin("CUTOFF", 20.0, 40.0, 25.0, fmt_hz);
                changed |= knob(ui, &spec, &mut sub.cutoff_hz, None, !sub.enabled);
                ui.add_space(20.0);
                for (name, cut, lo, hi, def, low) in [
                    ("LOW CUT", &mut eq.low_cut, 20.0f32, 400.0f32, 20.0f32, true),
                    (
                        "HIGH CUT",
                        &mut eq.high_cut,
                        3000.0,
                        20_000.0,
                        20_000.0,
                        false,
                    ),
                ] {
                    ui.vertical(|ui| {
                        ui.add_space(8.0);
                        changed |= led_switch(ui, name, &mut cut.enabled);
                        ui.add_space(4.0);
                        let mut steep = usize::from(cut.steep);
                        if let Some(k) = choice(ui, &["12 dB", "24 dB"], steep) {
                            steep = k;
                            cut.steep = steep == 1;
                            changed = true;
                        }
                    });
                    let spec = Spec::log(if low { "FREQ" } else { "FREQ " }, lo, hi, def, fmt_hz);
                    changed |= knob(ui, &spec, &mut cut.freq, None, !cut.enabled);
                    ui.add_space(20.0);
                }
                let spec = Spec::lin("OUTPUT", -12.0, 12.0, 0.0, fmt_db);
                changed |= knob(ui, &spec, &mut eq.output_db, None, false);
            });
            changed
        },
    );
    rack.settings.banks[inst].eq.enabled = enabled;
    changed
}

fn saturation_unit(ui: &mut Ui, rack: &mut MasterRack, inst: usize) -> bool {
    let mut changed = false;
    let sat = &mut rack.settings.banks[inst].saturation;
    let mut enabled = sat.enabled;
    changed |= unit(
        ui,
        &numbered(plate::SATURATION_TITLE, inst as u8),
        Some(&mut enabled),
        |ui| {
            let mut changed = false;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let spec = Spec::lin("DRIVE", 0.0, 10.0, 2.0, |v| format!("{v:.1}"));
                changed |= knob(ui, &spec, &mut sat.drive, None, false);
                let spec = Spec::lin("WARMTH", 0.0, 1.0, 0.7, |v| format!("{:.0} %", v * 100.0));
                changed |= knob(ui, &spec, &mut sat.warmth, None, false);
                let spec = Spec::lin("MIX", 0.0, 1.0, 0.5, |v| format!("{:.0} %", v * 100.0));
                changed |= knob(ui, &spec, &mut sat.mix, None, false);
                ui.add_space(16.0);
                ui.label(
                    RichText::new(
                        "Warmth: even harmonics (warm) to odd (bright). Level is compensated.",
                    )
                    .size(9.5)
                    .color(LABEL),
                );
            });
            changed
        },
    );
    sat.enabled = enabled;
    changed
}

/// The names of the bitcrusher's modes on its slide switch, in [`CrushMode::ALL`] order.
const CRUSH_NAMES: [&str; 3] = ["Bitcrush", "High Crush", "Sine Crush"];

/// The F38-BCSH's display: three rows of red and yellow LEDs in a dark capsule. They light from
/// the middle outwards with the level of the crushed signal, and they step at the unit's
/// sample rate (slower as the RATE goes down), coarser as the BITS go down.
fn crush_display(ui: &mut Ui, peak: f32, rate_hz: f64, bits: f32, on: bool) {
    let size = vec2(214.0, 62.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(
        rect.translate(vec2(1.0, 1.5)),
        22.0,
        Color32::from_black_alpha(80),
    );
    painter.rect_filled(rect, 22.0, Color32::from_rgb(0x15, 0x15, 0x17));
    painter.rect_stroke(rect, 22.0, Stroke::new(1.5, PLATE_EDGE), StrokeKind::Inside);
    // the steps of the display: the bits set how many levels it shows, the rate how often
    let levels = 2.0f32.powf(bits.clamp(1.0, 16.0)).min(6.0);
    let shown = if on {
        let lit = (to_db(peak) + 36.0).clamp(0.0, 36.0) / 36.0;
        (lit * levels).round() / levels
    } else {
        0.0
    };
    let t = ui.input(|i| i.time);
    let tick = (t * (rate_hz / 1_000.0).clamp(1.0, 44.1) * 2.0).floor() as u64;
    for (row, count) in [9usize, 10, 9].into_iter().enumerate() {
        let y = rect.top() + 15.0 + row as f32 * 16.0;
        let span = (count - 1) as f32 * 19.0;
        for i in 0..count {
            let x = rect.center().x - span / 2.0 + i as f32 * 19.0;
            // the distance from the middle, 0 to 1
            let d = ((i as f32 - (count - 1) as f32 / 2.0).abs() / (count as f32 / 2.0)).min(1.0);
            let flicker = (tick + (row * 7 + i * 3) as u64).is_multiple_of(5) && shown > 0.2;
            let lit = on && d <= shown && !flicker;
            let base = if (i + row) % 3 == 1 { YELLOW } else { RED };
            let c = pos2(x, y);
            if lit {
                painter.circle_filled(c, 7.5, base.gamma_multiply(0.22));
                painter.circle_filled(c, 5.0, base);
                painter.circle_filled(c + vec2(-1.5, -1.5), 1.6, Color32::from_white_alpha(140));
            } else {
                painter.circle_filled(c, 5.0, base.gamma_multiply(0.22));
                painter.circle_stroke(c, 5.0, Stroke::new(0.8, Color32::from_black_alpha(120)));
            }
        }
    }
}

/// The F38-BCSH's mode switch: a slide switch with the three modes beside it, top to bottom.
/// Clicking a name or a third of the switch picks that mode. Returns the mode picked.
fn crush_mode_switch(ui: &mut Ui, current: usize) -> Option<usize> {
    let size = vec2(110.0, 66.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let painter = ui.painter();
    let slot = Rect::from_min_size(rect.min + vec2(0.0, 3.0), vec2(18.0, size.y - 6.0));
    painter.rect_filled(slot, 2.0, Color32::from_rgb(0x0c, 0x0c, 0x0d));
    painter.rect_stroke(slot, 2.0, Stroke::new(1.0, PLATE_EDGE), StrokeKind::Inside);
    let third = slot.height() / 3.0;
    let cap = Rect::from_min_size(
        pos2(slot.left() + 2.0, slot.top() + 2.0 + current as f32 * third),
        vec2(slot.width() - 4.0, third - 4.0),
    );
    painter.rect_filled(cap, 1.5, Color32::from_gray(0x3a));
    for k in 0..4 {
        let y = cap.top() + 3.0 + k as f32 * (cap.height() - 6.0) / 3.0;
        painter.line_segment(
            [pos2(cap.left() + 2.0, y), pos2(cap.right() - 2.0, y)],
            Stroke::new(1.0, Color32::from_gray(0x5a)),
        );
    }
    for (i, name) in CRUSH_NAMES.iter().enumerate() {
        let y = slot.top() + third * (i as f32 + 0.5);
        painter.text(
            pos2(slot.right() + 8.0, y),
            Align2::LEFT_CENTER,
            *name,
            FontId::proportional(12.0),
            if i == current { CREAM } else { LABEL },
        );
    }
    let picked = resp
        .clicked()
        .then(|| resp.interact_pointer_pos())
        .flatten()
        .map(|p| (((p.y - slot.top()) / third).floor().max(0.0) as usize).min(2));
    resp.on_hover_text("Bitcrush: all of it. High Crush: only the highs. Sine Crush: smoother.");
    picked.filter(|&k| k != current)
}

/// A vertical fader for a level in dB, `min` to `max` (the F38-BCSH's LEVEL). Drag the cap
/// (Shift: fine), the wheel moves it too, a double click sets `default`. Returns whether the
/// value changed.
fn fader(ui: &mut Ui, label: &str, value: &mut f32, min: f32, max: f32, default: f32) -> bool {
    let size = vec2(CELL.x, 104.0);
    let (cell, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let before = *value;
    let track = Rect::from_center_size(pos2(cell.center().x, cell.top() + 42.0), vec2(30.0, 80.0));
    let lay = FaderLay::new(track, false);
    fader_input(ui, &resp, &lay, value, min, max, default);
    let t = ((*value - min) / (max - min)).clamp(0.0, 1.0);
    let painter = ui.painter();
    fader_art(painter, &lay, t, (0.0 - min) / (max - min));
    painter.text(
        pos2(cell.center().x, track.bottom() + 4.0),
        Align2::CENTER_TOP,
        label,
        FontId::proportional(10.0),
        LABEL,
    );
    painter.text(
        pos2(cell.center().x, track.bottom() + 16.0),
        Align2::CENTER_TOP,
        fmt_db(*value),
        FontId::monospace(10.5),
        AMBER,
    );
    resp.on_hover_text(FADER_TIP);
    *value != before
}

const FADER_TIP: &str = "Drag or wheel: move. Shift: fine. Double click: reset.";

/// A fader's track, upright or laid down (MASTER IN's [`slider`]). The cap's place along it is
/// `t` from 0 (the bottom, or the left) to 1; `across` is off its middle line.
struct FaderLay {
    track: Rect,
    horizontal: bool,
    /// How far the cap's middle goes.
    travel: f32,
}

impl FaderLay {
    fn new(track: Rect, horizontal: bool) -> Self {
        let long = if horizontal {
            track.width()
        } else {
            track.height()
        };
        Self {
            track,
            horizontal,
            travel: long - 16.0,
        }
    }

    fn at(&self, t: f32, across: f32) -> Pos2 {
        let c = self.track.center();
        if self.horizontal {
            pos2(self.track.left() + 8.0 + t * self.travel, c.y + across)
        } else {
            pos2(c.x + across, self.track.bottom() - 8.0 - t * self.travel)
        }
    }

    /// A size `along` the track by `across` it.
    fn size(&self, along: f32, across: f32) -> Vec2 {
        if self.horizontal {
            vec2(along, across)
        } else {
            vec2(across, along)
        }
    }
}

/// A fader's gestures: drag along the track (Shift: fine), the wheel, a double click for
/// `default`.
fn fader_input(
    ui: &Ui,
    resp: &egui::Response,
    lay: &FaderLay,
    value: &mut f32,
    min: f32,
    max: f32,
    default: f32,
) {
    let before = ((*value - min) / (max - min)).clamp(0.0, 1.0);
    let mut t = before;
    let fine = ui.input(|i| i.modifiers.shift);
    if resp.dragged() {
        let d = resp.drag_delta();
        let along = if lay.horizontal { d.x } else { -d.y };
        t += along / lay.travel * if fine { 0.2 } else { 1.0 };
    }
    if resp.hovered() {
        t += ui.input(|i| i.smooth_scroll_delta.y) * if fine { 0.0004 } else { 0.0016 };
    }
    t = t.clamp(0.0, 1.0);
    if resp.double_clicked() {
        *value = default;
    } else if t != before {
        *value = min + t * (max - min);
    }
}

/// A fader's groove, the mark of zero (`zero`, along the track) and the cap at `t`.
fn fader_art(painter: &egui::Painter, lay: &FaderLay, t: f32, zero: f32) {
    let track = lay.track;
    painter.rect_filled(track, 14.0, Color32::from_black_alpha(50));
    let slot = Rect::from_center_size(track.center(), lay.size(lay.travel + 6.0, 4.0));
    painter.rect_filled(slot, 2.0, Color32::from_rgb(0x0c, 0x0c, 0x0d));
    for side in [-1.0f32, 1.0] {
        painter.circle_filled(lay.at(zero, side * 12.0), 1.6, LABEL);
    }
    let cap = Rect::from_center_size(lay.at(t, 0.0), lay.size(13.0, 26.0));
    painter.rect_filled(
        cap.translate(vec2(0.5, 1.5)),
        2.0,
        Color32::from_black_alpha(110),
    );
    painter.rect_filled(cap, 2.0, Color32::from_gray(0xd8));
    painter.rect_stroke(
        cap,
        2.0,
        Stroke::new(1.0, Color32::from_gray(0x70)),
        StrokeKind::Inside,
    );
    painter.line_segment(
        [lay.at(t, -10.0), lay.at(t, 10.0)],
        Stroke::new(1.5, Color32::from_gray(0x30)),
    );
}

/// The id of MASTER IN's TRIM slider.
fn trim_slider_id() -> egui::Id {
    egui::Id::unique("master_rack_input_trim")
}

/// The [`fader`] laid down over `width`, its value not drawn: the same groove, cap and
/// gestures. A CV cable that drives it shows a teal mark under the groove and says so in the
/// tooltip, as on a knob (see [`live`]). Returns whether the value changed.
fn slider(ui: &mut Ui, id: egui::Id, width: f32, value: &mut f32, spec: &Spec) -> bool {
    let live = live::find(ui, std::ptr::from_ref(value) as usize, None);
    let (row, _) = ui.allocate_exact_size(vec2(width, 40.0), Sense::hover());
    let track = Rect::from_center_size(row.center(), vec2(width, 30.0));
    let resp = ui.interact(track, id, Sense::click_and_drag());
    let lay = FaderLay::new(track, true);
    let before = *value;
    fader_input(ui, &resp, &lay, value, spec.min, spec.max, spec.default);
    let t = spec.to_t(*value);
    let painter = ui.painter();
    fader_art(painter, &lay, t, spec.to_t(0.0));
    let mut tip = String::new();
    if let Some(l) = &live {
        // under the groove, clear of the cap
        live::bar(painter, lay.at(t, 16.5), lay.at(l.norm, 16.5));
        let eff = (spec.fmt)(l.effective);
        tip = format!("Driven by {}: now {eff} (mark)\n", l.driver);
    }
    tip += FADER_TIP;
    resp.on_hover_text(tip);
    *value != before
}

fn bitcrush_unit(ui: &mut Ui, rack: &mut MasterRack, inst: usize) -> bool {
    let mut changed = false;
    let peak = rack.meters.modules.crush_peak[inst];
    let b = &mut rack.settings.banks[inst].bitcrush;
    let mut enabled = b.enabled;
    let title = numbered("F38-BCSH  (BITCRUSH)", inst as u8);
    changed |= unit(ui, &title, Some(&mut enabled), |ui| {
        let mut changed = false;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.vertical(|ui| {
                ui.add_space(4.0);
                crush_display(ui, peak, b.rate_hz(), b.bits, b.enabled);
                ui.add_space(4.0);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let spec = Spec::lin("RATE", 0.0, 1.0, 0.35, |v| {
                        let hz = BitcrushSettings {
                            rate: v,
                            ..Default::default()
                        }
                        .rate_hz();
                        format!("{:.1} kHz", hz / 1000.0)
                    });
                    changed |= knob(ui, &spec, &mut b.rate, None, false);
                    let spec = Spec::lin("BITS", 1.0, 16.0, 8.0, |v| format!("{v:.1}"));
                    changed |= knob(ui, &spec, &mut b.bits, None, false);
                    ui.add_space(12.0);
                    ui.vertical(|ui| {
                        ui.add_space(10.0);
                        let cur = CrushMode::ALL
                            .iter()
                            .position(|m| *m == b.mode)
                            .unwrap_or(0);
                        if let Some(k) = crush_mode_switch(ui, cur) {
                            b.mode = CrushMode::ALL[k];
                            changed = true;
                        }
                    });
                });
            });
            ui.add_space(18.0);
            ui.vertical(|ui| {
                let pct: fn(f32) -> String = |x| format!("{:.0} %", x * 100.0);
                let spec = Spec::lin("MIX", 0.0, 1.0, 0.5, pct);
                changed |= knob(ui, &spec, &mut b.mix, None, false);
                changed |= fader(ui, "LEVEL", &mut b.level_db, -24.0, 6.0, 0.0);
            });
            ui.add_space(16.0);
            ui.label(
                RichText::new(
                    "Rate: the sample rate it holds the sound at. Bits: how many steps it has. \
                     High Crush leaves the bass clean.",
                )
                .size(9.5)
                .color(LABEL),
            );
        });
        changed
    });
    b.enabled = enabled;
    changed
}

/// The names of the cartridges on the vinyl unit's selector, in [`Cartridge::ALL`] order.
const CARTRIDGE_NAMES: [&str; 4] = ["MM", "MC", "CERAMIC", "SHELLAC 78"];
/// The record labels' colors, one per cartridge.
const RECORD_LABELS: [Color32; 4] = [
    Color32::from_rgb(0xc8, 0x3a, 0x2e),
    Color32::from_rgb(0x2e, 0x6c, 0xc8),
    Color32::from_rgb(0xe8, 0xa8, 0x4c),
    Color32::from_rgb(0x8a, 0x5a, 0x2c),
];

/// The vinyl unit's record: it turns with the rack's `vinyl_turn` (the record turns while the
/// song plays), its label in the cartridge's color.
fn record(ui: &mut Ui, turn: f32, label: Color32, on: bool) {
    let size = 88.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let painter = ui.painter();
    let c = rect.center();
    let r = size / 2.0 - 2.0;
    painter.circle_filled(c + vec2(1.5, 2.0), r, Color32::from_black_alpha(90));
    painter.circle_filled(c, r, Color32::from_rgb(0x0c, 0x0c, 0x0d));
    // the grooves
    let mut g = r - 3.0;
    let mut i = 0;
    while g > 17.0 {
        let shade = if i % 3 == 0 { 0x24 } else { 0x18 };
        painter.circle_stroke(c, g, Stroke::new(0.6, Color32::from_gray(shade)));
        g -= 2.2;
        i += 1;
    }
    // the light on the vinyl stays where the lamp is; the label turns
    let angle = turn * std::f32::consts::TAU;
    for k in [-1.0f32, 1.0] {
        let a = -0.8f32 + if k > 0.0 { std::f32::consts::PI } else { 0.0 };
        let dir = vec2(a.cos(), a.sin());
        painter.line_segment(
            [c + dir * 18.0, c + dir * (r - 3.0)],
            Stroke::new(3.0, Color32::from_white_alpha(10)),
        );
    }
    let label = if on {
        label
    } else {
        label.gamma_multiply(0.45)
    };
    painter.circle_filled(c, 14.0, label);
    let dir = vec2(angle.sin(), -angle.cos());
    painter.line_segment(
        [c + dir * 5.0, c + dir * 12.5],
        Stroke::new(2.0, Color32::from_rgb(0xf4, 0xee, 0xdc)),
    );
    painter.circle_filled(c, 2.2, Color32::from_gray(0xc8));
}

fn vinyl_unit(ui: &mut Ui, rack: &mut MasterRack, inst: usize) -> bool {
    let mut changed = false;
    let turn = rack.meters.modules.vinyl_turn[inst];
    let v = &mut rack.settings.banks[inst].vinyl;
    let mut enabled = v.enabled;
    let mut picked = false;
    let pct: fn(f32) -> String = |x| format!("{:.0} %", x * 100.0);
    changed |= unit(
        ui,
        &numbered("ORB-Vinyl  (VINYL SIMULATOR)", inst as u8),
        Some(&mut enabled),
        |ui| {
            let mut changed = false;
            picked = vinyl_preset_picker(ui, v);
            changed |= picked;
            ui.add_space(4.0);
            let cur = Cartridge::ALL
                .iter()
                .position(|c| *c == v.cartridge)
                .unwrap_or(0);
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.add_space(6.0);
                    record(ui, turn, RECORD_LABELS[cur], v.enabled);
                });
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("CARTRIDGE").size(10.0).color(LABEL));
                        if let Some(k) = choice(ui, &CARTRIDGE_NAMES, cur) {
                            v.cartridge = Cartridge::ALL[k];
                            changed = true;
                        }
                        ui.add_space(16.0);
                        ui.label(RichText::new("RPM").size(10.0).color(LABEL));
                        if let Some(k) = choice(ui, &["33", "45"], usize::from(v.rpm45)) {
                            v.rpm45 = k == 1;
                            changed = true;
                        }
                    });
                    ui.add_space(2.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        for (label, value, def) in [
                            ("CRACKLE", &mut v.crackle, 0.4),
                            ("DENSITY", &mut v.density, 0.4),
                            ("HISS", &mut v.hiss, 0.25),
                            ("RUMBLE", &mut v.rumble, 0.2),
                            ("WOW", &mut v.wow, 0.35),
                            ("FLUTTER", &mut v.flutter, 0.3),
                            ("WEAR", &mut v.wear, 0.2),
                            ("MIX", &mut v.mix, 1.0),
                        ] {
                            let spec = Spec::lin(label, 0.0, 1.0, def, pct);
                            changed |= knob(ui, &spec, value, None, false);
                        }
                    });
                });
            });
            ui.label(
                RichText::new(
                    "The record turns and crackles while the song plays. Wear: more noise, fewer \
                 highs, more flutter.",
                )
                .size(9.5)
                .color(LABEL),
            );
            changed
        },
    );
    v.enabled = enabled;
    if picked {
        rack.selected_preset = CUSTOM;
    }
    changed
}

/// The ORB-Vinyl preset whose settings the unit has now (its ACTIVE switch aside), if any.
fn current_vinyl_preset(v: &VinylSettings, presets: &[VinylPreset]) -> Option<usize> {
    presets.iter().position(|p| {
        let mut want = p.vinyl;
        want.enabled = v.enabled;
        want == *v
    })
}

/// The ORB-Vinyl unit's preset list: a pick replaces the unit's settings only (its ACTIVE switch
/// and the rest of the rack stay). Returns whether one was picked.
fn vinyl_preset_picker(ui: &mut Ui, v: &mut VinylSettings) -> bool {
    let mut picked = false;
    let presets = vinyl_presets();
    let current = current_vinyl_preset(v, &presets);
    ui.horizontal(|ui| {
        ui.label(RichText::new("VINYL PRESET").size(10.0).color(LABEL));
        let text = current.map_or("(custom)", |i| presets[i].name);
        egui::ComboBox::from_id_salt("master_rack_vinyl_preset")
            .selected_text(text)
            .width(200.0)
            .show_ui(ui, |ui| {
                for (i, p) in presets.iter().enumerate() {
                    let item = ui.selectable_label(current == Some(i), p.name);
                    if item.on_hover_text(p.description).clicked() {
                        let on = v.enabled;
                        *v = p.vinyl;
                        v.enabled = on;
                        picked = true;
                    }
                }
            });
        ui.label(
            RichText::new("Only ORB-Vinyl changes. Store the whole rack to keep it.")
                .size(9.5)
                .color(LABEL),
        );
    });
    picked
}

fn compressor_unit(ui: &mut Ui, rack: &mut MasterRack, inst: usize) -> bool {
    let mut changed = false;
    let gr = rack.meters.modules.compressor_gr_db[inst];
    let powered = rack.settings.active;
    let c = &mut rack.settings.banks[inst].compressor;
    let mut enabled = c.enabled;
    let title = numbered(plate::COMPRESSOR_TITLE, inst as u8);
    changed |= unit(ui, &title, Some(&mut enabled), |ui| {
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let spec = Spec::lin("THRESHOLD", -30.0, 0.0, -12.0, |v| format!("{v:.1} dB"));
            changed |= knob(ui, &spec, &mut c.threshold_db, None, false);
            let spec = Spec::log("RATIO", 1.0, 10.0, 2.0, |v| format!("{v:.1}:1"));
            changed |= knob(ui, &spec, &mut c.ratio, None, false);
            let spec = Spec::log("ATTACK", 0.1, 100.0, 10.0, fmt_ms);
            changed |= knob(ui, &spec, &mut c.attack_ms, None, false);
            let auto = c.release_ms < 0.0;
            let spec = Spec::log("RELEASE", 20.0, 1500.0, 200.0, fmt_ms);
            let mut release = if auto { 200.0 } else { c.release_ms };
            if knob(ui, &spec, &mut release, auto.then_some("AUTO"), auto) {
                c.release_ms = release;
                changed = true;
            }
            let spec = Spec::lin("KNEE", 0.0, 12.0, 6.0, |v| format!("{v:.1} dB"));
            changed |= knob(ui, &spec, &mut c.knee_db, None, false);
            let spec = Spec::lin("MAKE-UP", 0.0, 15.0, 2.0, |v| format!("{v:+.1} dB"));
            changed |= knob(ui, &spec, &mut c.makeup_db, None, false);
            let spec = Spec::lin("MIX", 0.0, 1.0, 1.0, |v| format!("{:.0} %", v * 100.0));
            changed |= knob(ui, &spec, &mut c.mix, None, false);
            let spec = Spec::log("SC FREQ", 20.0, 300.0, 90.0, fmt_hz);
            changed |= knob(ui, &spec, &mut c.sidechain_hz, None, !c.sidechain_hpf);
            gr_meter::row_meter(ui, gr, powered && c.enabled);
        });
        ui.add_space(UNDER_KNOBS_GAP);
        ui.horizontal(|ui| {
            let mut auto = c.release_ms < 0.0;
            if led_switch(ui, "AUTO RELEASE", &mut auto) {
                c.release_ms = if auto { -1.0 } else { 200.0 };
                changed = true;
            }
            changed |= led_switch(ui, "SIDECHAIN HPF", &mut c.sidechain_hpf);
        });
        changed
    });
    c.enabled = enabled;
    changed
}

fn limiter_unit(ui: &mut Ui, rack: &mut MasterRack, inst: usize) -> bool {
    let mut changed = false;
    let l = &mut rack.settings.banks[inst].limiter;
    let mut enabled = l.enabled;
    changed |= unit(
        ui,
        &numbered("ORB-LIMAX  (LOOKAHEAD LIMITER / MAXIMIZER)", inst as u8),
        Some(&mut enabled),
        |ui| {
            let mut changed = false;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let spec = Spec::lin("BOOST", 0.0, 12.0, 0.0, |v| format!("{v:+.1} dB"));
                changed |= knob(ui, &spec, &mut l.boost_db, None, false);
                let spec = Spec::lin("CEILING", -3.0, -0.1, -0.1, |v| format!("{v:.1} dBTP"));
                changed |= knob(ui, &spec, &mut l.ceiling_db, None, false);
                let spec = Spec::log("RELEASE", 10.0, 200.0, 50.0, fmt_ms);
                changed |= knob(ui, &spec, &mut l.release_ms, None, false);
                ui.add_space(14.0);
                // the soft clip: its switch over its AMOUNT knob
                ui.vertical(|ui| {
                    ui.add_space(4.0);
                    changed |= led_switch(ui, "SOFT CLIP", &mut l.soft_clip);
                    let spec =
                        Spec::lin("AMOUNT", 0.0, 1.0, 0.5, |v| format!("{:.0} %", v * 100.0));
                    changed |= knob(ui, &spec, &mut l.soft_clip_amount, None, !l.soft_clip);
                });
                ui.add_space(14.0);
                // the meter's mode: PEAK or VU
                ui.vertical(|ui| {
                    ui.add_space(22.0);
                    let mut peak = !rack.meter_vu;
                    if led_switch(ui, "PEAK", &mut peak) {
                        rack.meter_vu = false;
                    }
                    ui.add_space(6.0);
                    let mut vu = rack.meter_vu;
                    if led_switch(ui, "VU", &mut vu) {
                        rack.meter_vu = true;
                    }
                });
                ui.add_space(10.0);
                output_meter(ui, rack.meter_db, rack.over > 0.0, rack.meter_vu);
            });
            ui.horizontal(|ui| {
                changed |= led_switch(ui, "TRUE PEAK", &mut l.true_peak);
                ui.add_space(8.0);
                ui.label(
                    RichText::new(concat!(
                        "Adds 1.5 ms of latency; the peaks between samples stay under the ",
                        "ceiling. Soft clip rounds the peaks off before the limiter."
                    ))
                    .size(9.5)
                    .color(LABEL),
                );
            });
            changed
        },
    );
    rack.settings.banks[inst].limiter.enabled = enabled;
    changed
}

/// The scale marks of the limiter's output meter, evenly spaced (so the top of the range, where
/// mastering happens, gets most of the room).
const METER_MARKS: [f32; 13] = [
    -32.0, -24.0, -18.0, -12.0, -10.0, -8.0, -6.0, -4.0, -2.0, 0.0, 2.0, 4.0, 6.0,
];

/// Where `db` sits on the output meter, 0.0 (left end, -32 dB) to 1.0 (right end, +6 dB):
/// linear between the marks.
fn meter_pos(db: f32) -> f32 {
    let n = (METER_MARKS.len() - 1) as f32;
    if db <= METER_MARKS[0] {
        return 0.0;
    }
    for (i, w) in METER_MARKS.windows(2).enumerate() {
        if db <= w[1] {
            return (i as f32 + (db - w[0]) / (w[1] - w[0])) / n;
        }
    }
    1.0
}

impl MasterRack {
    /// Moves the limiter meter one frame of `dt` seconds: a peak meter jumps up and falls
    /// 20 dB a second; a VU follows the RMS level (+3 dB, a sine's VU reading) with a 300 ms
    /// time constant both ways. OVER lights for 1.5 s once a peak reaches 0 dBFS.
    fn meter_step(&mut self, dt: f32) {
        let m = self.meters;
        let peaks = [m.output_peak_l, m.output_peak_r];
        let rms = [m.output_rms_l, m.output_rms_r];
        for i in 0..2 {
            let cur = &mut self.meter_db[i];
            if self.meter_vu {
                let target = to_db(rms[i]) + 3.0;
                let k = 1.0 - (-dt / 0.3).exp();
                *cur += (target - *cur) * k;
            } else {
                *cur = to_db(peaks[i]).max(*cur - 20.0 * dt);
            }
        }
        if peaks.iter().any(|&p| p >= 1.0) {
            self.over = 1.5;
        } else {
            self.over = (self.over - dt).max(0.0);
        }
    }
}

/// The limiter's output meter, after the rack meters of the hardware racks: a dark display with
/// the scale "OUTPUT LEVEL IN dB", an OVER light, and an L and an R row of LEDs from -32 to
/// +6 dB (green, yellow from -6, red above 0).
fn output_meter(ui: &mut Ui, db: [f32; 2], over: bool, vu: bool) {
    const SEGMENTS: usize = 38;
    let width = ui.available_width().clamp(260.0, 400.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, 84.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 4.0, WELL);
    p.rect_stroke(rect, 4.0, Stroke::new(1.0, PLATE_EDGE), StrokeKind::Inside);
    let title = if vu {
        "OUTPUT LEVEL IN dB  (VU)"
    } else {
        "OUTPUT LEVEL IN dB"
    };
    p.text(
        rect.min + vec2(12.0, 9.0),
        Align2::LEFT_TOP,
        title,
        FontId::proportional(10.0),
        LABEL,
    );
    // the OVER light
    let over_rect =
        Rect::from_min_size(pos2(rect.max.x - 58.0, rect.min.y + 6.0), vec2(46.0, 15.0));
    p.rect_filled(over_rect, 2.0, if over { RED } else { OFF_LED });
    p.text(
        over_rect.center(),
        Align2::CENTER_CENTER,
        "OVER",
        FontId::proportional(10.0),
        if over { CREAM } else { LABEL },
    );
    // the two rows of LEDs, with L and R at their right
    let bars = Rect::from_min_max(
        pos2(rect.min.x + 12.0, rect.min.y + 28.0),
        pos2(rect.max.x - 26.0, rect.min.y + 58.0),
    );
    let seg_w = bars.width() / SEGMENTS as f32;
    let row_h = 12.0;
    for (row, (level, name)) in db.iter().zip(["L", "R"]).enumerate() {
        let y = bars.min.y + row as f32 * (row_h + 4.0);
        for i in 0..SEGMENTS {
            let f = (i as f32 + 0.5) / SEGMENTS as f32;
            // the level this segment stands for, by the meter's own scale
            let lit = meter_pos(*level) >= f;
            let at = (i as f32 + 1.0) / SEGMENTS as f32;
            let color = if at > meter_pos(0.0) + 1e-3 {
                RED
            } else if at > meter_pos(-6.0) + 1e-3 {
                YELLOW
            } else {
                GREEN
            };
            let x = bars.min.x + i as f32 * seg_w;
            let seg = Rect::from_min_size(pos2(x + 0.75, y), vec2(seg_w - 1.5, row_h));
            let fill = if lit {
                color
            } else {
                color.gamma_multiply(0.16)
            };
            p.rect_filled(seg, 1.0, fill);
        }
        p.text(
            pos2(bars.max.x + 13.0, y + row_h / 2.0),
            Align2::CENTER_CENTER,
            name,
            FontId::proportional(10.0),
            CREAM,
        );
    }
    // the scale under the rows
    for mark in METER_MARKS {
        let x = bars.min.x + meter_pos(mark) * bars.width();
        let text = if mark > 0.0 {
            format!("+{mark:.0}")
        } else {
            format!("{mark:.0}")
        };
        p.text(
            pos2(x, bars.max.y + 6.0),
            Align2::CENTER_TOP,
            text,
            FontId::proportional(9.0),
            LABEL,
        );
    }
}

#[cfg(test)]
mod tests {
    use orb_engine::master_rack::{ModuleKind, ModuleRef};

    use super::*;

    /// task-221: the EQ band a new rack shows, whichever the rack before it showed.
    #[test]
    fn a_new_rack_shows_the_eq_bands_as_at_the_start() {
        let mut rack = MasterRack::default();
        let start = rack.eq_band;
        rack.eq_band = [4; MAX_COPIES];
        rack.apply_rack(crate::rack_file::default_rack());
        assert_eq!(rack.eq_band, start);
        // a factory preset too
        rack.eq_band[0] = 5;
        rack.apply(factory_presets()[1].settings);
        assert_eq!(rack.eq_band, start);
    }

    #[test]
    fn the_factory_presets_are_in_range_and_the_first_is_the_bypass() {
        let presets = factory_presets();
        assert!(!presets[0].settings.active);
        for p in &presets[1..] {
            let s = p.settings;
            assert!(s.active, "{}", p.name);
            for b in &s.eq.bands {
                assert!((20.0..=20_000.0).contains(&b.freq), "{}", p.name);
                assert!((-12.0..=12.0).contains(&b.gain_db), "{}", p.name);
                assert!((0.3..=10.0).contains(&b.q), "{}", p.name);
            }
            assert!((0.0..=12.0).contains(&s.limiter.boost_db), "{}", p.name);
            assert!(
                s.limiter.ceiling_db <= -0.1 && s.limiter.ceiling_db >= -3.0,
                "{}",
                p.name
            );
            assert!((1.0..=10.0).contains(&s.compressor.ratio), "{}", p.name);
            assert!((0.0..=15.0).contains(&s.compressor.makeup_db), "{}", p.name);
            // none is near TRIM's top of +3 dB (task-265): all leave it at 0
            assert_eq!(s.input_trim_db, 0.0, "{}", p.name);
            // the factory presets have ORB-LFO2000 on, without cables (task-266)
            assert!(s.lfo.lfo.iter().all(|l| l.on), "{}", p.name);
            assert_eq!(s.cables, Default::default(), "{}", p.name);
            // every factory preset survives the .rbr round trip
            let mut back = crate::rack_file::from_text(&crate::rack_file::to_text(&s)).unwrap();
            back.cables = s.cables;
            assert_eq!(back, s);
        }
        let names: Vec<_> = presets.iter().map(|p| p.name).collect();
        let mut sorted = names.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), names.len(), "preset names are unique");
    }

    #[test]
    fn the_eq_presets_are_in_range_named_once_and_the_first_is_flat() {
        let presets = eq_presets();
        assert_eq!(presets[0].eq, MasterEqSettings::default());
        let mut names: Vec<_> = presets.iter().map(|p| p.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), presets.len());
        for p in &presets {
            let eq = &p.eq;
            assert!(eq.enabled, "{}", p.name);
            for b in &eq.bands {
                assert!((20.0..=20_000.0).contains(&b.freq), "{}", p.name);
                assert!((-12.0..=12.0).contains(&b.gain_db), "{}", p.name);
                assert!((0.3..=10.0).contains(&b.q), "{}", p.name);
            }
            assert!((20.0..=400.0).contains(&eq.low_cut.freq), "{}", p.name);
            assert!(
                (3_000.0..=20_000.0).contains(&eq.high_cut.freq),
                "{}",
                p.name
            );
            // every preset is what it says once it is in a rack
            let s = MasterRackSettings {
                eq: p.eq,
                ..Default::default()
            };
            assert_eq!(
                crate::rack_file::from_text(&crate::rack_file::to_text(&s))
                    .unwrap()
                    .eq,
                p.eq
            );
        }
        // every preset but the flat one changes the sound
        for p in &presets[1..] {
            let s = MasterRackSettings {
                eq: p.eq,
                ..Default::default()
            };
            let moved = [60.0, 300.0, 1_500.0, 5_000.0, 12_000.0]
                .iter()
                .any(|&f| response_db(&s, f).abs() > 0.5);
            assert!(moved, "{}", p.name);
        }
    }

    #[test]
    fn the_eq_picker_finds_the_preset_the_eq_has() {
        let presets = eq_presets();
        let mut eq = presets[4].eq;
        assert_eq!(current_eq_preset(&eq, &presets), Some(4));
        // the on switch does not matter
        eq.enabled = false;
        assert_eq!(current_eq_preset(&eq, &presets), Some(4));
        // a turned knob is no preset's
        eq.bands[2].gain_db += 0.5;
        assert_eq!(current_eq_preset(&eq, &presets), None);
    }

    #[test]
    fn the_vinyl_presets_are_in_range_named_once_and_survive_a_rbr() {
        let presets = vinyl_presets();
        let d = VinylSettings::default();
        assert_eq!(presets[0].vinyl, VinylSettings { enabled: true, ..d });
        let mut names: Vec<_> = presets.iter().map(|p| p.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), presets.len());
        for p in &presets {
            let v = &p.vinyl;
            let knobs = [
                v.crackle, v.density, v.hiss, v.rumble, v.wow, v.flutter, v.wear, v.mix,
            ];
            assert!(knobs.iter().all(|k| (0.0..=1.0).contains(k)), "{}", p.name);
            let s = MasterRackSettings {
                vinyl: p.vinyl,
                ..Default::default()
            };
            let back = crate::rack_file::from_text(&crate::rack_file::to_text(&s)).unwrap();
            assert_eq!(back.vinyl, p.vinyl, "{}", p.name);
        }
        // every preset is its own sound
        for (i, a) in presets.iter().enumerate() {
            for b in &presets[i + 1..] {
                assert_ne!(a.vinyl, b.vinyl, "{} and {}", a.name, b.name);
            }
        }
        // every cartridge is used
        for c in Cartridge::ALL {
            assert!(presets.iter().any(|p| p.vinyl.cartridge == c), "{c:?}");
        }
    }

    #[test]
    fn the_vinyl_picker_finds_the_preset_the_unit_has() {
        let presets = vinyl_presets();
        let mut v = presets[3].vinyl;
        assert_eq!(current_vinyl_preset(&v, &presets), Some(3));
        v.enabled = false;
        assert_eq!(current_vinyl_preset(&v, &presets), Some(3));
        v.wow += 0.05;
        assert_eq!(current_vinyl_preset(&v, &presets), None);
    }

    #[test]
    fn the_window_first_opens_38_points_left_of_the_panels_center() {
        let panel = Rect::from_min_size(pos2(100.0, 50.0), vec2(1200.0, 700.0));
        assert_eq!(window_start_center(panel), pos2(700.0 - 38.0, 400.0));
        assert_eq!(WINDOW_LEFT_OF_CENTER, 38.0);
    }

    #[test]
    fn a_dragged_screw_turns_and_spins_on_until_it_stops() {
        let tau = std::f32::consts::TAU;
        // a drag down of 10 points loosens it counterclockwise by 0.6 rad
        let mut t = ScrewTurn::default();
        assert!(!t.step(Some(10.0), 1.0 / 60.0));
        assert!((t.loose - 10.0 * SCREW_TURN_PER_POINT).abs() < 1e-5);
        assert!((t.angle() - (tau - t.loose)).abs() < 1e-5);
        assert!(t.spin < 0.0);
        // let go: it keeps turning the same way, slower each frame, then stops
        let mut last = t.loose;
        let mut speed = f32::MAX;
        let mut frames = 0;
        while t.step(None, 1.0 / 60.0) {
            let moved = t.loose - last;
            assert!(moved > 0.0 && moved <= speed + 1e-6);
            speed = moved;
            last = t.loose;
            frames += 1;
            assert!(frames < 600, "the screw never stops");
        }
        assert!(frames > 10);
        assert_eq!(t.spin, 0.0);
    }

    #[test]
    fn a_tight_screw_gives_a_little_clockwise_and_springs_back() {
        let id = egui::Id::unique("screw");
        let mut t = ScrewTurn::start(id);
        assert_eq!(t.loose, 0.0);
        assert_eq!(t.angle(), t.tight.rem_euclid(std::f32::consts::TAU));
        // a long drag up turns it only the elastic give past the tight position
        for _ in 0..30 {
            assert!(!t.step(Some(-10.0), 1.0 / 60.0));
        }
        assert!((t.loose + SCREW_GIVE).abs() < 1e-6);
        assert_eq!(t.spin, 0.0);
        // let go: it springs back to the tight position and stays there
        let mut frames = 0;
        while t.step(None, 1.0 / 60.0) {
            assert!(t.loose >= -SCREW_GIVE && t.loose <= 0.0);
            frames += 1;
            assert!(frames < 600, "the give never springs back");
        }
        assert_eq!(t.loose, 0.0);
        assert_eq!(t.spin, 0.0);
    }

    #[test]
    fn a_loosened_screw_turns_back_clockwise_and_stops_at_the_elastic_give() {
        let mut t = ScrewTurn::default();
        t.step(Some(10.0), 1.0 / 60.0);
        assert!((t.loose - 0.6).abs() < 1e-5);
        // dragging up 5 points turns it back by 0.3 rad
        t.step(Some(-5.0), 1.0 / 60.0);
        assert!((t.loose - 0.3).abs() < 1e-5);
        // dragging much further up stops at the elastic give
        t.step(Some(-100.0), 1.0 / 60.0);
        assert!((t.loose + SCREW_GIVE).abs() < 1e-6);
    }

    #[test]
    fn a_counterclockwise_spin_does_not_survive_a_clockwise_drag_at_the_limit() {
        let mut t = ScrewTurn::default();
        // a quick drag down leaves a counterclockwise spin
        t.step(Some(10.0), 1.0 / 60.0);
        assert!(t.spin < 0.0);
        // reversed: drag up past the tight position, held a few frames
        for _ in 0..5 {
            t.step(Some(-10.0), 1.0 / 60.0);
        }
        assert!((t.loose + SCREW_GIVE).abs() < 1e-6);
        assert_eq!(t.spin, 0.0);
        // a small drag down inside the give leaves a counterclockwise spin, but a frame held
        // still clears it
        t.step(Some(1.0), 1.0 / 60.0);
        assert!(t.loose < 0.0 && t.spin < 0.0);
        t.step(Some(0.0), 1.0 / 60.0);
        assert_eq!(t.spin, 0.0);
        // let go: it springs back to tight and never leaves the give counterclockwise
        let mut frames = 0;
        while t.step(None, 1.0 / 60.0) {
            assert!(t.loose <= 0.0, "it left the give counterclockwise");
            frames += 1;
            assert!(frames < 600);
        }
        assert_eq!((t.loose, t.spin), (0.0, 0.0));
    }

    #[test]
    fn a_free_clockwise_spin_stops_dead_at_the_tight_position() {
        let mut t = ScrewTurn {
            tight: 1.0,
            loose: 0.5,
            spin: 20.0,
        };
        let mut frames = 0;
        while t.step(None, 1.0 / 60.0) {
            assert!(t.loose >= 0.0, "it rebounded past the limit");
            frames += 1;
            assert!(frames < 600);
        }
        assert_eq!((t.loose, t.spin), (0.0, 0.0));
        assert_eq!(t.angle(), 1.0);
        // a counterclockwise spin is unchanged: it loosens the screw further
        let mut t = ScrewTurn {
            spin: -20.0,
            ..ScrewTurn::default()
        };
        assert!(t.step(None, 1.0 / 60.0));
        assert!(t.loose > 0.0);
    }

    #[test]
    fn some_units_have_phillips_screws_and_the_others_slotted() {
        assert_eq!(
            screw_head("ORB-Vinyl  (VINYL SIMULATOR)"),
            ScrewHead::Phillips
        );
        assert_eq!(
            screw_head("ORB-EQ1  (6-BAND PARAMETRIC, STEREO / MID / SIDE)"),
            ScrewHead::Phillips
        );
        assert_eq!(
            screw_head("ORB-LIMAX  (LOOKAHEAD LIMITER / MAXIMIZER)"),
            ScrewHead::Slotted
        );
        assert_eq!(screw_head("MASTERING RACK"), ScrewHead::Slotted);
        assert_eq!(screw_head(plate::SATURATION_TITLE), ScrewHead::Slotted);
        assert_eq!(screw_head(plate::COMPRESSOR_TITLE), ScrewHead::Phillips);
    }

    #[test]
    fn a_knob_maps_its_range_both_ways() {
        let lin = Spec::lin("", -12.0, 12.0, 0.0, fmt_db);
        assert_eq!(lin.to_t(0.0), 0.5);
        assert_eq!(lin.value_at(1.0), 12.0);
        let log = Spec::log("", 20.0, 20_000.0, 1000.0, fmt_hz);
        assert!((log.to_t(632.4555) - 0.5).abs() < 1e-3);
        assert!((log.value_at(log.to_t(1234.0)) - 1234.0).abs() < 0.1);
        assert_eq!(log.to_t(1.0), 0.0, "below the range clamps");
    }

    #[test]
    fn the_eq_graph_maps_frequency_and_level() {
        let r = Rect::from_min_size(pos2(10.0, 20.0), vec2(600.0, 200.0));
        assert!((freq_to_x(r, F_MIN) - r.left()).abs() < 1e-3);
        assert!((freq_to_x(r, F_MAX) - r.right()).abs() < 1e-3);
        assert!((x_to_freq(r, freq_to_x(r, 1234.0)) - 1234.0).abs() < 0.5);
        assert!((db_to_y(r, 0.0) - r.center().y).abs() < 1e-3);
        assert!(db_to_y(r, 6.0) < db_to_y(r, 0.0));
    }

    #[test]
    fn the_formats_read_well() {
        assert_eq!(fmt_hz(80.0), "80 Hz");
        assert_eq!(fmt_hz(11_000.0), "11.00 kHz");
        assert_eq!(fmt_db(1.0), "+1.0 dB");
        assert_eq!(fmt_ms(5.0), "5.0 ms");
        assert_eq!(fmt_ms(250.0), "250 ms");
    }

    /// Runs two frames of the rack's window in a headless egui context; gives the circles
    /// (radius, fill) the last frame drew.
    fn run_frames(rack: &mut MasterRack) -> Vec<(f32, Color32)> {
        fn circles(s: &Shape, out: &mut Vec<(f32, Color32)>) {
            match s {
                Shape::Circle(c) => out.push((c.radius, c.fill)),
                Shape::Vec(v) => v.iter().for_each(|s| circles(s, out)),
                _ => {}
            }
        }
        let ctx = egui::Context::default();
        let mut drawn = Vec::new();
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                in_window(ui, rack);
            });
            out.textures_delta.clear();
            drawn.clear();
            for c in &out.shapes {
                circles(&c.shape, &mut drawn);
            }
        }
        drawn
    }

    /// The LFO unit draws in every TEXTURE and zoom, front and back, at the height the back
    /// gives its plate.
    #[test]
    fn the_lfo_unit_draws_in_every_texture_and_zoom_and_the_back_matches() {
        for texture in [RackTexture::Off, RackTexture::Grain, RackTexture::Desk] {
            for zoom in [0.75, 1.0, 1.5] {
                let mut rack = MasterRack {
                    texture,
                    zoom,
                    ..Default::default()
                };
                rack.settings.banks[0].lfo.lfo[0].sync = true;
                run_frames(&mut rack);
                let h = rack.unit_heights.clone();
                eprintln!("{texture:?} zoom {zoom}: unit heights {h:?}");
                let lfo = Plate::Module(ModuleRef::new(ModuleKind::Lfo, 0));
                assert_eq!(h[&lfo], lfo.default_height(), "{texture:?} {zoom}: {h:?}");
                rack.flip();
                let drawn = run_frames(&mut rack);
                assert_eq!(rack.unit_heights, h, "the back keeps the front's heights");
                // every rear plate as tall as its front (less the gap under it), and as tall
                // as its CV strip needs
                assert_eq!(rack.plates.len(), 18);
                for &(p, r) in &rack.plates {
                    let gap = h[&p] - r.height();
                    assert!(
                        (gap - PLATE_GAP).abs() < 1e-3,
                        "{texture:?} {zoom}: {p:?} {gap}"
                    );
                    assert!(r.height() >= patch::needed_height(p, r.width()), "{p:?}");
                }
                // one CV jack per control of the registry, and the 17 outputs (the shapes come
                // out scaled by the zoom)
                let holes = drawn
                    .iter()
                    .filter(|&&(r, c)| {
                        (r - patch::HOLE_R * zoom).abs() < 1e-3 && c == Color32::BLACK
                    })
                    .count();
                // (the default patch has no mixer, whose plate has its 8 jacks)
                let controls = orb_engine::master_rack::params::params()
                    .iter()
                    .filter(|p| p.unit != orb_engine::master_rack::params::Unit::Mixer)
                    .count();
                assert_eq!(holes, controls + 17, "{texture:?} {zoom}");
            }
        }
    }

    /// The screen of the headless tests: tall enough for the whole back at 1.5x.
    const SCREEN: Vec2 = vec2(1400.0, 4600.0);

    /// The rack as the window holds it: in the window's width at 1x (the zoomed rack is laid
    /// out at that width too).
    fn in_window(ui: &mut Ui, rack: &mut MasterRack) -> bool {
        let width = (WINDOW_W - 16.0) * rack.zoom;
        let r = Rect::from_min_size(ui.cursor().min, vec2(width, SCREEN.y));
        ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
            zoomed_rack_ui(ui, rack)
        })
        .inner
    }

    /// One frame of the rack with `events`; gives whether a setting changed (what the app
    /// sends to the player).
    fn step(ctx: &egui::Context, rack: &mut MasterRack, events: Vec<egui::Event>) -> bool {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)),
            events,
            ..Default::default()
        };
        let mut changed = false;
        let mut out = ctx.run_ui(input, |ui| {
            changed = in_window(ui, rack);
        });
        out.textures_delta.clear();
        changed
    }

    /// Where `jack` is on the screen: its place in the rack's layer, through the zoom.
    fn screen_pos(ctx: &egui::Context, rack: &MasterRack, jack: patch::Jack) -> Pos2 {
        let p = rack.cv.pos(jack).expect("the jack is drawn");
        let layer = egui::Id::unique("master_rack_zoom");
        [egui::Order::Background, egui::Order::Middle]
            .into_iter()
            .find_map(|o| ctx.layer_transform_to_global(egui::LayerId::new(o, layer)))
            .map_or(p, |t| t * p)
    }

    /// Presses the primary button at `from`, drags to `to` and lets go; gives whether a frame
    /// changed a setting.
    fn drag(ctx: &egui::Context, rack: &mut MasterRack, from: Pos2, to: Pos2) -> bool {
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let mut changed = false;
        for events in [
            vec![egui::Event::PointerMoved(from)],
            vec![button(from, true)],
            vec![egui::Event::PointerMoved(from + vec2(0.0, 14.0))],
            vec![egui::Event::PointerMoved(to)],
            vec![button(to, false)],
            vec![],
        ] {
            changed |= step(ctx, rack, events);
        }
        changed
    }

    /// The rack turned around, drawn twice (the jacks' places are known).
    fn back_rack(zoom: f32) -> (egui::Context, MasterRack) {
        let ctx = egui::Context::default();
        let mut rack = MasterRack {
            zoom,
            ..Default::default()
        };
        rack.settings.active = true;
        step(&ctx, &mut rack, vec![]);
        rack.flip();
        step(&ctx, &mut rack, vec![]);
        step(&ctx, &mut rack, vec![]);
        (ctx, rack)
    }

    /// Patching with the pointer, at 1x and zoomed: a cable dragged from an output to an input
    /// (and from an input to an output), an end moved, an end dropped on nothing, and a taken
    /// jack refused. Each change is a settings change at once (sent to the player).
    #[test]
    fn cables_are_patched_by_dragging() {
        use orb_engine::master_rack::CvSource;
        use orb_engine::master_rack::params::ParamRef;
        use patch::Jack;
        let source = |i| CvSource::from_index(i).unwrap();
        for zoom in ZOOMS {
            let (ctx, mut rack) = back_rack(zoom);
            let out = |i| Jack::Out(source(i));
            let inp = |k| Jack::In(ParamRef::from_key(k).unwrap());
            let at = |rack: &MasterRack, j| screen_pos(&ctx, rack, j);
            let key_of = |c: orb_engine::master_rack::RackCvCable| c.to.param().unwrap().key();
            // create: LFO 1 OUT 1 into EQ band 3 freq
            let (a, b) = (at(&rack, out(0)), at(&rack, inp("eq.band3.freq")));
            assert!(
                drag(&ctx, &mut rack, a, b),
                "zoom {zoom}: the player gets the cable"
            );
            let c = rack.settings.cv.cable_from(source(0));
            let c = c.expect("plugged");
            assert_eq!(key_of(c), "eq.band3.freq", "zoom {zoom}");
            assert_eq!(c.trim, 0.5, "zoom {zoom}");
            // create the other way: from the limiter's ceiling to the sum
            let (a, b) = (at(&rack, inp("limiter.ceiling_db")), at(&rack, out(16)));
            assert!(drag(&ctx, &mut rack, a, b));
            assert_eq!(rack.settings.cv.cables().count(), 2);
            // one per jack: a new cable from LFO 2 OUT 1 onto the taken band 3 input
            let (a, b) = (at(&rack, out(8)), at(&rack, inp("eq.band3.freq")));
            assert!(
                !drag(&ctx, &mut rack, a, b),
                "a taken input refuses a cable"
            );
            assert_eq!(rack.settings.cv.cables().count(), 2);
            // move: the band 3 end to band 4's gain
            let (a, b) = (
                at(&rack, inp("eq.band3.freq")),
                at(&rack, inp("eq.band4.gain_db")),
            );
            assert!(drag(&ctx, &mut rack, a, b));
            let c = rack.settings.cv.cable_from(source(0));
            assert_eq!(key_of(c.unwrap()), "eq.band4.gain_db");
            // move the output end: LFO 1 OUT 1 to LFO 2 INV 2
            let (a, b) = (at(&rack, out(0)), at(&rack, out(13)));
            assert!(drag(&ctx, &mut rack, a, b));
            let c = rack.settings.cv.cable_from(source(13));
            assert_eq!(key_of(c.unwrap()), "eq.band4.gain_db");
            // remove: the sum's end dropped on an empty spot of the plate
            let a = at(&rack, out(16));
            let nowhere = a + vec2(0.0, -60.0);
            assert!(drag(&ctx, &mut rack, a, nowhere));
            assert_eq!(rack.settings.cv.cables().count(), 1, "zoom {zoom}");
            assert!(rack.cv.grab.is_none());
        }
    }

    /// The red rings of the jacks where the cable in the hand would close a loop, in the frame
    /// with `events`.
    fn loop_rings(ctx: &egui::Context, rack: &mut MasterRack, events: Vec<egui::Event>) -> usize {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            in_window(ui, rack);
        });
        out.textures_delta.clear();
        fn count(s: &Shape) -> usize {
            match s {
                Shape::Circle(c) => {
                    let red = [0.6, 1.0]
                        .iter()
                        .any(|&a| c.stroke.color == patch::LOOP_RED.gamma_multiply(a));
                    usize::from(red && c.fill == Color32::TRANSPARENT)
                }
                Shape::Vec(v) => v.iter().map(count).sum(),
                _ => 0,
            }
        }
        out.shapes.iter().map(|c| count(&c.shape)).sum()
    }

    /// AC #5 of task-208: on the back, with real pointer drags, a splitter feeds STEREO and
    /// ORB-EQ1 in parallel into the mixer (two plugged ends moved and a new cable), at 1x and
    /// zoomed. Each drag is a change for the player, whose plan runs the parallel paths: with
    /// both modules passing the signal through, the mixer's output is twice the input. A cable
    /// that would close a loop is refused, ringed in red while it is in the hand and named in
    /// the status bar. The patch made by hand comes back from the `.rbr` text.
    #[test]
    fn a_splitter_feeds_two_modules_into_the_mixer_by_dragging() {
        use orb_engine::master_rack::{
            ModuleKind, ModuleRef, RackPatch, RackUpdate, SPLITTER_OUT_B,
        };
        use patch::Jack;
        for zoom in [0.75, 1.0] {
            let ctx = egui::Context::default();
            let mut rack = MasterRack {
                zoom,
                ..Default::default()
            };
            rack.settings.active = true;
            rack.settings.patch = RackPatch::empty();
            let kinds = [
                ModuleKind::Splitter,
                ModuleKind::Stereo,
                ModuleKind::Eq,
                ModuleKind::Mixer,
            ];
            for (k, kind) in kinds.into_iter().enumerate() {
                assert!(rack.insert_module(kind, k));
            }
            let [split, stereo, eq, mix] = kinds.map(|k| ModuleRef::new(k, 0));
            let start = rack.settings.patch;
            // auto-routed in series: MASTER IN, the splitter's OUT A, STEREO, ORB-EQ1, the
            // mixer's IN 1, MASTER OUT
            assert_eq!(start.source(stereo.input(0)), Some(split.output(0)));
            assert_eq!(start.source(mix.input(0)), Some(eq.output(0)));
            step(&ctx, &mut rack, vec![]);
            rack.flip();
            step(&ctx, &mut rack, vec![]);
            step(&ctx, &mut rack, vec![]);
            let at = |rack: &MasterRack, j| screen_pos(&ctx, rack, j);
            let jin = |m: ModuleRef, p| Jack::AudioIn(m.input(p));
            let jout = |m: ModuleRef, p| Jack::AudioOut(m.output(p));
            // ORB-EQ1's cable moved from IN 1 to IN 2
            let (a, b) = (at(&rack, jin(mix, 0)), at(&rack, jin(mix, 1)));
            assert!(drag(&ctx, &mut rack, a, b), "zoom {zoom}");
            // STEREO's cable moved from ORB-EQ1's input to IN 1
            let (a, b) = (at(&rack, jin(eq, 0)), at(&rack, jin(mix, 0)));
            assert!(drag(&ctx, &mut rack, a, b), "zoom {zoom}");
            // a new cable from the splitter's OUT B, dropped on ORB-EQ1's R jack
            let (a, b) = (
                at(&rack, jout(split, SPLITTER_OUT_B)),
                at(&rack, jin(eq, 0)),
            );
            let r = b + vec2(back::PAIR * zoom, 0.0);
            assert!(drag(&ctx, &mut rack, a, r), "zoom {zoom}");
            let mut want = start;
            want.disconnect(mix.input(0));
            want.disconnect(eq.input(0));
            want.connect(eq.output(0), mix.input(1)).unwrap();
            want.connect(stereo.output(0), mix.input(0)).unwrap();
            want.connect(split.output(SPLITTER_OUT_B), eq.input(0))
                .unwrap();
            assert_eq!(rack.settings.patch, want, "zoom {zoom}");
            assert!(rack.cv.grab.is_none() && rack.notice.is_none());
            // a loop: the mixer's output to the splitter's input, both freed first by dropping
            // their plugged ends on nothing
            for j in [jin(ModuleRef::MASTER_OUT, 0), jin(split, 0)] {
                let a = at(&rack, j);
                assert!(drag(&ctx, &mut rack, a, a + vec2(0.0, -24.0 * zoom)));
            }
            assert_eq!(rack.settings.patch.target(mix.output(0)), None);
            let before = rack.settings;
            let (a, b) = (at(&rack, jout(mix, 0)), at(&rack, jin(split, 0)));
            let press = |pos, pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            loop_rings(&ctx, &mut rack, vec![egui::Event::PointerMoved(a)]);
            loop_rings(&ctx, &mut rack, vec![press(a, true)]);
            loop_rings(&ctx, &mut rack, vec![egui::Event::PointerMoved(b)]);
            assert!(
                rack.cv.grab.is_some(),
                "zoom {zoom}: the cable is in the hand"
            );
            // ringed, two jacks each: the splitter's input and the mixer's own free IN 3 and
            // IN 4 (its taken IN 1 and IN 2 take no cable at all); MASTER OUT's is lit
            let rings = loop_rings(&ctx, &mut rack, vec![egui::Event::PointerMoved(b)]);
            assert_eq!(rings, 6, "zoom {zoom}");
            loop_rings(&ctx, &mut rack, vec![press(b, false)]);
            step(&ctx, &mut rack, vec![]);
            assert_eq!(rack.settings, before, "zoom {zoom}: refused");
            let notice = rack.notice.take().expect("the status bar says why");
            assert_eq!(
                notice,
                "Not patched: MIXER AUDIO OUT to SPLITTER AUDIO IN would close a loop"
            );
            // patched back: MASTER IN into the splitter, the mixer to MASTER OUT
            for (a, b) in [
                (jout(ModuleRef::MASTER_IN, 0), jin(split, 0)),
                (jout(mix, 0), jin(ModuleRef::MASTER_OUT, 0)),
            ] {
                let (a, b) = (at(&rack, a), at(&rack, b));
                assert!(drag(&ctx, &mut rack, a, b), "zoom {zoom}");
            }
            assert_eq!(rack.settings.patch, want, "zoom {zoom}");
            // what the player gets: the plan runs both paths into the mixer
            let update = RackUpdate::new(rack.settings).expect("a valid patch");
            let plan = *update.plan();
            let step_of = |m| plan.steps().iter().find(|s| s.module == m).copied();
            let mixer = step_of(mix).expect("the mixer runs");
            assert!(mixer.inputs[0].is_some() && mixer.inputs[1].is_some());
            assert!(mixer.inputs[2].is_none() && mixer.inputs[3].is_none());
            let mut eng = orb_engine::master_rack::MasterRack::new();
            eng.update(update);
            // switched off, STEREO and ORB-EQ1 (its SUB CLEAN too, task-235) pass their input
            // through
            let mut s = rack.settings;
            s.banks[0].sub_clean.enabled = false;
            s.banks[0].eq.enabled = false;
            s.banks[0].stereo.enabled = false;
            eng.update(RackUpdate::new(s).unwrap());
            let (mut l, mut r) = (vec![0.25f32; 4096], vec![-0.125f32; 4096]);
            eng.process_stereo(&mut l, &mut r);
            assert_eq!(*eng.plan(), plan, "the engine runs the patch made by hand");
            assert!(l.iter().all(|&x| x == 0.5), "zoom {zoom}: {:?}", &l[..4]);
            assert!(r.iter().all(|&x| x == -0.25), "zoom {zoom}: {:?}", &r[..4]);
            // saved with the song and loaded again
            let text = crate::rack_file::to_text_rack(&rack.settings, rack.rack_trims());
            let (loaded, _, report) = crate::rack_file::from_text_rack(&text).unwrap();
            assert_eq!(loaded.patch, want);
            assert_eq!(report.audio_dropped, 0);
        }
    }

    /// A rack with the modules `kinds` in the empty patch, auto-routed in series and turned to
    /// its back, drawn three times (the jacks' places are known).
    fn back_rack_with(
        kinds: &[orb_engine::master_rack::ModuleKind],
    ) -> (egui::Context, MasterRack) {
        let ctx = egui::Context::default();
        let mut rack = MasterRack::default();
        rack.settings.active = true;
        rack.settings.patch = orb_engine::master_rack::RackPatch::empty();
        for (k, &kind) in kinds.iter().enumerate() {
            assert!(rack.insert_module(kind, k));
        }
        step(&ctx, &mut rack, vec![]);
        rack.flip();
        step(&ctx, &mut rack, vec![]);
        step(&ctx, &mut rack, vec![]);
        (ctx, rack)
    }

    /// Every audio cable of `patch` as (output, input), for the modules of the rack and MASTER
    /// OUT, in input order.
    fn audio_cables(
        patch: &orb_engine::master_rack::RackPatch,
    ) -> Vec<(
        orb_engine::master_rack::PortRef,
        orb_engine::master_rack::PortRef,
    )> {
        use orb_engine::master_rack::ModuleRef;
        let mut all: Vec<ModuleRef> = patch.modules().to_vec();
        all.push(ModuleRef::MASTER_OUT);
        all.iter()
            .flat_map(|m| (0..m.kind.inputs() as u8).map(|p| m.input(p)))
            .filter_map(|i| patch.source(i).map(|o| (o, i)))
            .collect()
    }

    /// Task-283: a machine's cable dropped on ORB-ClassComp's KEY IN turns its KEY to IN and
    /// leaves the machine in the mix; moved to an audio input or pulled out, the KEY is where it
    /// was. The KEY IN is at the right of AUDIO IN and at the left of AUDIO OUT, and MASTER IN's
    /// KEY OUT goes there too; a loop is refused.
    #[test]
    fn a_cable_in_the_key_in_turns_the_key() {
        use orb_engine::master_rack::{KeySource, MASTER_IN_KEY808, ModuleKind, ModuleRef};
        use patch::Jack;
        let kinds = [ModuleKind::ClassComp, ModuleKind::Mixer];
        let (ctx, mut rack) = back_rack_with(&kinds);
        let [comp, mix] = kinds.map(|k| ModuleRef::new(k, 0));
        rack.settings.banks[0].classcomp.key = KeySource::Tr808;
        let key = Jack::AudioIn(comp.key_in().unwrap());
        let out = Jack::AudioOut(ModuleRef::machine(3).output(0));
        let at = |rack: &MasterRack, j| screen_pos(&ctx, rack, j);
        let state = |r: &MasterRack| {
            let c = &r.settings.banks[0].classcomp;
            (c.key_in, c.key, machine::is_direct(&r.settings, 3))
        };
        let x = |j| at(&rack, j).x;
        assert!(x(Jack::AudioIn(comp.input(0))) < x(key));
        assert!(x(key) < x(Jack::AudioOut(comp.output(0))));
        // from the mix to the KEY IN
        let (a, b) = (at(&rack, out), at(&rack, key));
        assert!(drag(&ctx, &mut rack, a, b));
        assert_eq!(state(&rack), (true, KeySource::Tr808, false));
        assert_eq!(rack.settings.patch.machines(), [false, false, false, true]);
        // on to the mixer
        let to = at(&rack, Jack::AudioIn(mix.input(1)));
        assert!(drag(&ctx, &mut rack, b, to));
        assert_eq!(state(&rack), (false, KeySource::Tr808, true));
        // back, and pulled out onto nothing
        assert!(drag(&ctx, &mut rack, to, b));
        assert_eq!(state(&rack), (true, KeySource::Tr808, false));
        let mut cv = std::mem::take(&mut rack.cv);
        assert!(cv.disconnect(&mut rack.settings, key));
        rack.cv = cv;
        step(&ctx, &mut rack, vec![]);
        assert_eq!(state(&rack), (false, KeySource::Tr808, false));
        assert_eq!(rack.settings.patch.machines(), [false; 4]);
        // MASTER IN's KEY OUT, then the mixer's output, which the compressor feeds
        let from = at(
            &rack,
            Jack::AudioOut(ModuleRef::MASTER_IN.output(MASTER_IN_KEY808)),
        );
        assert!(drag(&ctx, &mut rack, from, b));
        assert_eq!(state(&rack), (true, KeySource::Tr808, false));
        assert!(drag(&ctx, &mut rack, b, from + vec2(0.0, -40.0)));
        assert!(!state(&rack).0);
        let end = at(&rack, Jack::AudioIn(ModuleRef::MASTER_OUT.input(0)));
        assert!(!drag(&ctx, &mut rack, end, b));
        assert!(!state(&rack).0);
        let told = rack.notice.take().unwrap_or_default();
        assert!(
            told.contains("MIXER AUDIO OUT to ORB-ClassComp KEY IN would close a loop"),
            "{told}"
        );
    }

    /// Task-239: audio cables made by hand with the pointer stay through the editing of the
    /// modules. A module inserted goes into one cable and moves around in one, and the rack
    /// without it stays the same (task-259); removing a cabled module takes only its own
    /// cables out. Each step is checked cable by cable.
    #[test]
    fn hand_cables_stay_through_inserting_moving_and_removing_modules() {
        use orb_engine::master_rack::{ModuleKind, ModuleRef, SPLITTER_OUT_B};
        use patch::Jack;
        let kinds = [
            ModuleKind::Splitter,
            ModuleKind::Stereo,
            ModuleKind::Eq,
            ModuleKind::Mixer,
        ];
        let (ctx, mut rack) = back_rack_with(&kinds);
        let [split, stereo, eq, mix] = kinds.map(|k| ModuleRef::new(k, 0));
        let at = |rack: &MasterRack, j| screen_pos(&ctx, rack, j);
        let jin = |m: ModuleRef, p| Jack::AudioIn(m.input(p));
        let jout = |m: ModuleRef, p| Jack::AudioOut(m.output(p));
        // by hand, as in the splitter test: ORB-EQ1 to the mixer's IN 2, STEREO to IN 1, and
        // the splitter's OUT B into ORB-EQ1
        let (a, b) = (at(&rack, jin(mix, 0)), at(&rack, jin(mix, 1)));
        assert!(drag(&ctx, &mut rack, a, b));
        let (a, b) = (at(&rack, jin(eq, 0)), at(&rack, jin(mix, 0)));
        assert!(drag(&ctx, &mut rack, a, b));
        let (a, b) = (
            at(&rack, jout(split, SPLITTER_OUT_B)),
            at(&rack, jin(eq, 0)),
        );
        let r = b + vec2(back::PAIR * rack.zoom, 0.0);
        assert!(drag(&ctx, &mut rack, a, r));
        let hand = [
            (split.output(SPLITTER_OUT_B), eq.input(0)),
            (eq.output(0), mix.input(1)),
            (stereo.output(0), mix.input(0)),
        ];
        let has = |rack: &MasterRack, c: (_, _)| audio_cables(&rack.settings.patch).contains(&c);
        for c in hand {
            assert!(has(&rack, c), "{c:?}");
        }
        let before = audio_cables(&rack.settings.patch);
        // insert: a compressor between STEREO and ORB-EQ1, which are not cabled to each other:
        // it goes into STEREO's cable to the mixer's IN 1, opened and closed through it
        // (task-259), and no other cable changes
        let at_eq = rack.settings.patch.position(eq).unwrap();
        assert!(rack.insert_module(ModuleKind::Compressor, at_eq));
        let comp = ModuleRef::new(ModuleKind::Compressor, 0);
        let patch = &rack.settings.patch;
        assert_eq!(patch.source(comp.input(0)), Some(stereo.output(0)));
        assert_eq!(patch.source(mix.input(0)), Some(comp.output(0)));
        assert!(has(&rack, hand[0]) && has(&rack, hand[1]));
        // without it, the rack is as it was
        let without = |rack: &MasterRack| {
            let mut patch = rack.settings.patch;
            patch.remove(comp).unwrap();
            let mut all = audio_cables(&patch);
            all.sort_by_key(|c| (c.1.module, c.1.port));
            all
        };
        let mut sorted = before.clone();
        sorted.sort_by_key(|c| (c.1.module, c.1.port));
        assert_eq!(without(&rack), sorted);
        // move it to the top and to the bottom of the rack, and through the column's drop
        for pos in [0, rack.settings.patch.len() - 1, 2] {
            rack.move_module(comp, pos);
            assert_eq!(without(&rack), sorted, "moved to {pos}");
        }
        // the draw of the frames after the edits changes nothing
        step(&ctx, &mut rack, vec![]);
        assert_eq!(without(&rack), sorted);
        // remove: the compressor, and its own cables with it
        assert!(rack.remove_module(comp));
        for c in hand {
            assert!(has(&rack, c), "after removing the compressor: {c:?}");
        }
        assert!(
            audio_cables(&rack.settings.patch)
                .iter()
                .all(|c| c.0.module != comp)
        );
        // remove a module that has a hand cable: only the cables that touch it go
        let others: Vec<_> = audio_cables(&rack.settings.patch)
            .into_iter()
            .filter(|c| c.0.module != stereo && c.1.module != stereo)
            .collect();
        assert!(rack.remove_module(stereo));
        let after = audio_cables(&rack.settings.patch);
        for c in &others {
            assert!(
                after.contains(c),
                "after removing STEREO: {c:?} in {after:?}"
            );
        }
        assert!(
            after
                .iter()
                .all(|c| c.0.module != stereo && c.1.module != stereo)
        );
        assert!(has(&rack, hand[0]) && has(&rack, hand[1]));
        // the plan of what is left is valid for the player
        assert!(orb_engine::master_rack::RackUpdate::new(rack.settings).is_ok());
    }

    /// Task-239: a rack with two copies of ORB-EQ1, the second cabled by hand and the two with
    /// their own settings, in bypass, is saved as a `.rbr`, File > New in between, and comes
    /// back equal: patch, params of both copies and bypass.
    #[test]
    fn two_copies_cabled_by_hand_come_back_from_the_rbr_after_file_new() {
        use orb_engine::master_rack::{ModuleKind, ModuleRef};
        use patch::Jack;
        let (ctx, mut rack) = back_rack_with(&[ModuleKind::Eq, ModuleKind::Eq]);
        let [e1, e2] = [0, 1].map(|i| ModuleRef::new(ModuleKind::Eq, i));
        let at = |rack: &MasterRack, j| screen_pos(&ctx, rack, j);
        let jin = |m: ModuleRef, p| Jack::AudioIn(m.input(p));
        let jout = |m: ModuleRef, p| Jack::AudioOut(m.output(p));
        // free the first copy's input and the second's, then MASTER IN into the second copy
        // by hand: the first copy stays in the rack, uncabled
        for j in [jin(e1, 0), jin(e2, 0)] {
            let a = at(&rack, j);
            let nowhere = a + vec2(0.0, -24.0 * rack.zoom);
            assert!(drag(&ctx, &mut rack, a, nowhere));
        }
        let (a, b) = (
            at(&rack, jout(ModuleRef::MASTER_IN, 0)),
            at(&rack, jin(e2, 0)),
        );
        assert!(drag(&ctx, &mut rack, a, b));
        let patch = rack.settings.patch;
        assert_eq!(
            patch.source(e2.input(0)),
            Some(ModuleRef::MASTER_IN.output(0))
        );
        assert_eq!(patch.source(e1.input(0)), None);
        assert_eq!(
            patch.source(ModuleRef::MASTER_OUT.input(0)),
            Some(e2.output(0))
        );
        // the copies' own params, and the rack in bypass
        // (a bank without an ORB-LFO2000 in the rack has no `lfo` table: it reads back off)
        for bank in &mut rack.settings.banks {
            bank.lfo = crate::rack_file::lfo_off();
        }
        rack.settings.banks[0].eq.output_db = 3.0;
        rack.settings.banks[1].eq.output_db = -4.5;
        rack.settings.banks[1].eq.bands[2].freq = 1234.0;
        rack.settings.banks[0].eq.enabled = false;
        rack.settings.active = false;
        rack.bypass = true;
        let saved = rack.settings;
        let text = crate::rack_file::to_text_rack(&rack.settings, rack.rack_trims());
        assert!(text.contains("active = false"));
        // File > New
        rack.apply_rack(crate::rack_file::default_rack());
        assert_eq!(rack.settings, crate::rack_file::default_rack());
        assert_ne!(rack.settings.patch, saved.patch);
        // the file again
        let (loaded, trims, report) = crate::rack_file::from_text_rack(&text).unwrap();
        rack.apply_rack(loaded);
        rack.set_rack_trims(trims);
        assert_eq!(report.audio_dropped, 0);
        assert_eq!(rack.settings.patch, saved.patch);
        assert_eq!(rack.settings.banks[0], saved.banks[0]);
        assert_eq!(rack.settings.banks[1], saved.banks[1]);
        // (the file keeps the two copies in the rack; the unused banks come back as new)
        assert_eq!(rack.settings.active, saved.active);
        assert_eq!(rack.settings.cv, saved.cv);
        assert!(rack.bypass && !rack.settings.active);
        // and it draws and takes the pointer as before
        step(&ctx, &mut rack, vec![]);
        assert_eq!(rack.settings.patch, saved.patch);
        assert_eq!(rack.settings.banks[..2], saved.banks[..2]);
    }

    /// The fronts of task-208: the mixer has LEVEL and PAN under each input's name, turned by
    /// the pointer in its own bank (OFF at -60 dB); the splitter has no control, only its flow
    /// printed. Both are drawn in every TEXTURE.
    #[test]
    fn the_mixer_and_the_splitter_have_fronts() {
        use orb_engine::master_rack::{MIXER_OFF_DB, ModuleKind, RackPatch};
        for texture in [RackTexture::Off, RackTexture::Grain, RackTexture::Desk] {
            let ctx = egui::Context::default();
            let mut rack = MasterRack {
                texture,
                ..Default::default()
            };
            rack.settings.patch = RackPatch::empty();
            assert!(rack.insert_module(ModuleKind::Splitter, 0));
            assert!(rack.insert_module(ModuleKind::Mixer, 1));
            assert!(rack.insert_module(ModuleKind::Mixer, 2));
            let frame = |ctx: &egui::Context, rack: &mut MasterRack, events| {
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)),
                    events,
                    ..Default::default()
                };
                let mut changed = false;
                let mut out = ctx.run_ui(input, |ui| changed = in_window(ui, rack));
                out.textures_delta.clear();
                (changed, texts(&out.shapes))
            };
            frame(&ctx, &mut rack, vec![]);
            let (_, t) = frame(&ctx, &mut rack, vec![]);
            let at = |text: &str| -> Vec<Pos2> {
                let mut v: Vec<Pos2> = t
                    .iter()
                    .filter(|s| s.galley.text() == text)
                    .map(|s| s.pos + s.galley.rect.center().to_vec2())
                    .collect();
                v.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
                v
            };
            for name in ["IN 1", "IN 2", "IN 3", "IN 4"] {
                assert_eq!(at(name).len(), 2, "{name}: one per mixer");
            }
            assert_eq!(at("LEVEL").len(), 8);
            assert_eq!(at("PAN").len(), 8);
            for name in ["MIXER", "MIXER #2", "SPLITTER", "OUT A", "OUT B"] {
                assert_eq!(at(name).len(), 1, "{name}");
            }
            // IN 2's LEVEL of the second mixer down to OFF: its bank only
            let knob = at("LEVEL")[5];
            let changed = drag(&ctx, &mut rack, knob, knob + vec2(0.0, 400.0));
            assert!(changed, "{texture:?}: a change for the player");
            assert_eq!(rack.settings.banks[1].mixer.ch[1].level_db, MIXER_OFF_DB);
            assert_eq!(rack.settings.banks[0].mixer, Default::default());
            let (_, t) = frame(&ctx, &mut rack, vec![]);
            assert_eq!(t.iter().filter(|s| s.galley.text() == "OFF").count(), 1);
            // and PAN, its value read C, L or R
            let pan = at("PAN")[0];
            assert!(drag(&ctx, &mut rack, pan, pan + vec2(0.0, -40.0)));
            let p = rack.settings.banks[0].mixer.ch[0].pan;
            assert!(p > 0.2 && p <= 1.0, "{p}");
        }
    }

    /// While a cable is in the hand the jacks it can go to light up: the free jacks of the
    /// other kind, not a taken one; let go on nothing, the lights go out.
    #[test]
    fn the_free_jacks_light_up_while_a_cable_is_dragged() {
        use orb_engine::master_rack::params::{ParamId, Unit, params};
        use orb_engine::master_rack::{CvCable, CvOutput};
        let (ctx, mut rack) = back_rack(1.0);
        let taken = ParamId::from_key("vinyl.wow").unwrap();
        rack.settings
            .cv
            .plug(CvCable {
                from: CvOutput::from_index(5).unwrap(),
                to: taken,
                trim: 0.5,
            })
            .unwrap();
        step(&ctx, &mut rack, vec![]);
        let lights = |ctx: &egui::Context, rack: &mut MasterRack, events| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                in_window(ui, rack);
            });
            out.textures_delta.clear();
            fn count(s: &Shape) -> usize {
                match s {
                    Shape::Circle(c)
                        if c.radius == patch::LIGHT_R
                            && [0.55, 1.0]
                                .iter()
                                .any(|a| c.fill == patch::LIT.gamma_multiply(0.18 * a)) =>
                    {
                        1
                    }
                    Shape::Vec(v) => v.iter().map(count).sum(),
                    _ => 0,
                }
            }
            out.shapes.iter().map(|c| count(&c.shape)).sum::<usize>()
        };
        let a = screen_pos(
            &ctx,
            &rack,
            patch::Jack::Out(CvOutput::from_index(0).unwrap().into()),
        );
        let press = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        assert_eq!(
            lights(&ctx, &mut rack, vec![egui::Event::PointerMoved(a)]),
            0
        );
        lights(&ctx, &mut rack, vec![press(a, true)]);
        let mid = a + vec2(0.0, 40.0);
        lights(&ctx, &mut rack, vec![egui::Event::PointerMoved(mid)]);
        assert!(rack.cv.grab.is_some(), "the cable is in the hand");
        let lit = lights(&ctx, &mut rack, vec![egui::Event::PointerMoved(mid)]);
        // (the default patch has no mixer; no audio jack takes a CV cable)
        let jacks = params().iter().filter(|p| p.unit != Unit::Mixer).count();
        assert_eq!(lit, jacks - 1, "every input but the taken one");
        lights(&ctx, &mut rack, vec![press(mid, false)]);
        assert_eq!(lights(&ctx, &mut rack, vec![]), 0);
        assert_eq!(rack.settings.cv.cables().count(), 1, "dropped on nothing");
    }

    /// The trim knob of an input without a cable keeps its value through a save and a
    /// restore (the `.rbr` text and its restore path, `set_rack_trims`), and the next
    /// cable plugged there takes it.
    #[test]
    fn an_unplugged_inputs_trim_survives_save_and_restore() {
        use orb_engine::master_rack::CvOutput;
        use orb_engine::master_rack::params::ParamRef;
        use patch::Jack;
        let (ctx, mut rack) = back_rack(1.0);
        let q = ParamRef::from_key("eq.band2.q").unwrap();
        let knob = screen_pos(&ctx, &rack, Jack::In(q)) + vec2(16.0, 0.0);
        // up: from +50 % toward +100 %
        assert!(
            !drag(&ctx, &mut rack, knob, knob + vec2(0.0, -30.0)),
            "no cable: nothing for the player"
        );
        let trim = rack.rack_trims().get(q);
        assert!(trim > 0.75 && trim <= 1.0, "{trim}");
        assert!(rack.settings.cv.is_empty());
        // saved and restored as the app does
        let text = crate::rack_file::to_text_rack(&rack.settings, rack.rack_trims());
        let (settings, trims, _) = crate::rack_file::from_text_rack(&text).unwrap();
        let (ctx, mut back) = back_rack(1.0);
        back.apply_rack(settings);
        back.set_rack_trims(trims);
        let kept = back.rack_trims().get(q);
        assert!((kept - trim).abs() < 1e-3, "{kept} {trim}");
        // the next cable into it takes the knob's trim
        let out = Jack::Out(CvOutput::from_index(2).unwrap().into());
        let (a, b) = (
            screen_pos(&ctx, &back, out),
            screen_pos(&ctx, &back, Jack::In(q)),
        );
        assert!(drag(&ctx, &mut back, a, b));
        let cable = back.settings.cv.cable_into(q).unwrap();
        assert_eq!(cable.trim, kept);
    }

    /// The trim knob beside an input turns its cable's trim (up: more, down to negative), and
    /// the engine moves the control by the trim: the same LFO at trims +50 % and -50 % moves
    /// it the same span the opposite way.
    #[test]
    fn the_trim_knob_scales_and_inverts_the_modulation() {
        use orb_engine::master_rack::params::ParamRef;
        use orb_engine::master_rack::{CvSource, LFO_BLOCK};
        use patch::Jack;
        let (ctx, mut rack) = back_rack(1.0);
        let gain = ParamRef::from_key("eq.band3.gain_db").unwrap();
        let (a, b) = (
            screen_pos(&ctx, &rack, Jack::Out(CvSource::from_index(0).unwrap())),
            screen_pos(&ctx, &rack, Jack::In(gain)),
        );
        drag(&ctx, &mut rack, a, b);
        // the knob is right of the jack: 160 points of drag are its whole travel, so 80 down
        // take it from +50 % to about -50 % (the first few points start the drag)
        let knob = b + vec2(16.0, 0.0);
        assert!(drag(&ctx, &mut rack, knob, knob + vec2(0.0, 80.0)));
        let trim = rack.settings.cv.cable_into(gain).unwrap().trim;
        assert!(trim < -0.3 && trim > -0.55, "{trim}");
        let render = |trim: f32| {
            let mut s = rack.settings;
            s.banks[0].eq.enabled = true;
            s.banks[0].lfo.lfo[0].on = true;
            s.banks[0].lfo.lfo[0].rate_hz = 2.0;
            s.cv.set_trim(gain, trim);
            let mut eng = orb_engine::master_rack::MasterRack::new();
            eng.settings = s;
            eng.recalculate_filters();
            let mut norms = vec![];
            let (mut l, mut r) = (vec![0.1f32; 44_100], vec![0.1f32; 44_100]);
            for (cl, cr) in l.chunks_mut(LFO_BLOCK).zip(r.chunks_mut(LFO_BLOCK)) {
                eng.process_stereo(cl, cr);
                norms.push(eng.meters.cv[0].expect("the cable's meter").norm);
            }
            norms
        };
        // the knob at 0 dB (the middle) moved by cv x trim of the whole range
        let (up, down) = (render(0.25), render(-0.25));
        let span = |n: &[f32]| {
            let lo = n.iter().copied().fold(1.0f32, f32::min);
            let hi = n.iter().copied().fold(0.0f32, f32::max);
            (lo, hi)
        };
        let (lo, hi) = span(&up);
        assert!(
            (lo - 0.25).abs() < 1e-3 && (hi - 0.75).abs() < 1e-3,
            "{lo} {hi}"
        );
        let (dlo, dhi) = span(&down);
        assert!(
            (dlo - lo).abs() < 1e-4 && (dhi - hi).abs() < 1e-4,
            "the same span"
        );
        for (u, d) in up.iter().zip(&down) {
            assert!((u - 0.5 + (d - 0.5)).abs() < 1e-4, "inverted: {u} {d}");
        }
        let (lo, hi) = span(&render(0.125));
        assert!(
            (lo - 0.375).abs() < 1e-3 && (hi - 0.625).abs() < 1e-3,
            "{lo} {hi}"
        );
        assert_eq!(span(&render(0.0)), (0.5, 0.5), "trim 0: no modulation");
    }

    /// With a cable plugged the modulated knob draws its ring's dot, and the rate LEDs show
    /// the LFOs' outputs.
    #[test]
    fn a_plugged_cable_draws_a_ring_and_the_leds_follow_the_outputs() {
        use orb_engine::master_rack::params::ParamId;
        use orb_engine::master_rack::{CvMeter, CvOutput};
        let dots = |drawn: &[(f32, Color32)]| {
            drawn
                .iter()
                .filter(|&&(r, c)| r == live::DOT_RADIUS && c == live::RING)
                .count()
        };
        let mut rack = MasterRack::default();
        rack.settings.active = true;
        assert_eq!(dots(&run_frames(&mut rack)), 0, "no cable, no ring");
        rack.meters.modules.lfo[0].cv[CvOutput::normal(0, 0).index()] = Some(CvMeter {
            to: ParamId::from_key("input.trim_db").unwrap().into(),
            norm: 0.75,
        });
        let drawn = run_frames(&mut rack);
        assert_eq!(dots(&drawn), 1, "one modulated knob, one ring");
        // the LEDs: LFO 1 at its top, LFO 2 at its bottom
        rack.meters.modules.lfo[0].out = [1.0, -1.0];
        let drawn = run_frames(&mut rack);
        let (r, top) = lfo::led_disc(1.0, true);
        let (_, bottom) = lfo::led_disc(-1.0, true);
        assert_ne!(top, bottom);
        assert!(drawn.contains(&(r, top)), "LFO 1's LED is lit");
        assert!(drawn.contains(&(r, bottom)), "LFO 2's LED is dark");
        // an LFO that is off shows no light whatever its output
        assert_eq!(lfo::led_disc(1.0, false), lfo::led_disc(-1.0, false));
        assert_eq!(lfo::led_disc(1.0, false).1, bottom);
    }

    /// A cable's control is found by the address of its value, or by key for the division,
    /// and its driver is named.
    #[test]
    fn a_modulated_control_is_found_with_its_driver() {
        use orb_engine::master_rack::params::ParamId;
        use orb_engine::master_rack::{CvMeter, CvOutput};
        let mut rack = MasterRack::default();
        rack.settings.active = true;
        rack.meters.modules.lfo[0].cv[CvOutput::inverted(1, 2).index()] = Some(CvMeter {
            to: ParamId::from_key("input.trim_db").unwrap().into(),
            norm: 0.75,
        });
        rack.meters.modules.lfo[0].cv[CvOutput::SUM.index()] = Some(CvMeter {
            to: ParamId::from_key("lfo.lfo2.division").unwrap().into(),
            norm: 0.5,
        });
        let l = live::list(&rack);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].key, "input.trim_db");
        assert_eq!(l[0].driver, "LFO 2 INV 3");
        // 0.75 of -24 to +3 dB
        assert!((l[0].effective + 3.75).abs() < 1e-3, "{}", l[0].effective);
        assert_eq!(l[1].driver, "LFO 1+2 SUM");
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            live::publish(ui, &rack);
            let bank = &rack.settings.banks[0];
            let addr = std::ptr::from_ref(&bank.input_trim_db) as usize;
            assert_eq!(live::find(ui, addr, None).unwrap().driver, "LFO 2 INV 3");
            let other = std::ptr::from_ref(&bank.limiter.boost_db) as usize;
            assert!(live::find(ui, other, None).is_none());
            assert!(live::find(ui, 0, Some("lfo.lfo2.division")).is_some());
        });
        out.textures_delta.clear();
        // a cable from a copy into a copy's control: the knob of its own instance
        let eq2 = orb_engine::master_rack::params::ParamRef::from_key("eq#2.output_db").unwrap();
        rack.meters.modules.lfo[2].cv[0] = Some(CvMeter {
            to: eq2.into(),
            norm: 0.5,
        });
        let l = live::list(&rack);
        assert_eq!(l.len(), 3);
        assert_eq!(l[2].key, "eq#2.output_db");
        assert_eq!(l[2].driver, "ORB-LFO2000 #3 LFO 1 OUT 1");
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            live::publish(ui, &rack);
            let [eq1, eq2] =
                [0, 1].map(|i| std::ptr::from_ref(&rack.settings.banks[i].eq.output_db) as usize);
            assert!(live::find(ui, eq1, None).is_none());
            assert_eq!(live::find(ui, eq2, None).unwrap().key, "eq#2.output_db");
        });
        out.textures_delta.clear();
        // in bypass the meters are stale: nothing is shown
        rack.settings.active = false;
        assert!(live::list(&rack).is_empty());
    }

    // ---- the zoom's sharpness (task-209) ---------------------------------------------------

    /// One frame of the rack at `ppp` physical pixels per point, on a GPU that takes big
    /// textures; the parts missing in the frame are rasterized after it. Gives egui's output.
    fn frame_at(ctx: &egui::Context, rack: &mut MasterRack, ppp: f32) -> egui::FullOutput {
        let mut input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)),
            max_texture_side: Some(1 << 15),
            ..Default::default()
        };
        input
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .native_pixels_per_point = Some(ppp);
        // the textures at their final size, not a preview refined on a thread
        crate::app::no_previews(ctx);
        let mut out = ctx.run_ui(input, |ui| {
            in_window(ui, rack);
        });
        out.textures_delta.clear();
        crate::app::flush_part_textures(ctx);
        out
    }

    /// The textured quads of `shapes`: the texture, the rectangle on the screen (points) and
    /// the uv rectangle.
    pub(super) fn textured(
        shapes: &[egui::epaint::ClippedShape],
    ) -> Vec<(egui::TextureId, Rect, Rect)> {
        fn walk(s: &Shape, out: &mut Vec<(egui::TextureId, Rect, Rect)>) {
            match s {
                Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                Shape::Rect(r) => {
                    if let Some(b) = &r.brush {
                        out.push((b.fill_texture_id, r.rect, b.uv));
                    }
                }
                Shape::Mesh(m) => {
                    let pos: Vec<Pos2> = m.vertices.iter().map(|v| v.pos).collect();
                    let uv: Vec<Pos2> = m.vertices.iter().map(|v| v.uv).collect();
                    out.push((
                        m.texture_id,
                        Rect::from_points(&pos),
                        Rect::from_points(&uv),
                    ));
                }
                _ => {}
            }
        }
        let mut out = vec![];
        for c in shapes {
            walk(&c.shape, &mut out);
        }
        out
    }

    /// The text shapes of `shapes`.
    pub(super) fn texts(shapes: &[egui::epaint::ClippedShape]) -> Vec<egui::epaint::TextShape> {
        fn walk(s: &Shape, out: &mut Vec<egui::epaint::TextShape>) {
            match s {
                Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                Shape::Text(t) => out.push(t.clone()),
                _ => {}
            }
        }
        let mut out = vec![];
        for c in shapes {
            walk(&c.shape, &mut out);
        }
        out
    }

    /// The zooms the tests take: the top bar's ends and steps, and 1x.
    const ZOOMS: [f32; 4] = [0.75, 1.0, 1.25, 1.5];

    /// AC #1: a knob, a plate (the panel's grain, TEXTURE 1), the desk's tile (TEXTURE 2) and
    /// the wood sides are rasterized at their size on the screen at every zoom: the texture
    /// asked for is the texture made, and it is drawn exactly one texel per physical pixel.
    /// The front and the back. The desk's tile is one texel
    /// per point times the zoom at any density (`backdrop::tile_shape`), so it is checked
    /// against points.
    #[test]
    fn the_parts_are_rasterized_at_their_size_on_the_screen_at_every_zoom() {
        // the desk texture is put back on any exit
        let _look = art::LookGuard::take();
        art::set_desk_texture(crate::settings::DeskTexture::Fine);
        // every wood and every tile are looked for all the same: code outside the tests (the
        // menu) may change them too
        let woods = ["", "_oak", "_walnut", "_cherry", "_ebony"]
            .iter()
            .flat_map(|w| [format!("wood_left{w}"), format!("wood_right{w}")])
            .collect::<Vec<_>>();
        let woods: Vec<&str> = woods.iter().map(String::as_str).collect();
        let knobs = [
            "knob_808_red_body",
            "knob_909_body",
            "knob_303_body",
            "knob_22_body",
            // ORB-LFO2000's own knob, whatever the TEXTURE: the part that does not turn
            "rack_knob_lfo_body",
        ];
        let tiles = [
            "desk_tile",
            "desk_tile_coarse",
            "desk_tile_brushed",
            "desk_tile_carbon",
            "desk_tile_dots",
            "desk_tile_houndstooth",
        ];
        let mut runs = vec![];
        for texture in [RackTexture::Grain, RackTexture::Desk] {
            for zoom in ZOOMS {
                runs.extend([(texture, zoom, 1.0, false), (texture, zoom, 1.0, true)]);
            }
        }
        runs.extend([
            (RackTexture::Grain, 1.5, 2.0, false),
            (RackTexture::Grain, 0.75, 2.0, false),
            (RackTexture::Desk, 1.25, 2.0, false),
        ]);
        for (texture, zoom, ppp, flipped) in runs {
            let ctx = egui::Context::default();
            let mut rack = MasterRack {
                zoom,
                texture,
                ..Default::default()
            };
            if flipped {
                rack.flip();
            }
            for _ in 0..3 {
                frame_at(&ctx, &mut rack, ppp);
            }
            let out = frame_at(&ctx, &mut rack, ppp);
            let quads = textured(&out.shapes);
            let plate: (&str, &[&str]) = match texture {
                RackTexture::Desk => ("desk tile", &tiles),
                _ => ("rack_grain", &["rack_grain"]),
            };
            let lfo: (&str, &[&str]) = ("lfo face", &["rack_face_lfo"]);
            for (what, names) in [("knob", &knobs[..]), plate, ("wood", &woods[..]), lfo] {
                let run = format!("{what} {texture:?} zoom {zoom} ppp {ppp} flipped {flipped}");
                let mut asked = vec![];
                for name in names {
                    if let Some(part) = art::part(name) {
                        asked.extend(crate::app::part_texture_ids(&ctx, part.uri));
                    }
                }
                // the desk's tile: one texel per point times the zoom, whatever the density
                let density = if what == "desk tile" { 1.0 } else { ppp };
                let (mut checked, mut skipped) = (0, 0);
                for (id, rect, uv) in &quads {
                    let Some(&(_, size)) = asked.iter().find(|(i, _)| i == id) else {
                        continue;
                    };
                    let made = ctx.tex_manager().read().meta(*id).expect("a texture").size;
                    assert_eq!(made, size.map(|s| s as usize), "{run}");
                    let texels = uv.size() * vec2(size[0] as f32, size[1] as f32);
                    let pixels = rect.size() * density;
                    for axis in 0..2 {
                        // a plate bigger than the grain's art takes all of it, stretched
                        if what == "rack_grain" && uv.size()[axis] > 0.999 {
                            skipped += 1;
                            continue;
                        }
                        assert!(
                            (texels[axis] - pixels[axis]).abs() < 0.05,
                            "{run}: {texels:?} texels drawn over {pixels:?} pixels at {rect:?} \
                             ({id:?} of {asked:?})"
                        );
                        checked += 1;
                    }
                }
                eprintln!("{run}: {checked} sides checked, {skipped} skipped");
                // every part is drawn and every side checked, none skipped: the front's 63
                // knobs (MASTER IN's trim is a slider) and the machines' 4 pans, the back's 131
                // (its trims), the 13 plates with the rack's surface (the machines and
                // ORB-LFO2000 have their own on the front), ORB-LFO2000's face and the 2 wood
                // sides, two sides each
                let want = match what {
                    "knob" if flipped => 262,
                    "knob" => 134,
                    // the back's plates all have the rack's surface
                    "rack_grain" | "desk tile" if flipped => 36,
                    "wood" => 4,
                    "lfo face" if flipped => 0,
                    "lfo face" => 2,
                    _ => 26,
                };
                assert_eq!((checked, skipped), (want, 0), "{run}");
            }
        }
    }

    /// AC #2: the rack's text is drawn sharp at every zoom: each glyph's quad covers on the
    /// screen as many physical pixels as its bitmap in the font atlas has texels (at 1x as
    /// at any zoom).
    #[test]
    fn the_text_is_drawn_one_texel_per_pixel_at_every_zoom() {
        for (zoom, ppp) in ZOOMS.iter().map(|&z| (z, 1.0)).chain([(1.25, 2.0)]) {
            let ctx = egui::Context::default();
            let mut rack = MasterRack {
                zoom,
                ..Default::default()
            };
            for _ in 0..2 {
                frame_at(&ctx, &mut rack, ppp);
            }
            let out = frame_at(&ctx, &mut rack, ppp);
            let mut glyphs = 0;
            for t in texts(&out.shapes) {
                for row in &t.galley.rows {
                    let v = &row.visuals;
                    for quad in v.mesh.vertices[v.glyph_vertex_range.clone()].chunks(4) {
                        let pos: Vec<Pos2> = quad.iter().map(|v| v.pos).collect();
                        let uv: Vec<Pos2> = quad.iter().map(|v| v.uv).collect();
                        let pixels = Rect::from_points(&pos).size() * ppp;
                        let texels = Rect::from_points(&uv).size();
                        assert!(
                            (pixels - texels).abs().max_elem() < 0.02,
                            "zoom {zoom} ppp {ppp}: a glyph of {texels:?} texels drawn over \
                             {pixels:?} pixels"
                        );
                        glyphs += 1;
                    }
                }
            }
            assert!(glyphs > 500, "zoom {zoom}: {glyphs} glyphs");
        }
    }

    /// Where the widget `id` is on the screen: its center in its layer, through the zoom.
    fn widget_on_screen(ctx: &egui::Context, id: egui::Id) -> Pos2 {
        let r = ctx.read_response(id).expect("the widget is drawn");
        let c = r.rect.center();
        ctx.layer_transform_to_global(r.layer_id)
            .map_or(c, |t| t * c)
    }

    /// The front of the rack, drawn three times (the widgets' places are known).
    fn front_rack(zoom: f32) -> (egui::Context, MasterRack) {
        let ctx = egui::Context::default();
        let mut rack = MasterRack {
            zoom,
            ..Default::default()
        };
        rack.settings.active = true;
        for _ in 0..3 {
            step(&ctx, &mut rack, vec![]);
        }
        (ctx, rack)
    }

    /// AC #3: at every zoom a knob turns under the pointer, a screw turns, and an EQ graph
    /// point follows the pointer to where it is let go (the cables: see
    /// `cables_are_patched_by_dragging`).
    #[test]
    fn knobs_screws_and_eq_points_follow_the_pointer_at_every_zoom() {
        for zoom in ZOOMS {
            // an EQ point: band 1's handle, dragged right and down, ends under the pointer
            let (ctx, mut rack) = front_rack(zoom);
            let handle = egui::Id::unique(("eq_handle", 0usize, 1usize));
            let from = widget_on_screen(&ctx, handle);
            let to = from + vec2(30.0, 18.0);
            let before = rack.settings.banks[0].eq.bands[1];
            assert!(drag(&ctx, &mut rack, from, to), "zoom {zoom}: the EQ point");
            step(&ctx, &mut rack, vec![]);
            let after = rack.settings.banks[0].eq.bands[1];
            assert!(after.freq > before.freq && after.gain_db < before.gain_db);
            let at = widget_on_screen(&ctx, handle);
            assert!(
                (at - to).length() < 0.5,
                "zoom {zoom}: the point is at {at:?}, let go at {to:?}"
            );
            // a screw: the header's top left one, dragged down, loosens
            let screw_id = egui::Id::unique(("master_rack_screw", "MASTERING RACK", 0usize));
            let angle = |ctx: &egui::Context| {
                ctx.data(|d| d.get_temp::<ScrewTurn>(screw_id))
                    .expect("the screw is drawn")
                    .angle()
            };
            let a0 = angle(&ctx);
            let c = widget_on_screen(&ctx, screw_id);
            drag(&ctx, &mut rack, c, c + vec2(0.0, 30.0));
            assert_ne!(angle(&ctx), a0, "zoom {zoom}: the screw turns");
            // a knob: the knobs are the drag cells of the knob's size in the rack's layer
            let layer = ctx.read_response(handle).unwrap().layer_id;
            let cells: Vec<Rect> = ctx.viewport(|v| {
                v.prev_pass
                    .widgets
                    .get_layer(layer)
                    .filter(|w| w.rect.size() == CELL && w.sense.senses_drag())
                    .map(|w| w.rect)
                    .collect()
            });
            assert!(cells.len() > 20, "zoom {zoom}: {} knobs", cells.len());
            let to_screen = ctx.layer_transform_to_global(layer).unwrap_or_default();
            for cell in [cells[0], cells[cells.len() / 2], cells[cells.len() - 1]] {
                let c = to_screen * cell.center();
                let before = rack.settings;
                let turned = drag(&ctx, &mut rack, c, c + vec2(0.0, -40.0))
                    || drag(&ctx, &mut rack, c, c + vec2(0.0, 40.0));
                assert!(turned && rack.settings != before, "zoom {zoom}: a knob");
            }
        }
    }

    /// What `sharp_text` costs (task-209, review): frames of the rack at 1.25x, and the time
    /// of `sharp_text` within them. Run in release:
    /// `cargo test --release -p orb-ui --lib -- --ignored --nocapture sharp_text_cost`.
    #[test]
    #[ignore = "a measurement, not a check"]
    fn sharp_text_cost() {
        use std::time::{Duration, Instant};
        let zoom = 1.25;
        let ctx = egui::Context::default();
        let mut rack = MasterRack {
            zoom,
            ..Default::default()
        };
        for _ in 0..5 {
            frame_at(&ctx, &mut rack, 1.0);
        }
        const N: u32 = 200;
        let (mut total, mut sharp) = (Duration::ZERO, Duration::ZERO);
        for _ in 0..N {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)),
                ..Default::default()
            };
            let t0 = Instant::now();
            let mut out = ctx.run_ui(input, |ui| {
                // `zoomed_rack_ui`, with `sharp_text` timed
                let width = (WINDOW_W - 16.0) * zoom;
                let r = Rect::from_min_size(ui.cursor().min, vec2(width, SCREEN.y));
                ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
                    let size = rack.content_size;
                    let (rect, _) = ui.allocate_exact_size(size * zoom, Sense::hover());
                    let id = egui::Id::unique("master_rack_zoom");
                    let layer = egui::LayerId::new(ui.layer_id().order, id);
                    let ctx = ui.ctx().clone();
                    ctx.set_sublayer(ui.layer_id(), layer);
                    let t = egui::emath::TSTransform::new(rect.min.to_vec2(), zoom);
                    ctx.set_transform_layer(layer, t);
                    let mut inner = ui.new_child(
                        egui::UiBuilder::new()
                            .layer_id(layer)
                            .max_rect(Rect::from_min_size(Pos2::ZERO, vec2(size.x, 1e6))),
                    );
                    rack_ui(&mut inner, &mut rack);
                    let t1 = Instant::now();
                    zoom::sharp_text(&ctx, layer, zoom);
                    sharp += t1.elapsed();
                });
            });
            total += t0.elapsed();
            out.textures_delta.clear();
            crate::app::flush_part_textures(&ctx);
        }
        eprintln!(
            "zoom {zoom}: {:.3} ms a frame, sharp_text {:.3} ms of it",
            total.as_secs_f64() * 1e3 / f64::from(N),
            sharp.as_secs_f64() * 1e3 / f64::from(N)
        );
    }
}
