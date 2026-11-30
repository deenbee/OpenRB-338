//! The Master Rack window: a 19" mastering console for the post-master processing of
//! `orb_engine::master_rack`.
//!
//! The faceplate follows the look of the classic mastering consoles: dark brushed plates with
//! screws, round knobs (the TB-303 knob art of the panel), a live EQ curve with draggable band
//! handles, LED meters, and the wood cheeks of the main panel at both sides in the wood the
//! user chose in the settings. While the rack is in bypass the classic ReBirth sound is
//! untouched (see `docs/master_rack.md`).

use std::time::Duration;

use eframe::egui::{
    self, Align2, Color32, FontId, Margin, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind,
    Ui, Vec2, pos2, vec2,
};
use orb_engine::master_rack::{
    EQ_BANDS, EqTarget, MasterRackMeters, MasterRackSettings, band_response_db, response_db,
};

use crate::app::{paint_part, paint_part_rotated};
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

#[derive(Clone, Debug)]
pub struct MasterRack {
    pub open: bool,
    pub bypass: bool,
    pub settings: MasterRackSettings,
    pub selected_preset: usize,
    pub user_presets: Vec<(String, MasterRackSettings)>,
    pub new_preset_name: String,
    pub meters: MasterRackMeters,
    /// The EQ band the band panel shows.
    pub eq_band: usize,
    /// What the window asks the app for (the Load and Save buttons).
    pub request: Option<FileRequest>,
    /// Whether the window is drawn on the desk texture (the setting `rack_texture`).
    pub texture: bool,
    /// The peak holds of the output meters (dB): left, right.
    hold: [f32; 2],
}

impl Default for MasterRack {
    fn default() -> Self {
        Self {
            open: false,
            bypass: true, // Always start in BYPASS for all songs!
            settings: MasterRackSettings::default(),
            selected_preset: CUSTOM,
            user_presets: Vec::new(),
            new_preset_name: String::new(),
            meters: MasterRackMeters::default(),
            eq_band: 1,
            request: None,
            texture: true,
            hold: [-90.0; 2],
        }
    }
}

/// `selected_preset` of settings that are no preset's.
const CUSTOM: usize = usize::MAX;

impl MasterRack {
    /// Makes `settings` the rack's (a preset, a `.rbr` file): `settings.active` says on or bypass.
    pub fn apply(&mut self, settings: MasterRackSettings) {
        self.settings = settings;
        self.bypass = !settings.active;
        self.selected_preset = CUSTOM;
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

/// A round knob: the panel's TB-303 knob art with a turning pointer. Drag up or down to turn
/// (Shift: fine), the wheel turns it too, a double click sets the default. `text` replaces the
/// value text (the AUTO of the release); a knob that is `locked` does not turn. Returns whether
/// the value changed.
fn knob(ui: &mut Ui, spec: &Spec, value: &mut f32, text: Option<&str>, locked: bool) -> bool {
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
        if resp.double_clicked() {
            t = spec.to_t(spec.default);
        }
        t = t.clamp(0.0, 1.0);
        if t != spec.to_t(before) {
            *value = spec.value_at(t);
        }
    }
    let center = pos2(cell.center().x, cell.top() + KNOB_SIZE / 2.0 + 8.0);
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
    let knob_rect = Rect::from_center_size(center, Vec2::splat(KNOB_SIZE));
    let design_name = if art::part("knob_303_body").is_some() {
        "knob_303"
    } else {
        "knob_22"
    };
    let design = art::knob_design(design_name);
    paint_part(ui, &format!("{}_body", design.name), knob_rect);
    let angle = behavior::knob_angle((t * behavior::KNOB_MAX as f32).round() as i32);
    paint_part_rotated(
        ui,
        &format!("{}_pointer", design.name),
        knob_rect,
        Some((
            angle.to_radians(),
            vec2(design.cx / design.w, design.cy / design.h),
        )),
    );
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
    if !locked {
        resp.on_hover_text("Drag or wheel: turn. Shift: fine. Double click: reset.");
    }
    *value != before
}

/// A switch with an LED. Returns whether it was clicked.
fn led_switch(ui: &mut Ui, label: &str, on: &mut bool) -> bool {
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
    clicked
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

fn screw(painter: &egui::Painter, c: Pos2) {
    painter.circle_filled(c, 4.0, Color32::from_rgb(0x58, 0x5b, 0x61));
    painter.circle_stroke(
        c,
        4.0,
        Stroke::new(1.0, Color32::from_rgb(0x1a, 0x1b, 0x1d)),
    );
    painter.line_segment(
        [c + vec2(-2.5, 1.5), c + vec2(2.5, -1.5)],
        Stroke::new(1.2, Color32::from_rgb(0x20, 0x21, 0x24)),
    );
}

/// One rack unit: a plate with screws, the unit's name and, when it has one, its on/off switch.
/// `add` draws the unit's controls and says whether one changed; the result is whether the
/// switch or a control changed.
fn unit(
    ui: &mut Ui,
    title: &str,
    on: Option<&mut bool>,
    add: impl FnOnce(&mut Ui) -> bool,
) -> bool {
    let mut changed = false;
    let out = egui::Frame::new()
        .fill(PLATE)
        .stroke(Stroke::new(1.0, PLATE_EDGE))
        .corner_radius(3.0)
        .inner_margin(Margin::symmetric(16, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(title).size(12.0).strong().color(AMBER));
                if let Some(on) = on {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if led_switch(ui, "ACTIVE", on) {
                            changed = true;
                        }
                    });
                }
            });
            ui.add_space(2.0);
            add(ui)
        });
    changed |= out.inner;
    let r = out.response.rect;
    let painter = ui.painter();
    painter.line_segment(
        [
            r.left_top() + vec2(3.0, 1.0),
            r.right_top() + vec2(-3.0, 1.0),
        ],
        Stroke::new(1.0, PLATE_LIGHT),
    );
    for c in [
        r.left_top() + vec2(8.0, 8.0),
        r.right_top() + vec2(-8.0, 8.0),
        r.left_bottom() + vec2(8.0, -8.0),
        r.right_bottom() + vec2(-8.0, -8.0),
    ] {
        screw(painter, c);
    }
    ui.add_space(6.0);
    changed
}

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

