//! The Master Rack's four fixed machine plates (task-275, docs/modular_rack.md 13): 303 A,
//! 303 B, 808 and 909, each a piece of that machine's own section of the panel: its face and
//! speckle, its lettering, its ink, its separators. The knobs are the panel's own parts.
//!
//! A plate is two parts, both in panel pixels and drawn at [`SCALE`] points a pixel: the face
//! (`rack_face_*`), wider than any plate and cut to it, and what is printed on it
//! (`rack_plate_*`). What is printed is at the same place on the four. The UI draws what moves:
//! the lights, the fader's cap, the knob, the values and the meter (`orb-ui`,
//! `masterrack/machine.rs`, which has the same numbers; a test compares them).

use super::*;

/// The rack's points a panel pixel of these parts takes.
pub const SCALE: f32 = 1.6;
/// The plates' height: 78 points.
pub const H: f32 = 48.75;
/// The parts' height: whole pixels, a little past the plate's bottom edge.
pub const ART_H: f32 = 49.0;
/// The faces' width: 1024 points.
pub const FACE_W: f32 = 640.0;
/// The width of what is printed.
pub const W: f32 = 528.0;

/// The two lights: their x and their y, MASTER then DIRECT.
pub const LIGHT_X: f32 = 87.0;
pub const LIGHT_Y: [f32; 2] = [17.6, 31.2];
/// The level fader: where the cap's middle goes, and the middle line.
pub const FADER_X: [f32; 2] = [150.0, 254.0];
pub const ROW_Y: f32 = 27.5;
/// The pan knob's middle x.
pub const KNOB_X: f32 = 314.0;
/// The meter's lights (x, y, w, h).
pub const METER: [f32; 4] = [374.0, 23.0, 140.0, 9.0];

/// The labels over the controls: their baseline.
const LABEL_Y: f32 = 10.4;
/// The separators between the groups.
const LINES_X: [f32; 4] = [76.0, 134.0, 291.0, 361.0];

/// What a machine's section is drawn with.
struct Look {
    /// The printed labels.
    ink: &'static str,
    /// A separator: its color, and that of its shadow or light half a pixel to the right.
    line: (&'static str, f32, &'static str, f32),
}

const LOOK_303: Look = Look {
    ink: INK_303,
    line: ("#2a2b2d", 0.7, "#fff", 0.8),
};
const LOOK_808: Look = Look {
    ink: LAB_808,
    line: ("#b9b49a", 0.55, "#000", 0.5),
};
const LOOK_909: Look = Look {
    ink: INK_909,
    line: ("#777772", 1.0, "#fff", 0.9),
};

