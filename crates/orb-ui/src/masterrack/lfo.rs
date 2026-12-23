//! The ORB-LFO2000 unit's front, at the top of the rack under the meters: two LFO sections
//! (title, ON, SYNC, a rate LED that follows the LFO's output, the waveform selector with its
//! display, then RATE, LEVEL, PHASE, SHUFFLE and LAG) with the LFO 2 to LFO 1 RATE cross knob
//! between them. The unit makes no sound: its outputs are CV jacks on the back (task-196).
//! RATE shows Hz, or with SYNC the tempo division. Every knob has a value tooltip; the
//! controls the cables modulate show their live value (`live.rs`).

use std::f32::consts::PI;

use eframe::egui::{
    self, Align2, Color32, FontId, Pos2, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2,
};
use orb_engine::master_rack::{
    CvOutput, CvSource, LFO_RATE_MAX_HZ, LFO_RATE_MIN_HZ, LFO_SHUFFLE_MAX, LfoSettings,
    SYNC_DIVISIONS, Waveform,
};

use super::{
    AMBER, CELL, CREAM, KnobExtra, LABEL, MasterRack, OFF_LED, PLATE_EDGE, PLATE_LIGHT, Spec, WELL,
    knob_with, led_switch_tip, live, numbered, unit, widget_id,
};

/// The unit's title (the front's and the screws').
pub(super) const TITLE: &str = "ORB-LFO2000  (DUAL LFO, CV ONLY)";

const PANEL: Color32 = Color32::from_rgb(0x1b, 0x1b, 0x1d);

/// The name of an output jack for tooltips: `LFO 1 OUT 2`, `LFO 2 INV 4`, `LFO 1+2 SUM`.
pub(super) fn cv_name(out: CvOutput) -> String {
    let i = out.index();
    if out == CvOutput::SUM {
        return "LFO 1+2 SUM".to_string();
    }
    let (lfo, j) = (i / 8 + 1, i % 8);
    if j < CvOutput::JACKS {
        format!("LFO {lfo} OUT {}", j + 1)
    } else {
        format!("LFO {lfo} INV {}", j - CvOutput::JACKS + 1)
    }
}

/// The name of an output jack of any instance: `LFO 1 OUT 2`, `ORB-LFO2000 #2 LFO 1 OUT 2`.
pub(super) fn source_name(from: CvSource) -> String {
    let jack = cv_name(from.out());
    match from.inst() {
        0 => jack,
        i => format!("ORB-LFO2000 #{} {jack}", i + 1),
    }
}

/// The name of a waveform on the display.
pub(super) fn wave_name(w: Waveform) -> &'static str {
    match w {
        Waveform::Sine => "SINE",
        Waveform::Triangle => "TRIANGLE",
        Waveform::SawUp => "SAW UP",
        Waveform::SawDown => "SAW DOWN",
        Waveform::Square => "SQUARE",
        Waveform::RandomStep => "RANDOM STEP",
        Waveform::RandomSmooth => "RANDOM SMOOTH",
    }
}

/// The random waveforms' picture: the values of four cycles (the engine draws its own).
const SAMPLE_RANDOM: [f32; 4] = [0.7, -0.5, 0.35, -0.9];

/// The waveform `w` at `phase` (in cycles, any number), -1 to 1, for the display.
fn wave_at(w: Waveform, phase: f32) -> f32 {
    let f = phase.rem_euclid(1.0);
    let cycle = phase.floor() as i32;
    let rnd = |c: i32| SAMPLE_RANDOM[c.rem_euclid(4) as usize];
    match w {
        Waveform::Sine => (f * 2.0 * PI).sin(),
        Waveform::Triangle => tri(f),
        Waveform::SawUp => 2.0 * f - 1.0,
        Waveform::SawDown => 1.0 - 2.0 * f,
        Waveform::Square => {
            if f < 0.5 {
                1.0
            } else {
                -1.0
            }
        }
        Waveform::RandomStep => rnd(cycle),
        Waveform::RandomSmooth => {
            let (a, b) = (rnd(cycle - 1), rnd(cycle));
            a + (b - a) * (1.0 - (PI * f).cos()) / 2.0
        }
    }
}

/// The triangle: 0 at phase 0, rising to 1 at a quarter, to -1 at three quarters.
fn tri(f: f32) -> f32 {
    if f < 0.25 {
        4.0 * f
    } else if f < 0.75 {
        2.0 - 4.0 * f
    } else {
        4.0 * f - 4.0
    }
}

/// The free RATE as text: Hz.
fn fmt_rate(v: f32) -> String {
    if v < 10.0 {
        format!("{v:.2} Hz")
    } else {
        format!("{v:.1} Hz")
    }
}