/// The response curve with a draggable handle per band. Returns whether a setting changed.
fn eq_graph(ui: &mut Ui, rack: &mut MasterRack, width: f32) -> bool {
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
    let s = rack.settings;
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
    let sel = rack.eq_band.min(EQ_BANDS - 1);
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
        let b = rack.settings.eq.bands[i];
        let pos = pos2(
            freq_to_x(rect, b.freq),
            db_to_y(rect, b.gain_db.clamp(-GRAPH_DB, GRAPH_DB)),
        );
        let hit = Rect::from_center_size(pos, Vec2::splat(18.0));
        let resp = ui.interact(
            hit,
            egui::Id::unique(("eq_handle", i)),
            Sense::click_and_drag(),
        );
        if resp.clicked() || resp.drag_started() {
            rack.eq_band = i;
        }
        if resp.dragged()
            && let Some(p) = resp.interact_pointer_pos()
        {
            let band = &mut rack.settings.eq.bands[i];
            band.freq = x_to_freq(rect, p.x).clamp(F_MIN, F_MAX);
            let db = GRAPH_DB - (p.y - rect.top()) / rect.height() * 2.0 * GRAPH_DB;
            band.gain_db = ((db * 10.0).round() / 10.0).clamp(-12.0, 12.0);
            band.enabled = true;
            changed = true;
        }
        if resp.double_clicked() {
            rack.settings.eq.bands[i].gain_db = 0.0;
            changed = true;
        }
        let color = if b.enabled { BAND_COLORS[i] } else { OFF_LED };
        let radius = if i == rack.eq_band { 7.0 } else { 5.5 };
        painter.circle_filled(pos, radius, color);
        painter.circle_stroke(
            pos,
            radius,
            Stroke::new(if i == rack.eq_band { 2.0 } else { 1.0 }, Color32::BLACK),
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
fn band_panel(ui: &mut Ui, rack: &mut MasterRack) -> bool {
    let mut changed = false;
    let i = rack.eq_band.min(EQ_BANDS - 1);
    let b = &mut rack.settings.eq.bands[i];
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
            &Spec::log("FREQ", F_MIN, F_MAX, 1000.0, fmt_hz),
            &mut b.freq,
            None,
            false,
        );
        changed |= knob(
            ui,
            &Spec::log("Q", 0.3, 10.0, 1.0, |v| format!("{v:.2}")),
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
fn band_strip(ui: &mut Ui, rack: &mut MasterRack, width: f32) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let w = (width - 4.0 * (EQ_BANDS - 1) as f32) / EQ_BANDS as f32;
        for (i, color) in BAND_COLORS.iter().copied().enumerate().take(EQ_BANDS) {
            let (rect, resp) = ui.allocate_exact_size(vec2(w, 22.0), Sense::click());
            let b = rack.settings.eq.bands[i];
            let painter = ui.painter();
            let sel = i == rack.eq_band;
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
                rack.eq_band = i;
            }
        }
    });
}

