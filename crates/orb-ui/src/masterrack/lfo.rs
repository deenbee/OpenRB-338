//! The ORB-LFO2000 unit's front, at the top of the rack under the meters: two LFO sections
//! (title, ON, SYNC, a rate LED that follows the LFO's output, the waveform selector with its
//! display, then RATE, LEVEL, PHASE, SHUFFLE and LAG) with the LFO 2 to LFO 1 RATE cross knob
//! between them. The unit makes no sound: its outputs are CV jacks on the back (task-196).
//! RATE shows Hz, or with SYNC the tempo division. Every knob has a value tooltip; the
//! controls the cables modulate show their live value (`live.rs`).

use std::f32::consts::PI;

use eframe::egui::{self, Color32, Pos2, Sense, Shape, Stroke, Ui, pos2, vec2};
use orb_engine::master_rack::{
    CvOutput, CvSource, LFO_RATE_MAX_HZ, LFO_RATE_MIN_HZ, LFO_SHUFFLE_MAX, LfoSettings,
    SYNC_DIVISIONS, Waveform,
};

use super::lfo_skin as look;
use super::{
    CELL, KnobExtra, MasterRack, PLATE_GAP, Spec, knob_with, min_height_id, numbered, screw,
    screw_head, widget_id,
};

/// The unit's title (the front's and the screws').
pub(super) const TITLE: &str = "ORB-LFO2000  (DUAL LFO, CV ONLY)";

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

/// An LFO's section box. Gives what `add` gives and the box.
fn panel<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> (R, egui::Rect) {
    let under = ui.painter().add(Shape::Noop);
    let out = egui::Frame::new()
        .stroke(Stroke::new(1.0, Color32::TRANSPARENT))
        .corner_radius(10.0)
        .inner_margin(egui::Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            add(ui)
        });
    let r = out.response.rect;
    ui.painter().set(under, look::section(r));
    (out.inner, r)
}

/// The rate LED: it follows the LFO's output (`out`, -1 to 1): dark at the bottom of the
/// wave, bright at the top; dark when the LFO is off.
fn rate_led(ui: &mut Ui, out: f32, on: bool) {
    let (r, resp) = ui.allocate_exact_size(vec2(18.0, 20.0), Sense::hover());
    let level = led_level(out, on);
    look::lamp(ui.painter(), r.center(), RATE_RADIUS, level);
    resp.on_hover_text("Rate: follows the LFO's output");
}

/// The radius of the rate lamp's lit disc (a little more than a switch's).
const RATE_RADIUS: f32 = 4.1;

/// How lit the rate LED is (0 to 1) for the LFO's output `out`: 0 when the LFO is off.
fn led_level(out: f32, on: bool) -> f32 {
    if on {
        ((out + 1.0) / 2.0).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// The color the rate LED shows for the output `out`, as a pair with its radius (for the
/// tests).
#[cfg(test)]
pub(super) fn led_disc(out: f32, on: bool) -> (f32, Color32) {
    (RATE_RADIUS, look::lamp_color(led_level(out, on)))
}

/// The waveform display: two cycles of the wave, scaled by LEVEL and moved by PHASE, its name
/// in the corner and a dot at the right edge at the LFO's output right now.
fn wave_display(ui: &mut Ui, s: &LfoSettings, out: f32) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(112.0, 34.0), Sense::hover());
    let p = ui.painter();
    let area = look::display(p, r, wave_name(s.waveform));
    let mid = area.center().y;
    let amp = area.height() / 2.0 * s.level.clamp(0.0, 1.0);
    let phase0 = s.phase_deg / 360.0;
    let n = 96;
    let points: Vec<Pos2> = (0..=n)
        .map(|i| {
            let x = i as f32 / n as f32;
            let v = wave_at(s.waveform, phase0 + 2.0 * x);
            pos2(area.left() + x * area.width(), mid - v * amp)
        })
        .collect();
    look::trace(p, points, s.on);
    let shown = if s.on { out } else { 0.0 };
    let live_y = mid - shown * (area.height() / 2.0);
    let dot = pos2(area.right() + 7.0, live_y);
    p.circle_filled(dot, 3.4, Color32::from_black_alpha(160));
    p.circle_filled(dot, 2.6, look::dot_color(s.on));
    resp.on_hover_text(format!("Waveform: {}", wave_name(s.waveform)))
}