/// The synced RATE as text: the division at the (rounded) index.
fn fmt_division(v: f32) -> String {
    let i = (v.round().max(0.0) as usize).min(SYNC_DIVISIONS.len() - 1);
    SYNC_DIVISIONS[i].label.to_string()
}

fn fmt_pct(v: f32) -> String {
    format!("{:.0} %", v * 100.0)
}

fn fmt_deg(v: f32) -> String {
    format!("{v:.0} deg")
}

/// The cross knob's text: `0%`, `+25%`, `-100%`.
fn fmt_cross(v: f32) -> String {
    let p = (v * 100.0).round();
    if p == 0.0 {
        "0%".to_string()
    } else {
        format!("{p:+.0}%")
    }
}

/// A black panel set into the plate.
fn panel<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1.0, Color32::from_black_alpha(200)))
        .corner_radius(10.0)
        .inner_margin(egui::Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            add(ui)
        })
        .inner
}

/// The rate LED: it follows the LFO's output (`out`, -1 to 1): dark at the bottom of the
/// wave, bright at the top; dark when the LFO is off.
fn rate_led(ui: &mut Ui, out: f32, on: bool) {
    let (r, resp) = ui.allocate_exact_size(vec2(18.0, 20.0), Sense::hover());
    let level = led_level(out, on);
    let p = ui.painter();
    let c = r.center();
    if level > 0.05 {
        p.circle_filled(c, 7.5, AMBER.gamma_multiply(0.30 * level));
    }
    p.circle_filled(c, 4.5, Color32::from_black_alpha(160));
    p.circle_filled(c, LED_RADIUS, led_color(level));
    resp.on_hover_text("Rate: follows the LFO's output");
}

/// The radius of the rate LED's lit disc.
const LED_RADIUS: f32 = 3.5;

/// How lit the rate LED is (0 to 1) for the LFO's output `out`: 0 when the LFO is off.
fn led_level(out: f32, on: bool) -> f32 {
    if on {
        ((out + 1.0) / 2.0).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// The rate LED's color at `level`.
fn led_color(level: f32) -> Color32 {
    OFF_LED.lerp_to_gamma(AMBER, level)
}

/// The color the rate LED shows for the output `out`, as a pair with its radius (for the
/// tests).
#[cfg(test)]
pub(super) fn led_disc(out: f32, on: bool) -> (f32, Color32) {
    (LED_RADIUS, led_color(led_level(out, on)))
}

/// A small triangle button (`up`: pointing up). Returns whether it was clicked.
fn arrow_button(ui: &mut Ui, up: bool, tip: &str) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(20.0, 16.0), Sense::click());
    let p = ui.painter();
    p.rect_filled(
        r,
        3.0,
        if resp.hovered() {
            PLATE_LIGHT
        } else {
            Color32::from_rgb(0x26, 0x28, 0x2c)
        },
    );
    p.rect_stroke(r, 3.0, Stroke::new(1.0, PLATE_EDGE), StrokeKind::Inside);
    let c = r.center();
    let s = if up { -1.0 } else { 1.0 };
    p.add(Shape::convex_polygon(
        vec![
            c + vec2(0.0, 3.0 * s),
            c + vec2(-4.5, -2.5 * s),
            c + vec2(4.5, -2.5 * s),
        ],
        CREAM,
        Stroke::NONE,
    ));
    let clicked = resp.clicked();
    resp.on_hover_text(tip);
    clicked
}

/// The waveform display: two cycles of the wave, scaled by LEVEL and moved by PHASE, its name
/// in the corner and a dot at the right edge at the LFO's output right now.
fn wave_display(ui: &mut Ui, s: &LfoSettings, out: f32) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(112.0, 34.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, 4.0, WELL);
    p.rect_stroke(r, 4.0, Stroke::new(1.0, PLATE_EDGE), StrokeKind::Inside);
    let mid = r.center().y;
    p.line_segment(
        [pos2(r.left() + 3.0, mid), pos2(r.right() - 3.0, mid)],
        Stroke::new(1.0, Color32::from_white_alpha(18)),
    );
    let (left, right) = (r.left() + 4.0, r.right() - 12.0);
    let amp = (r.height() / 2.0 - 4.0) * s.level.clamp(0.0, 1.0);
    let phase0 = s.phase_deg / 360.0;
    let n = 96;
    let points: Vec<Pos2> = (0..=n)
        .map(|i| {
            let x = i as f32 / n as f32;
            let v = wave_at(s.waveform, phase0 + 2.0 * x);
            pos2(left + x * (right - left), mid - v * amp)
        })
        .collect();
    let color = if s.on {
        AMBER
    } else {
        LABEL.gamma_multiply(0.6)
    };
    p.add(Shape::line(points, Stroke::new(1.5, color)));
    p.text(
        r.left_top() + vec2(4.0, 1.0),
        Align2::LEFT_TOP,
        wave_name(s.waveform),
        FontId::proportional(7.5),
        LABEL,
    );
    let shown = if s.on { out } else { 0.0 };
    let live_y = mid - shown * (r.height() / 2.0 - 4.0);
    let dot = pos2(r.right() - 6.0, live_y);
    p.circle_filled(dot, 2.6, live::RING);
    resp.on_hover_text(format!("Waveform: {}", wave_name(s.waveform)))
}

