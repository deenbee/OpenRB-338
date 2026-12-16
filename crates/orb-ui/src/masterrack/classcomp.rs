//! The ORB-ClassComp unit's front: a stereo compressor laid out after the classic mastering
//! rack compressors. Left to right: the scribble strip, INPUT GAIN, THRESHOLD with SOFT KNEE,
//! RATIO (1:1 to ∞:1, its scale printed around the knob), the GAIN reduction meter, the
//! SIDECHAIN (the key: MIX, or the whole 808 or 909 channel; the ACTIVE light while a drum
//! machine is the key; HPF, the key filter; SOLO, listen to the key), ATTACK, RELEASE with
//! ADAPT RELEASE, and OUTPUT GAIN, the sections parted by engraved lines.

use eframe::egui::{
    Align2, Color32, FontId, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};
use orb_engine::master_rack::{CLASSCOMP_KEY_HZ, CLASSCOMP_RATIO_INF, KeySource};

use super::{
    AMBER, CELL, CREAM, GREEN, KNOB_SIZE, LABEL, MasterRack, PLATE_EDGE, PLATE_LIGHT, Spec, WELL,
    choice, fmt_db, fmt_ms, knob, led_switch, led_switch_tip, numbered, unit,
};

/// The unit's title (the front's and the screws').
pub(super) const TITLE: &str = "ORB-ClassComp  (STEREO COMPRESSOR WITH SIDECHAIN)";

/// The RATIO knob's printed marks: the ratio at each and its knob position (0 to 1).
const RATIO_MARKS: [(f32, f32, &str); 5] = [
    (1.0, 0.0, "1:1"),
    (2.0, 0.25, "2:1"),
    (4.0, 0.5, "4:1"),
    (16.0, 0.75, "16:1"),
    (CLASSCOMP_RATIO_INF, 1.0, "∞:1"),
];

/// The RATIO knob's position (0 to 1) of a ratio: logarithmic between the printed marks.
pub(super) fn ratio_to_t(ratio: f32) -> f32 {
    let ratio = ratio.clamp(1.0, CLASSCOMP_RATIO_INF);
    for w in RATIO_MARKS.windows(2) {
        let ((r0, t0, _), (r1, t1, _)) = (w[0], w[1]);
        if ratio <= r1 {
            let f = (ratio / r0).ln() / (r1 / r0).ln();
            return t0 + f * (t1 - t0);
        }
    }
    1.0
}

/// The ratio at a RATIO knob position (0 to 1).
pub(super) fn t_to_ratio(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    for w in RATIO_MARKS.windows(2) {
        let ((r0, t0, _), (r1, t1, _)) = (w[0], w[1]);
        if t <= t1 {
            let f = (t - t0) / (t1 - t0);
            return r0 * (r1 / r0).powf(f);
        }
    }
    CLASSCOMP_RATIO_INF
}

/// How a ratio reads: `∞:1` at the top of the knob.
pub(super) fn fmt_ratio(ratio: f32) -> String {
    if ratio >= CLASSCOMP_RATIO_INF - 0.5 {
        "∞:1".to_string()
    } else if ratio >= 10.0 {
        format!("{ratio:.0}:1")
    } else {
        format!("{ratio:.1}:1")
    }
}

/// An engraved line between two sections, `h` points high.
fn divider(ui: &mut Ui, h: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(13.0, h), Sense::hover());
    let x = r.center().x;
    let p = ui.painter();
    p.line_segment(
        [pos2(x, r.top() + 4.0), pos2(x, r.bottom() - 4.0)],
        Stroke::new(1.0, Color32::from_black_alpha(140)),
    );
    p.line_segment(
        [
            pos2(x + 1.0, r.top() + 4.0),
            pos2(x + 1.0, r.bottom() - 4.0),
        ],
        Stroke::new(1.0, PLATE_LIGHT),
    );
}

/// The scribble strip: the unit's name printed over it and a strip of white tape for the
/// user's name for it.
fn scribble_strip(ui: &mut Ui) {
    ui.vertical(|ui| {
        ui.add_space(6.0);
        ui.label(
            RichText::new("ClassComp")
                .size(17.0)
                .strong()
                .color(Color32::from_rgb(0xf0, 0xe8, 0xd4)),
        );
        ui.label(RichText::new("STEREO COMPRESSOR").size(8.5).color(LABEL));
        ui.label(RichText::new("WITH SIDECHAIN").size(8.5).color(LABEL));
        ui.add_space(6.0);
        let (r, _) = ui.allocate_exact_size(vec2(104.0, 22.0), Sense::hover());
        let p = ui.painter();
        p.rect_filled(
            r.translate(vec2(0.5, 1.0)),
            1.0,
            Color32::from_black_alpha(90),
        );
        p.rect_filled(r, 1.0, Color32::from_rgb(0xec, 0xe8, 0xdc));
        p.text(
            r.center(),
            Align2::CENTER_CENTER,
            "ORB COMP 1",
            FontId::monospace(11.0),
            Color32::from_rgb(0x2a, 0x2a, 0x30),
        );
    });
}

