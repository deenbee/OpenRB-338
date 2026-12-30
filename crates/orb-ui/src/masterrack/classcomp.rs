//! The ORB-ClassComp unit's front: a stereo compressor laid out after the classic mastering
//! rack compressors. Left to right: the unit's name, INPUT GAIN, THRESHOLD with SOFT KNEE,
//! RATIO (1:1 to ∞:1, its scale printed around the knob), the GAIN reduction meter, the
//! SIDECHAIN (the key: MIX, the whole 808 or 909 channel, or IN, the cable in the KEY IN on the
//! back; the ACTIVE light while one of the last three is the key; HPF, the key filter; SOLO,
//! listen to the key), ATTACK, RELEASE with ADAPT RELEASE, and OUTPUT GAIN, the sections parted
//! by engraved lines.

use eframe::egui::{Align2, Color32, FontId, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};
use orb_engine::master_rack::{
    CLASSCOMP_KEY_HZ, CLASSCOMP_KEY_IN, CLASSCOMP_RATIO_INF, ClassCompSettings, KeySource,
    ModuleKind, ModuleRef,
};

use super::{
    AMBER, CELL, CREAM, KNOB_SIZE, LABEL, MasterRack, PLATE_LIGHT, Spec, UNDER_KNOBS_GAP, choice,
    fmt_db, fmt_ms, gr_meter, knob, led_switch, led_switch_tip, numbered, unit,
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

/// The unit's name: "ClassComp" in large type over the two lines of its kind. The 104 x 22
/// space under them is left empty, as the tape it held was, so the other controls keep their
/// places.
fn unit_name(ui: &mut Ui) {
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
        let _ = ui.allocate_exact_size(vec2(104.0, 22.0), Sense::hover());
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
    gr_meter::leds(p, well, gr_meter::Run::Down, SEGMENTS, 2.0, gr_db, on);
    let inner = well.shrink(3.0);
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

/// The positions of the KEY selector: [`KeySource::ALL`], and IN after them.
pub(super) const KEYS: [&str; 4] = ["MIX", "808", "909", "IN"];

/// The position of the KEY selector.
fn key_position(c: &ClassCompSettings) -> usize {
    if c.key_in {
        return KeySource::ALL.len();
    }
    KeySource::ALL.iter().position(|k| *k == c.key).unwrap_or(0)
}

/// Turns the KEY selector to position `k`; IN keeps `key`, the position a pulled cable goes
/// back to.
fn set_key_position(c: &mut ClassCompSettings, k: usize) {
    let key = KeySource::ALL.get(k);
    c.key_in = key.is_none();
    if let Some(key) = key {
        c.key = *key;
    }
}

/// What the line under the KEY selector says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeyLight {
    /// The compressor listens to the mix, or it is off.
    Off,
    /// Something else than the mix drives the compressor.
    Active,
    /// On IN with no cable in the KEY IN: the compressor hears nothing.
    NoCable,
}

impl KeyLight {
    fn of(c: &ClassCompSettings, cabled: bool) -> Self {
        match (c.key_in, c.key) {
            (true, _) if !cabled => Self::NoCable,
            (false, KeySource::Mix) => Self::Off,
            _ if c.enabled => Self::Active,
            _ => Self::Off,
        }
    }
}

/// The sidechain's ACTIVE light: red while a drum machine's channel or the cable in the KEY IN
/// is the key (the external sidechain is "connected"). On IN without a cable the line says so.
fn active_light(ui: &mut Ui, light: KeyLight) {
    let on = light == KeyLight::Active;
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
        if light == KeyLight::NoCable {
            "NO CABLE"
        } else {
            "ACTIVE"
        },
        FontId::proportional(10.0),
        match light {
            KeyLight::Off => LABEL,
            KeyLight::Active => CREAM,
            KeyLight::NoCable => AMBER,
        },
    );
    resp.on_hover_text(if light == KeyLight::NoCable {
        "No cable in KEY IN, on the back: the compressor hears nothing and does not compress"
    } else {
        "Lit while the 808, the 909 or the cable in KEY IN drives the compressor"
    });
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
    let key_in = ModuleRef::new(ModuleKind::ClassComp, inst as u8).input(CLASSCOMP_KEY_IN);
    let cabled = rack.settings.patch.source(key_in).is_some();
    let c = &mut rack.settings.banks[inst].classcomp;
    let mut enabled = c.enabled;
    let db_fmt: fn(f32) -> String = fmt_db;
    changed |= unit(ui, &numbered(TITLE, inst as u8), Some(&mut enabled), |ui| {
        let mut changed = false;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            unit_name(ui);
            divider(ui, CELL.y + 26.0);
            let spec = Spec::lin("INPUT GAIN", -12.0, 12.0, 0.0, db_fmt);
            changed |= knob(ui, &spec, &mut c.input_db, None, false);
            divider(ui, CELL.y + 26.0);
            ui.vertical(|ui| {
                let spec = Spec::lin("THRESHOLD", -36.0, 0.0, -12.0, |v| format!("{v:.1} dB"));
                changed |= knob(ui, &spec, &mut c.threshold_db, None, false);
                ui.add_space(UNDER_KNOBS_GAP);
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
                // the key: the mix itself, every instrument of the 808 or of the 909, or the
                // cable in the KEY IN
                let cur = key_position(c);
                let picked = ui.horizontal(|ui| choice(ui, &KEYS, cur)).inner;
                if let Some(k) = picked {
                    set_key_position(c, k);
                    changed = true;
                }
                ui.add_space(6.0);
                active_light(ui, KeyLight::of(c, cabled));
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
                ui.add_space(UNDER_KNOBS_GAP);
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

    /// The selector's four positions, and what the line under it says of each.
    #[test]
    fn the_key_selector_has_four_positions_and_in_says_when_it_has_no_cable() {
        let mut c = ClassCompSettings {
            enabled: true,
            ..ClassCompSettings::default()
        };
        for (k, name) in KEYS.iter().enumerate() {
            set_key_position(&mut c, k);
            assert_eq!(key_position(&c), k, "{name}");
            let light = [false, true].map(|cabled| KeyLight::of(&c, cabled));
            let want = match k {
                0 => [KeyLight::Off; 2],
                3 => [KeyLight::NoCable, KeyLight::Active],
                _ => [KeyLight::Active; 2],
            };
            assert_eq!(light, want, "{name}");
        }
        // IN keeps the position from before
        assert_eq!(c.key, KeySource::Tr909);
        // off, it still says that there is no cable
        c.enabled = false;
        assert_eq!(KeyLight::of(&c, false), KeyLight::NoCable);
        assert_eq!(KeyLight::of(&c, true), KeyLight::Off);
    }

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