/// One LFO's section in ORB-LFO2000 `inst`. `n` is 1 or 2, `out` the LFO's output now. Returns
/// whether a control changed.
fn section(ui: &mut Ui, inst: usize, n: usize, s: &mut LfoSettings, out: f32) -> bool {
    let mut changed = false;
    let name = format!("LFO {n}");
    panel(ui, |ui| {
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(egui::RichText::new(&name).size(11.0).strong().color(CREAM));
                let on_tip = format!("{name}: on or off (off outputs 0)");
                changed |= led_switch_tip(ui, "ON", &mut s.on, &on_tip);
                changed |= led_switch_tip(
                    ui,
                    "SYNC",
                    &mut s.sync,
                    concat!(
                        "RATE follows the song's tempo and position: it picks a division ",
                        "(4 bars to 1/32, dotted and triplet) instead of Hz",
                    ),
                );
                rate_led(ui, out, s.on);
                ui.add_space(4.0);
                // the selector: up and down, and the display (the wheel over it changes too)
                let waves = Waveform::ALL;
                let at = waves.iter().position(|w| *w == s.waveform).unwrap_or(0);
                let mut next = at;
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    if arrow_button(ui, true, "Previous waveform") {
                        next = (at + waves.len() - 1) % waves.len();
                    }
                    if arrow_button(ui, false, "Next waveform") {
                        next = (at + 1) % waves.len();
                    }
                });
                let resp = wave_display(ui, s, out);
                if resp.hovered() {
                    let wheel = ui.input(|i| i.smooth_scroll_delta.y);
                    if wheel > 0.0 {
                        next = (at + waves.len() - 1) % waves.len();
                    } else if wheel < 0.0 {
                        next = (at + 1) % waves.len();
                    }
                    if wheel != 0.0 {
                        ui.input_mut(|i| i.smooth_scroll_delta = egui::Vec2::ZERO);
                    }
                }
                if next != at {
                    s.waveform = waves[next];
                    changed = true;
                }
            });
            ui.add_space(2.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                changed |= rate_knob(ui, inst, n, s);
                let spec = Spec::lin("LEVEL", 0.0, 1.0, 1.0, fmt_pct);
                let tip = format!("{name} Level");
                changed |= knob_with(
                    ui,
                    &spec,
                    &mut s.level,
                    None,
                    false,
                    &KnobExtra {
                        tip: Some(&tip),
                        key: None,
                    },
                );
                let spec = Spec::lin("PHASE", 0.0, 360.0, 0.0, fmt_deg);
                let tip = format!("{name} Phase");
                changed |= knob_with(
                    ui,
                    &spec,
                    &mut s.phase_deg,
                    None,
                    false,
                    &KnobExtra {
                        tip: Some(&tip),
                        key: None,
                    },
                );
                let spec = Spec::lin("SHUFFLE", 0.0, LFO_SHUFFLE_MAX, 0.0, fmt_pct);
                let tip = format!("{name} Shuffle");
                changed |= knob_with(
                    ui,
                    &spec,
                    &mut s.shuffle,
                    None,
                    false,
                    &KnobExtra {
                        tip: Some(&tip),
                        key: None,
                    },
                );
                let spec = Spec::lin("LAG", 0.0, 1.0, 0.0, fmt_pct);
                let tip = format!("{name} Lag");
                changed |= knob_with(
                    ui,
                    &spec,
                    &mut s.lag,
                    None,
                    false,
                    &KnobExtra {
                        tip: Some(&tip),
                        key: None,
                    },
                );
            });
        });
    });
    changed
}