/// The GAIN meter: a column of green LEDs lit from the top down with the gain reduction,
/// scaled 0 to -20 dB.
fn gain_meter(ui: &mut Ui, gr_db: f32, on: bool) {
    const MARKS: [f32; 6] = [0.0, 4.0, 8.0, 12.0, 16.0, 20.0];
    const SEGMENTS: usize = 10;
    let (cell, _) = ui.allocate_exact_size(vec2(66.0, CELL.y), Sense::hover());
    let well = Rect::from_min_size(cell.min + vec2(6.0, 8.0), vec2(20.0, 64.0));
    let p = ui.painter();
    p.rect_filled(well, 2.0, WELL);
    p.rect_stroke(well, 2.0, Stroke::new(1.0, PLATE_EDGE), StrokeKind::Inside);
    let inner = well.shrink(3.0);
    let seg_h = inner.height() / SEGMENTS as f32;
    let gr = if on { gr_db.max(0.0) } else { 0.0 };
    for i in 0..SEGMENTS {
        // segment i stands for 2 dB of reduction, from the top
        let lit = gr > i as f32 * 2.0 + 0.5;
        let y = inner.top() + i as f32 * seg_h;
        let seg = Rect::from_min_size(
            pos2(inner.left(), y + 0.5),
            vec2(inner.width(), seg_h - 1.5),
        );
        p.rect_filled(
            seg,
            0.5,
            if lit {
                GREEN
            } else {
                GREEN.gamma_multiply(0.14)
            },
        );
    }
    for db in MARKS {
        let y = inner.top() + db / 20.0 * inner.height();
        p.text(
            pos2(well.right() + 5.0, y),
            Align2::LEFT_CENTER,
            if db == 0.0 {
                "-0 dB".to_string()
            } else {
                format!("-{db:.0}")
            },
            FontId::proportional(8.5),
            LABEL,
        );
    }
    p.text(
        pos2(well.center().x, well.bottom() + 6.0),
        Align2::CENTER_TOP,
        "GAIN",
        FontId::proportional(10.0),
        LABEL,
    );
}

/// The sidechain's ACTIVE light: red while a drum machine's channel is the key (the external
/// sidechain is "connected").
fn active_light(ui: &mut Ui, on: bool) {
    let (r, resp) = ui.allocate_exact_size(vec2(90.0, 14.0), Sense::hover());
    let p = ui.painter();
    let c = pos2(r.left() + 7.0, r.center().y);
    let red = Color32::from_rgb(0xe2, 0x30, 0x2a);
    if on {
        p.circle_filled(c, 7.0, red.gamma_multiply(0.25));
    }
    p.circle_filled(c, 4.0, if on { red } else { red.gamma_multiply(0.22) });
    p.text(
        pos2(r.left() + 16.0, r.center().y),
        Align2::LEFT_CENTER,
        "ACTIVE",
        FontId::proportional(10.0),
        if on { CREAM } else { LABEL },
    );
    resp.on_hover_text("Lit while the 808 or the 909 drives the compressor");
}

/// The RATIO knob: the knob over its position, the ratio scale printed around it.
fn ratio_knob(ui: &mut Ui, ratio: &mut f32) -> bool {
    let at = ui.cursor().min;
    let mut t = ratio_to_t(*ratio);
    let spec = Spec::lin("RATIO", 0.0, 1.0, ratio_to_t(4.0), |t| {
        fmt_ratio(t_to_ratio(t))
    });
    let changed = knob(ui, &spec, &mut t, None, false);
    if changed {
        *ratio = t_to_ratio(t);
        // the top stop is ∞:1 exactly
        if t >= 0.999 {
            *ratio = CLASSCOMP_RATIO_INF;
        }
    }
    let center = pos2(at.x + CELL.x / 2.0, at.y + KNOB_SIZE / 2.0 + 8.0);
    let p = ui.painter();
    for (_, mt, name) in RATIO_MARKS {
        let a = (-135.0 + 270.0 * mt).to_radians();
        let dir = vec2(a.sin(), -a.cos());
        let pos = center + dir * (KNOB_SIZE / 2.0 + 14.0);
        let align = if dir.x < -0.3 {
            Align2::RIGHT_CENTER
        } else if dir.x > 0.3 {
            Align2::LEFT_CENTER
        } else {
            Align2::CENTER_BOTTOM
        };
        p.text(pos, align, name, FontId::proportional(9.0), LABEL);
    }
    changed
}

