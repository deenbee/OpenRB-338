//! The ORB-Rotary unit's front, on the rack's own plate (and its TEXTURE). The top row: a
//! wide window onto the spinning horn and drum (seen from above, with the two microphones),
//! then the SLOW TRIM, the SLOW / FAST lever, the FAST TRIM, the red STOP button and AUTO (the
//! automatic switch: OFF, or every 5 to 30 s, a random second early or late).
//! The bottom row: two black panels, the preamp and the crossover (DRIVE, CRUNCH / SMOOTH,
//! X-OVER FREQ, ACCEL TRIM) and the microphones and the output (DOPPLER, BLEND drum to horn,
//! MIC DIST, DRY / WET, VOLUME).

use std::f32::consts::TAU;

use eframe::egui::{
    self, Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2,
};
use orb_engine::master_rack::{AUTO_MAX_S, AUTO_MIN_S, RotorSpeed, trim_factor};

use super::{
    CELL, CREAM, LABEL, MasterRack, PLATE_EDGE, Spec, choice, fmt_db, fmt_hz, knob, numbered, unit,
};

/// The unit's title (the front's and the screws').
pub(super) const TITLE: &str = "ORB-Rotary  (ROTARY SPEAKER)";

const PANEL: Color32 = Color32::from_rgb(0x1b, 0x1b, 0x1d);
const STOP_RED: Color32 = Color32::from_rgb(0xd8, 0x26, 0x20);

/// A black control panel set into the plate.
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

/// The window onto the rotors, seen from above and lying on its side: the horn (its bell and
/// the dummy bell behind) at the left, the drum with its scoop at the right, the two
/// microphones between them. `horn` and `drum` are the turns (0 to 1) from the meters.
fn rotor_window(ui: &mut Ui, horn: f32, drum: f32, on: bool, mic_distance: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(200.0, CELL.y - 4.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, 8.0, Color32::from_rgb(0x12, 0x0c, 0x08));
    p.rect_stroke(r, 8.0, Stroke::new(1.0, PLATE_EDGE), StrokeKind::Inside);
    let dim = |c: Color32| if on { c } else { c.gamma_multiply(0.5) };
    let metal = dim(Color32::from_rgb(0xb8, 0xb4, 0xa8));
    // the horn
    let hc = pos2(r.left() + 46.0, r.center().y);
    p.circle_stroke(hc, 30.0, Stroke::new(1.0, Color32::from_white_alpha(18)));
    let a = horn * TAU;
    let dir = egui::Vec2::angled(a);
    let side = vec2(-dir.y, dir.x);
    for (len, bell) in [(28.0f32, true), (-24.0, false)] {
        let tip = hc + dir * len;
        let half = if bell { 9.0 } else { 6.0 };
        p.add(Shape::convex_polygon(
            vec![
                hc + side * 2.5,
                tip + side * half,
                tip - side * half,
                hc - side * 2.5,
            ],
            if bell {
                metal
            } else {
                metal.gamma_multiply(0.6)
            },
            Stroke::new(1.0, Color32::from_black_alpha(160)),
        ));
    }
    p.circle_filled(hc, 5.0, dim(Color32::from_rgb(0x50, 0x4c, 0x46)));
    // the drum
    let dc = pos2(r.right() - 50.0, r.center().y);
    p.circle_filled(dc, 32.0, dim(Color32::from_rgb(0x3a, 0x2a, 0x1c)));
    p.circle_stroke(dc, 32.0, Stroke::new(1.5, Color32::from_black_alpha(180)));
    let b = drum * TAU;
    let points: Vec<Pos2> = (0..=12)
        .map(|i| {
            let t = b - 0.6 + 1.2 * i as f32 / 12.0;
            dc + egui::Vec2::angled(t) * 30.0
        })
        .chain(std::iter::once(dc + egui::Vec2::angled(b) * 8.0))
        .collect();
    p.add(Shape::convex_polygon(
        points,
        dim(Color32::from_rgb(0x9a, 0x6c, 0x3c)),
        Stroke::NONE,
    ));
    p.circle_filled(dc, 4.0, dim(Color32::from_rgb(0x50, 0x4c, 0x46)));
    // the microphones, between the rotors, one above the other: closer together (a narrower
    // stereo) as MIC DISTANCE goes up
    let mid_x = (hc.x + 30.0 + dc.x - 32.0) / 2.0;
    for (k, s) in [-1.0f32, 1.0].into_iter().enumerate() {
        let m = pos2(mid_x, r.center().y + s * (30.0 - 14.0 * mic_distance));
        p.circle_filled(m, 4.0, dim(CREAM));
        p.text(
            m + vec2(7.0, 0.0),
            Align2::LEFT_CENTER,
            ["L", "R"][k],
            FontId::proportional(8.0),
            LABEL,
        );
    }
}