// ---- the window ---------------------------------------------------------------------------

/// Shows the window. Returns whether a setting changed (the app sends the rack to the player).
pub fn show(ctx: &egui::Context, rack: &mut MasterRack) -> bool {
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
    egui::Window::new("OpenRB-F38  Master Rack")
        .open(&mut open)
        .default_size([960.0, 780.0])
        .min_size([760.0, 420.0])
        .resizable(true)
        .show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    changed |= rack_ui(ui, rack);
                });
        });
    rack.open = open;
    if rack.open {
        // the meters move while the rack is on
        ctx.request_repaint_after(Duration::from_millis(33));
    }
    changed
}

fn rack_ui(ui: &mut Ui, rack: &mut MasterRack) -> bool {
    let mut changed = false;
    let (left, right) = art::wood_part_names();
    // the desk surface goes under the units: its place is reserved now, filled once the
    // frame's size is known
    let surface = ui.painter().add(Shape::Noop);
    let frame = egui::Frame::new()
        .fill(if rack.texture {
            Color32::TRANSPARENT
        } else {
            BG
        })
        .inner_margin(Margin {
            left: WOOD_W as i8 + 10,
            right: WOOD_W as i8 + 10,
            top: 10,
            bottom: 10,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            changed |= header_unit(ui, rack);
            changed |= meters_unit(ui, rack);
            changed |= input_unit(ui, rack);
            changed |= eq_unit(ui, rack);
            changed |= saturation_unit(ui, rack);
            changed |= compressor_unit(ui, rack);
            changed |= limiter_unit(ui, rack);
        });
    let r = frame.response.rect;
    if rack.texture {
        // the desk's tone and pattern (Options), between the cheeks
        let inner = Rect::from_min_max(
            pos2(r.min.x + WOOD_W, r.min.y),
            pos2(r.max.x - WOOD_W, r.max.y),
        );
        ui.painter()
            .set(surface, crate::backdrop::surface_shape(ui, inner));
    }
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
            ui.add_space(10.0);
            // the window's look only: no player change (the app saves it as `rack_texture`)
            led_switch(ui, "TEXTURE", &mut rack.texture);
            ui.add_space(10.0);
            ui.label(RichText::new("PRESET").size(10.0).color(LABEL));
            let current = if rack.selected_preset < presets.len() {
                presets[rack.selected_preset].name.to_string()
            } else if let Some((name, _)) = rack
                .selected_preset
                .checked_sub(presets.len())
                .and_then(|i| rack.user_presets.get(i))
            {
                name.clone()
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
                            rack.settings = p.settings;
                            rack.bypass = !p.settings.active;
                            rack.selected_preset = i;
                            changed = true;
                        }
                    }
                    if !rack.user_presets.is_empty() {
                        ui.separator();
                    }
                    for (k, (name, s)) in rack.user_presets.iter().enumerate() {
                        let i = presets.len() + k;
                        if ui
                            .selectable_label(rack.selected_preset == i, name)
                            .clicked()
                        {
                            rack.settings = *s;
                            rack.settings.active = true;
                            rack.bypass = false;
                            rack.selected_preset = i;
                            changed = true;
                        }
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
                rack.user_presets.push((name, rack.settings));
                rack.selected_preset = presets.len() + rack.user_presets.len() - 1;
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
                "On: saving the song also saves its rack as NAME.rbr beside it, and opening the \
                 song loads it. In bypass no file is written and the sound is classic ReBirth.",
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
    changed |= unit(ui, "METERS", None, |ui| {
        let changed = false;
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                led_bar(ui, "IN L", to_db(m.input_peak_l), -60.0, 0.0, false, None);
                ui.add_space(3.0);
                led_bar(ui, "IN R", to_db(m.input_peak_r), -60.0, 0.0, false, None);
                ui.add_space(3.0);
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

fn input_unit(ui: &mut Ui, rack: &mut MasterRack) -> bool {
    let mut changed = false;
    let s = &mut rack.settings;
    changed |= unit(ui, "INPUT  /  SUB CLEAN  /  STEREO", None, |ui| {
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let spec = Spec::lin("TRIM", -12.0, 12.0, 0.0, fmt_db);
            changed |= knob(ui, &spec, &mut s.input_trim_db, None, false);
            ui.vertical(|ui| {
                ui.add_space(8.0);
                changed |= led_switch(ui, "SUB CLEAN", &mut s.sub_clean.enabled);
            });
            let spec = Spec::lin("CUTOFF", 20.0, 40.0, 25.0, fmt_hz);
            changed |= knob(
                ui,
                &spec,
                &mut s.sub_clean.cutoff_hz,
                None,
                !s.sub_clean.enabled,
            );
            ui.add_space(24.0);
            ui.vertical(|ui| {
                ui.add_space(8.0);
                changed |= led_switch(ui, "STEREO", &mut s.stereo.enabled);
                ui.add_space(4.0);
                changed |= led_switch(ui, "BASS MONO", &mut s.stereo.bass_mono_enabled);
            });
            let spec = Spec::lin("BASS MONO", 60.0, 200.0, 100.0, fmt_hz);
            let locked = !s.stereo.enabled || !s.stereo.bass_mono_enabled;
            changed |= knob(ui, &spec, &mut s.stereo.bass_mono_freq, None, locked);
            let spec = Spec::lin("WIDTH", 0.0, 2.0, 1.0, |v| format!("{:.0} %", v * 100.0));
            changed |= knob(ui, &spec, &mut s.stereo.width, None, !s.stereo.enabled);
        });
        changed
    });
    changed
}

fn eq_unit(ui: &mut Ui, rack: &mut MasterRack) -> bool {
    let mut changed = false;
    let mut enabled = rack.settings.eq.enabled;
    changed |= unit(
        ui,
        "PARAMETRIC EQ  (6 BANDS, STEREO / MID / SIDE)",
        Some(&mut enabled),
        |ui| {
            let mut changed = false;
            let side_w = 3.0 * CELL.x + 8.0;
            let graph_w = (ui.available_width() - side_w - 24.0).max(320.0);
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    changed |= eq_graph(ui, rack, graph_w);
                    ui.add_space(4.0);
                    band_strip(ui, rack, graph_w);
                });
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    changed |= band_panel(ui, rack);
                });
            });
            ui.add_space(4.0);
            let eq = &mut rack.settings.eq;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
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
    rack.settings.eq.enabled = enabled;
    changed
}