/// The front of ORB-ClassComp `inst`.
pub(super) fn classcomp_unit(ui: &mut Ui, rack: &mut MasterRack, inst: usize) -> bool {
    let mut changed = false;
    let gr = rack.meters.modules.classcomp_gr_db[inst];
    let c = &mut rack.settings.banks[inst].classcomp;
    let mut enabled = c.enabled;
    let db_fmt: fn(f32) -> String = fmt_db;
    changed |= unit(ui, &numbered(TITLE, inst as u8), Some(&mut enabled), |ui| {
        let mut changed = false;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            scribble_strip(ui);
            divider(ui, CELL.y + 26.0);
            let spec = Spec::lin("INPUT GAIN", -12.0, 12.0, 0.0, db_fmt);
            changed |= knob(ui, &spec, &mut c.input_db, None, false);
            divider(ui, CELL.y + 26.0);
            ui.vertical(|ui| {
                let spec = Spec::lin("THRESHOLD", -36.0, 0.0, -12.0, |v| format!("{v:.1} dB"));
                changed |= knob(ui, &spec, &mut c.threshold_db, None, false);
                changed |= led_switch(ui, "SOFT KNEE", &mut c.soft_knee);
            });
            divider(ui, CELL.y + 26.0);
            ui.add_space(18.0);
            changed |= ratio_knob(ui, &mut c.ratio);
            ui.add_space(18.0);
            gain_meter(ui, gr, c.enabled);
            divider(ui, CELL.y + 26.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
                ui.add_space(2.0);
                ui.label(RichText::new("SIDECHAIN").size(10.0).color(LABEL));
                ui.add_space(4.0);
                // the key: the mix itself, or every instrument of the 808 or of the 909
                let cur = KeySource::ALL.iter().position(|k| *k == c.key).unwrap_or(0);
                let picked = ui
                    .horizontal(|ui| choice(ui, &["MIX", "808", "909"], cur))
                    .inner;
                if let Some(k) = picked {
                    c.key = KeySource::ALL[k];
                    changed = true;
                }
                ui.add_space(6.0);
                active_light(ui, c.key != KeySource::Mix && c.enabled);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let hpf = format!(
                        "The key filter: the compressor hears its key high-passed at \
                         {CLASSCOMP_KEY_HZ:.0} Hz, so the bass does not drive it."
                    );
                    changed |= led_switch_tip(ui, "HPF", &mut c.sidechain, &hpf);
                    let solo = "Listen to what the compressor hears (the key).";
                    changed |= led_switch_tip(ui, "SOLO", &mut c.solo, solo);
                });
            });
            divider(ui, CELL.y + 26.0);
            let spec = Spec::log("ATTACK", 0.1, 100.0, 10.0, fmt_ms);
            changed |= knob(ui, &spec, &mut c.attack_ms, None, false);
            ui.vertical(|ui| {
                let spec = Spec::log("RELEASE", 10.0, 1000.0, 200.0, fmt_ms);
                changed |= knob(ui, &spec, &mut c.release_ms, None, false);
                changed |= led_switch_tip(
                    ui,
                    "ADAPT",
                    &mut c.adapt_release,
                    "Adaptive release: quicker after a hit, slower under steady compression.",
                );
            });
            divider(ui, CELL.y + 26.0);
            let spec = Spec::lin("OUTPUT GAIN", -12.0, 24.0, 0.0, db_fmt);
            changed |= knob(ui, &spec, &mut c.output_db, None, false);
        });
        if c.solo {
            ui.label(
                RichText::new("SOLO: you hear the sidechain, not the compressed sound.")
                    .size(9.5)
                    .color(AMBER),
            );
        }
        changed
    });
    c.enabled = enabled;
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ratio_knob_hits_its_printed_marks_and_maps_both_ways() {
        for (r, t, _) in RATIO_MARKS {
            assert!((ratio_to_t(r) - t).abs() < 1e-5, "{r}");
            assert!((t_to_ratio(t) - r).abs() < r * 1e-4, "{t}");
        }
        for r in [1.3f32, 3.0, 7.5, 30.0, 80.0] {
            assert!((t_to_ratio(ratio_to_t(r)) - r).abs() < r * 1e-4, "{r}");
        }
        assert_eq!(fmt_ratio(CLASSCOMP_RATIO_INF), "∞:1");
        assert_eq!(fmt_ratio(4.0), "4.0:1");
        assert_eq!(fmt_ratio(16.0), "16:1");
    }
}