/// One LFO's section in ORB-LFO2000 `inst`. `n` is 1 or 2, `out` the LFO's output now. Returns
/// whether a control changed.
fn section(
    ui: &mut Ui,
    (inst, n): (usize, usize),
    s: &mut LfoSettings,
    out: f32,
) -> (bool, egui::Rect) {
    let mut changed = false;
    let name = format!("LFO {n}");
    let (_, rect) = panel(ui, |ui| {
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let text = egui::RichText::new(&name).size(11.0).strong();
                let r = ui.label(text.color(Color32::TRANSPARENT)).rect;
                look::lfo_name(ui.painter(), r, &name);
                let on_tip = format!("{name}: on or off (off outputs 0)");
                changed |= look::switch(ui, "ON", &mut s.on, &on_tip);
                changed |= look::switch(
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
                    if look::arrow(ui, true, "Previous waveform") {
                        next = (at + waves.len() - 1) % waves.len();
                    }
                    if look::arrow(ui, false, "Next waveform") {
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
                        lfo_look: true,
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
                        lfo_look: true,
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
                        lfo_look: true,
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
                        lfo_look: true,
                    },
                );
            });
        });
    });
    (changed, rect)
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
                lfo_look: true,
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
            lfo_look: true,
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
    let out = rack.meters.modules.lfo[inst].out;
    let s = &mut rack.settings.banks[inst].lfo;
    let title = numbered(TITLE, inst as u8);
    plate(ui, &title, inst, |ui| {
        let mut changed = false;
        let mut boxes = [egui::Rect::NOTHING; 2];
        let mut cross_y = 0.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let (c, r) = section(ui, (inst, 1), &mut s.lfo[0], out[0]);
            changed |= c;
            boxes[0] = r;
            ui.vertical(|ui| {
                ui.add_space(20.0);
                ui.allocate_ui(vec2(CELL.x, CELL.y), |ui| {
                    cross_y = ui.cursor().top() + super::KNOB_SIZE / 2.0 + 8.0;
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
                            lfo_look: true,
                        },
                    );
                });
            });
            let (c, r) = section(ui, (inst, 2), &mut s.lfo[1], out[1]);
            changed |= c;
            boxes[1] = r;
        });
        look::link(ui.painter(), boxes[0], boxes[1], cross_y);
        changed
    })
}

/// The unit's plate, laid out as the rack's `unit` lays one out, in its own look.
fn plate(ui: &mut Ui, title: &str, inst: usize, add: impl FnOnce(&mut Ui) -> bool) -> bool {
    let min_h = ui
        .data_mut(|d| d.remove_temp::<f32>(min_height_id()))
        .unwrap_or(0.0);
    let surface = ui.painter().add(Shape::Noop);
    let out = egui::Frame::new()
        .stroke(Stroke::new(1.0, Color32::TRANSPARENT))
        .corner_radius(3.0)
        .inner_margin(egui::Margin::symmetric(16, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height((min_h - 18.0).max(0.0));
            let row = ui.horizontal(|ui| {
                let text = egui::RichText::new(title).size(12.0).strong();
                ui.label(text.color(Color32::TRANSPARENT));
                let right = egui::Layout::right_to_left(egui::Align::Center);
                ui.with_layout(right, |_| {});
            });
            let number = if inst == 0 {
                String::new()
            } else {
                format!(" #{}", inst + 1)
            };
            let row = row.response.rect;
            let right = ui.max_rect().right();
            look::title(ui.painter(), row, right, &number);
            ui.add_space(2.0);
            add(ui)
        });
    let r = out.response.rect;
    ui.painter().set(surface, look::plate(ui, r));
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
    out.inner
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