/// The RATE knob of LFO `n`: Hz (logarithmic), or with SYNC the tempo division, which steps.
fn rate_knob(ui: &mut Ui, inst: usize, n: usize, s: &mut LfoSettings) -> bool {
    let tip = format!("LFO {n} Rate");
    if !s.sync {
        let spec = Spec::log("RATE", LFO_RATE_MIN_HZ, LFO_RATE_MAX_HZ, 1.0, fmt_rate);
        return knob_with(
            ui,
            &spec,
            &mut s.rate_hz,
            None,
            false,
            &KnobExtra {
                tip: Some(&tip),
                key: None,
            },
        );
    }
    // the division is a whole number: the knob keeps its fractional turn between frames
    let last = (SYNC_DIVISIONS.len() - 1) as f32;
    let id = widget_id(ui, ("master_rack_lfo_division", inst, n));
    let mut d = ui
        .data(|d| d.get_temp::<f32>(id))
        .filter(|v| v.round() as u8 == s.division)
        .unwrap_or(f32::from(s.division));
    let spec = Spec::lin(
        "RATE",
        0.0,
        last,
        f32::from(orb_engine::master_rack::SYNC_QUARTER),
        fmt_division,
    );
    let key = if inst == 0 {
        format!("lfo.lfo{n}.division")
    } else {
        format!("lfo#{}.lfo{n}.division", inst + 1)
    };
    let changed = knob_with(
        ui,
        &spec,
        &mut d,
        None,
        false,
        &KnobExtra {
            tip: Some(&tip),
            key: Some(&key),
        },
    );
    if changed {
        s.division = d.round().clamp(0.0, last) as u8;
    }
    ui.data_mut(|data| data.insert_temp(id, d));
    changed
}

/// The front of ORB-LFO2000 `inst`.
pub(super) fn lfo_unit(ui: &mut Ui, rack: &mut MasterRack, inst: usize) -> bool {
    let mut changed = false;
    let out = rack.meters.modules.lfo[inst].out;
    let s = &mut rack.settings.banks[inst].lfo;
    changed |= unit(ui, &numbered(TITLE, inst as u8), None, |ui| {
        let mut changed = false;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            changed |= section(ui, inst, 1, &mut s.lfo[0], out[0]);
            ui.vertical(|ui| {
                ui.add_space(20.0);
                ui.allocate_ui(vec2(CELL.x, CELL.y), |ui| {
                    let spec = Spec::lin("2>1 RATE", -1.0, 1.0, 0.0, fmt_cross);
                    changed |= knob_with(
                        ui,
                        &spec,
                        &mut s.cross,
                        None,
                        false,
                        &KnobExtra {
                            tip: Some("LFO2 to LFO1 Rate"),
                            key: None,
                        },
                    );
                });
            });
            changed |= section(ui, inst, 2, &mut s.lfo[1], out[1]);
        });
        changed
    });
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_output_jacks_have_names() {
        assert_eq!(cv_name(CvOutput::normal(0, 1)), "LFO 1 OUT 2");
        assert_eq!(cv_name(CvOutput::inverted(1, 3)), "LFO 2 INV 4");
        assert_eq!(cv_name(CvOutput::SUM), "LFO 1+2 SUM");
        let names: std::collections::HashSet<_> = CvOutput::all().map(cv_name).collect();
        assert_eq!(names.len(), CvOutput::COUNT);
    }

    #[test]
    fn the_texts_read_well() {
        assert_eq!(fmt_cross(0.0), "0%");
        assert_eq!(fmt_cross(0.004), "0%");
        assert_eq!(fmt_cross(0.25), "+25%");
        assert_eq!(fmt_cross(-1.0), "-100%");
        assert_eq!(fmt_rate(0.5), "0.50 Hz");
        assert_eq!(fmt_rate(30.0), "30.0 Hz");
        assert_eq!(fmt_division(13.0), "1/4");
        assert_eq!(fmt_division(13.4), "1/4");
        assert_eq!(fmt_division(99.0), "1/32 T");
        assert_eq!(fmt_division(-3.0), "4 BARS.");
    }

    #[test]
    fn the_display_waves_stay_in_range_and_start_like_the_engines() {
        for w in Waveform::ALL {
            for i in 0..200 {
                let v = wave_at(w, i as f32 / 50.0 - 1.0);
                assert!((-1.0..=1.0).contains(&v), "{w:?} {v}");
            }
        }
        assert_eq!(wave_at(Waveform::Sine, 0.0), 0.0);
        assert_eq!(wave_at(Waveform::Triangle, 0.0), 0.0);
        assert!((wave_at(Waveform::Triangle, 0.25) - 1.0).abs() < 1e-6);
        assert!((wave_at(Waveform::Triangle, 0.75) + 1.0).abs() < 1e-6);
        assert_eq!(wave_at(Waveform::SawUp, 0.0), -1.0);
        assert_eq!(wave_at(Waveform::SawDown, 0.0), 1.0);
        assert_eq!(wave_at(Waveform::Square, 0.1), 1.0);
        assert_eq!(wave_at(Waveform::Square, 0.6), -1.0);
    }
}