fn saturation_unit(ui: &mut Ui, rack: &mut MasterRack) -> bool {
    let mut changed = false;
    let sat = &mut rack.settings.saturation;
    let mut enabled = sat.enabled;
    changed |= unit(
        ui,
        "TAPE / TRANSFORMER SATURATION",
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

fn compressor_unit(ui: &mut Ui, rack: &mut MasterRack) -> bool {
    let mut changed = false;
    let c = &mut rack.settings.compressor;
    let mut enabled = c.enabled;
    changed |= unit(ui, "VCA BUS COMPRESSOR", Some(&mut enabled), |ui| {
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
            let spec = Spec::log("SC HPF", 20.0, 300.0, 90.0, fmt_hz);
            changed |= knob(ui, &spec, &mut c.sidechain_hz, None, !c.sidechain_hpf);
        });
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

fn limiter_unit(ui: &mut Ui, rack: &mut MasterRack) -> bool {
    let mut changed = false;
    let l = &mut rack.settings.limiter;
    let mut enabled = l.enabled;
    changed |= unit(
        ui,
        "LOOKAHEAD LIMITER / MAXIMIZER",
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
                ui.add_space(20.0);
                ui.vertical(|ui| {
                    ui.add_space(10.0);
                    changed |= led_switch(ui, "TRUE PEAK", &mut l.true_peak);
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(concat!(
                            "Adds 1.5 ms of latency; the peaks between samples stay under the ",
                            "ceiling."
                        ))
                        .size(9.5)
                        .color(LABEL),
                    );
                });
            });
            changed
        },
    );
    l.enabled = enabled;
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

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
            // every factory preset survives the .rbr round trip
            assert_eq!(
                crate::rack_file::from_text(&crate::rack_file::to_text(&s)).unwrap(),
                s
            );
        }
        let names: Vec<_> = presets.iter().map(|p| p.name).collect();
        let mut sorted = names.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), names.len(), "preset names are unique");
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
}