pub(super) fn machine_plates(out: &mut Vec<Part>) {
    let whole = (0.0, 0.0, FACE_W, ART_H);
    out.push(Part::new("rack_face_303", FACE_W, ART_H, |s| {
        rect(s, 0.0, 0.0, FACE_W, ART_H, 0.0, "url(#g303top)", "");
    }));
    out.push(Part::new("rack_face_808", FACE_W, ART_H, |s| {
        rect(s, 0.0, 0.0, FACE_W, ART_H, 0.0, "url(#g808)", "");
        grain(s, whole, 0.0, 0.0, &GRAIN_808);
    }));
    out.push(Part::new("rack_face_909", FACE_W, ART_H, |s| {
        rect(s, 0.0, 0.0, FACE_W, ART_H, 0.0, "url(#g909)", "");
        grain(s, whole, 0.0, 0.0, &GRAIN_909);
    }));
    let name = St::plain(INK_303).ls(0.6);
    for (part, letter, chip) in [
        ("rack_plate_303a", "A", pal::RED),
        ("rack_plate_303b", "B", INK_303),
    ] {
        out.push(Part::new(part, W, ART_H, |s| {
            text(s, 35.0, 29.0, "303", 17.0, name, "");
            rect(s, 54.0, 16.6, 13.0, 13.0, 1.6, chip, "");
            text(s, 60.5, 26.6, letter, 10.0, St::plain("#fff"), "");
            rect(s, 17.0, 33.6, 50.0, 1.6, 0.0, pal::RED, "");
            printed(s, &LOOK_303);
        }));
    }
    out.push(Part::new("rack_plate_808", W, ART_H, |s| {
        let name = St::plain(pal::ORANGE).ls(0.6);
        text(s, 42.0, 26.0, "808", 17.0, name, "");
        // the four colors of the step keys
        for (i, color) in [pal::RED, pal::ORANGE, pal::YELLOW, CREAM]
            .into_iter()
            .enumerate()
        {
            let x = 22.0 + 10.4 * i as f32;
            rect(s, x + 0.4, 32.0, 8.8, 5.0, 0.8, "#000", r#"opacity="0.45""#);
            rect(s, x, 31.4, 8.8, 5.0, 0.8, color, "");
        }
        printed(s, &LOOK_808);
        knob_ticks(s, KNOB_X, ROW_Y, 11.2, 13.4, 11, LAB_808, 0.7, 0.9);
    }));
    out.push(Part::new("rack_plate_909", W, ART_H, |s| {
        let edge = sk("#1e1e1e", 0.4);
        rect(s, 17.0, 14.0, 50.0, 20.8, 1.0, "url(#g909hdr)", &edge);
        rect(s, 17.4, 14.4, 49.2, 20.0, 0.8, "#000", r#"opacity="0.35""#);
        rect(s, 17.6, 14.5, 48.8, 0.6, 0.0, "#fff", r#"opacity="0.25""#);
        text(s, 42.4, 30.4, "909", 17.0, St::plain("#f0732a").ls(1.0), "");
        printed(s, &LOOK_909);
    }));
    lights(out);
    cap(out);
}

/// What the four plates have in common, in the machine's own ink: the separators, the labels,
/// the lights unlit, the fader's track and the meter's window.
fn printed(s: &mut Svg, look: &Look) {
    let (dark, dark_op, light, light_op) = look.line;
    for x in LINES_X {
        let op = |v: f32| format!(r#"opacity="{}""#, n(v));
        line(s, x, 5.5, x, H - 5.5, dark, 0.6, &op(dark_op));
        line(s, x + 0.6, 5.5, x + 0.6, H - 5.5, light, 0.5, &op(light_op));
    }
    let lab = St::plain(look.ink).ls(0.3);
    for (y, name) in LIGHT_Y.into_iter().zip(["MASTER", "DIRECT"]) {
        led_round(s, LIGHT_X, y, 2.0, "R", false);
        text(s, LIGHT_X + 6.0, y + 2.3, name, 6.4, lab.start(), "");
    }
    let [x0, x1] = FADER_X;
    let mid = (x0 + x1) / 2.0;
    text(s, mid, LABEL_Y, "LEVEL", 6.4, lab, "");
    text(s, KNOB_X, LABEL_Y, "PAN", 6.4, lab, "");
    let [mx, my, mw, mh] = METER;
    text(s, mx + mw / 2.0, LABEL_Y, "METER", 6.4, lab, "");
    // the panel's fader track laid down, longer
    for i in 0..11 {
        let x = x0 + (x1 - x0) * i as f32 / 10.0;
        let (y0, y1) = (ROW_Y - 6.7, ROW_Y + 6.7);
        line(s, x, y0, x, y1, look.ink, 0.5, r#"opacity="0.75""#);
    }
    rect(
        s,
        x0 - 5.5,
        ROW_Y - 1.1,
        x1 - x0 + 11.0,
        2.2,
        1.1,
        "url(#gSlot)",
        "",
    );
    let (wx, wy, ww, wh) = (mx - 1.6, my - 1.6, mw + 3.2, mh + 3.2);
    rect(s, wx, wy, ww, wh, 1.0, "#0a0a0a", "");
}

/// The lights lit, over the unlit ones: MASTER's green, DIRECT's red.
fn lights(out: &mut Vec<Part>) {
    for (name, color) in [("rack_light_master", "G"), ("rack_light_direct", "R")] {
        out.push(Part::with_bleed(name, 4.0, 4.0, 4.0, |s| {
            led_round(s, 2.0, 2.0, 2.0, color, true);
        }));
    }
}

/// The panel's fader cap laid down (`fader_handle` is the upright one).
fn cap(out: &mut Vec<Part>) {
    out.push(Part::with_bleed("rack_fader_cap", 11.0, 15.0, 4.5, |s| {
        let shadow = r#"opacity="0.45" filter="url(#b1)""#;
        rect(s, 1.6, 1.6, 11.0, 14.6, 1.4, "#000", shadow);
        // the gradient across the cap: the upright one's, turned
        s.g("translate(0 15) rotate(-90)", "");
        let edge = r##"stroke="#050506" stroke-width="0.4""##;
        rect(s, 0.4, 0.0, 14.2, 11.0, 1.3, "url(#gFader)", edge);
        rect(s, 1.1, 0.5, 12.8, 0.6, 0.3, "#fff", r#"opacity="0.35""#);
        rect(s, 0.9, 5.05, 13.2, 0.9, 0.2, "#e9edf0", "");
        for dy in [2.3, 3.6, 7.6, 8.9] {
            rect(s, 1.3, dy, 12.4, 0.35, 0.0, "#000", r#"opacity="0.55""#);
        }
        s.end_g();
    }));
}