/// The AUTO knob's time `secs` in ms, within 5000 to 30000 and to 10 ms.
fn auto_ms(secs: f32) -> f32 {
    (secs.clamp(AUTO_MIN_S, AUTO_MAX_S) * 100.0).round() * 10.0
}

/// The SLOW / FAST lever: a click moves it to the other side. Returns whether it moved.
/// With `manual` false (AUTO on) it only shows the speed and takes no clicks.
fn speed_lever(ui: &mut Ui, fast: &mut bool, manual: bool) -> bool {
    let sense = if manual {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (r, resp) = ui.allocate_exact_size(vec2(150.0, 34.0), sense);
    let t = ui
        .ctx()
        .animate_bool_with_time(resp.id.with("lever"), *fast, 0.18);
    let p = ui.painter();
    let ink = CREAM;
    p.text(
        r.left_center(),
        Align2::LEFT_CENTER,
        "SLOW",
        FontId::proportional(11.0),
        ink,
    );
    p.text(
        r.right_center(),
        Align2::RIGHT_CENTER,
        "FAST",
        FontId::proportional(11.0),
        ink,
    );
    let slot = Rect::from_center_size(r.center(), vec2(72.0, 6.0));
    p.rect_filled(slot, 3.0, Color32::from_rgb(0x10, 0x10, 0x10));
    p.rect_stroke(
        slot.expand(1.0),
        3.0,
        Stroke::new(1.0, Color32::from_rgb(0xd0, 0xd0, 0xc8)),
        StrokeKind::Inside,
    );
    let x = slot.left() + 8.0 + t * (slot.width() - 16.0);
    let ball = pos2(x, slot.center().y);
    p.line_segment(
        [ball, pos2(slot.center().x, slot.center().y)],
        Stroke::new(3.0, Color32::from_rgb(0x30, 0x30, 0x30)),
    );
    p.circle_filled(ball + vec2(1.0, 2.0), 10.0, Color32::from_black_alpha(110));
    p.circle_filled(ball, 10.0, Color32::from_rgb(0x16, 0x16, 0x18));
    p.circle_filled(ball + vec2(-3.0, -3.5), 3.0, Color32::from_white_alpha(60));
    let clicked = manual && resp.clicked();
    resp.on_hover_text(if manual {
        "The rotors' speed: click to switch (they speed up and slow down)"
    } else {
        "AUTO moves the lever by itself: turn AUTO to OFF to set the speed by hand"
    });
    if clicked {
        *fast = !*fast;
    }
    clicked
}

/// The red STOP button: lit while the rotors are stopped. Returns whether it was clicked.
fn stop_button(ui: &mut Ui, stop: &mut bool) -> bool {
    let (cell, resp) = ui.allocate_exact_size(vec2(60.0, CELL.y), Sense::click());
    let c = pos2(cell.center().x, cell.top() + 30.0);
    let p = ui.painter();
    p.circle_filled(c, 15.0, Color32::from_rgb(0x20, 0x20, 0x22));
    p.circle_stroke(
        c,
        15.0,
        Stroke::new(1.5, Color32::from_rgb(0x9a, 0x9a, 0x9a)),
    );
    let face = if *stop {
        STOP_RED
    } else {
        STOP_RED.gamma_multiply(0.45)
    };
    if *stop {
        p.circle_filled(c, 16.0, STOP_RED.gamma_multiply(0.25));
    }
    p.circle_filled(c, 10.5, face);
    p.circle_filled(c + vec2(-3.0, -3.5), 3.0, Color32::from_white_alpha(80));
    p.text(
        pos2(c.x, cell.top() + 58.0),
        Align2::CENTER_TOP,
        "STOP",
        FontId::proportional(11.0),
        CREAM,
    );
    let clicked = resp.clicked();
    resp.on_hover_text("Stop the rotors: they coast to a halt (click again to run)");
    if clicked {
        *stop = !*stop;
    }
    clicked
}

/// The front of ORB-Rotary `inst`.
pub(super) fn rotary_unit(ui: &mut Ui, rack: &mut MasterRack, inst: usize) -> bool {
    let mut changed = false;
    let meter = rack.meters.modules.rotary[inst];
    let (horn, drum, auto_fast) = (meter.horn, meter.drum, meter.fast);
    let s = &mut rack.settings.banks[inst].rotary;
    let mut enabled = s.enabled;
    let pct: fn(f32) -> String = |x| format!("{:.0} %", x * 100.0);
    let trim: fn(f32) -> String = |x| format!("{:+.0} %", (trim_factor(x) - 1.0) * 100.0);
    // the AUTO knob: its left end (a sliver below AUTO_MIN_S) is OFF, then 5000 to 30000 ms
    // in steps of 10 ms (Shift: fine)
    let auto_off = AUTO_MIN_S - 0.4;
    let auto_fmt: fn(f32) -> String = |x| {
        if x < AUTO_MIN_S - 0.2 {
            "OFF".to_string()
        } else {
            format!("{:.0} ms", auto_ms(x))
        }
    };
    changed |= unit(ui, &numbered(TITLE, inst as u8), Some(&mut enabled), |ui| {
        let mut changed = false;
        // the top row: the window onto the rotors, then the speed: its slow trim, the SLOW /
        // FAST lever, its fast trim and STOP
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            rotor_window(ui, horn, drum, s.enabled, s.mic_distance);
            ui.add_space(6.0);
            let spec = Spec::lin("SLOW TRIM", -1.0, 1.0, 0.0, trim);
            changed |= knob(ui, &spec, &mut s.slow_trim, None, false);
            let auto = s.auto_time().is_some();
            ui.vertical(|ui| {
                ui.add_space(14.0);
                // with AUTO on, the lever follows the speed AUTO picks and does not take clicks
                let mut fast = if auto && s.enabled {
                    auto_fast
                } else {
                    s.speed == RotorSpeed::Fast
                };
                if speed_lever(ui, &mut fast, !auto) {
                    s.speed = if fast {
                        RotorSpeed::Fast
                    } else {
                        RotorSpeed::Slow
                    };
                    changed = true;
                }
            });
            let spec = Spec::lin("FAST TRIM", -1.0, 1.0, 0.0, trim);
            changed |= knob(ui, &spec, &mut s.fast_trim, None, false);
            changed |= stop_button(ui, &mut s.stop);
            let mut t = if auto { s.auto_s } else { auto_off };
            let spec = Spec::lin("AUTO", auto_off, AUTO_MAX_S, auto_off, auto_fmt);
            if knob(ui, &spec, &mut t, None, false) {
                if t < AUTO_MIN_S - 0.2 {
                    if auto {
                        // AUTO off: the lever stays where AUTO left it
                        s.speed = if auto_fast && s.enabled {
                            RotorSpeed::Fast
                        } else if s.enabled {
                            RotorSpeed::Slow
                        } else {
                            s.speed
                        };
                    }
                    s.auto_s = 0.0;
                } else {
                    s.auto_s = auto_ms(t) / 1000.0;
                }
                changed = true;
            }
        });
        ui.add_space(8.0);
        // the bottom row: the preamp and crossover panel, the microphones and output panel
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            changed |= panel(ui, |ui| {
                let mut changed = false;
                ui.horizontal_top(|ui| {
                    let spec = Spec::lin("DRIVE", 0.0, 1.0, 0.2, pct);
                    changed |= knob(ui, &spec, &mut s.drive, None, false);
                    ui.vertical(|ui| {
                        ui.add_space(14.0);
                        ui.spacing_mut().item_spacing.y = 4.0;
                        if let Some(k) = choice(ui, &["CRUNCH", "SMOOTH"], usize::from(!s.crunch)) {
                            s.crunch = k == 0;
                            changed = true;
                        }
                    });
                    ui.add_space(6.0);
                    let spec = Spec::log("X-OVER FREQ", 200.0, 2000.0, 800.0, fmt_hz);
                    changed |= knob(ui, &spec, &mut s.xover_hz, None, false);
                    let spec = Spec::lin("ACCEL TRIM", 0.0, 1.0, 0.5, pct);
                    changed |= knob(ui, &spec, &mut s.accel, None, false);
                });
                changed
            });
            changed |= panel(ui, |ui| {
                let mut changed = false;
                ui.horizontal_top(|ui| {
                    let spec = Spec::lin("DOPPLER", 0.0, 1.0, 0.5, pct);
                    changed |= knob(ui, &spec, &mut s.doppler, None, false);
                    let blend: fn(f32) -> String = |b| {
                        if (b - 0.5).abs() < 0.01 {
                            "BOTH".to_string()
                        } else if b < 0.5 {
                            format!("DRUM {:.0}%", (1.0 - b) * 100.0)
                        } else {
                            format!("HORN {:.0}%", b * 100.0)
                        }
                    };
                    let spec = Spec::lin("BLEND", 0.0, 1.0, 0.5, blend);
                    changed |= knob(ui, &spec, &mut s.blend, None, false);
                    let spec = Spec::lin("MIC DIST", 0.0, 1.0, 0.4, pct);
                    changed |= knob(ui, &spec, &mut s.mic_distance, None, false);
                    let spec = Spec::lin("DRY / WET", 0.0, 1.0, 1.0, pct);
                    changed |= knob(ui, &spec, &mut s.mix, None, false);
                    let spec = Spec::lin("VOLUME", -24.0, 12.0, 0.0, fmt_db);
                    changed |= knob(ui, &spec, &mut s.volume_db, None, false);
                });
                changed
            });
        });
        changed
    });
    s.enabled = enabled;
    changed
}
