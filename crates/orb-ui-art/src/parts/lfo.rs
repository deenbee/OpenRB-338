//! ORB-LFO2000's own look (task-278): the brushed aluminum of its plate and its black fluted
//! knob. The UI draws the rest (the print, the lamps, the displays; `orb-ui`,
//! `masterrack/lfo_skin.rs`) and turns the knob; it does not follow the rack's SKIN or the
//! panel's.

use std::fmt::Write;

use super::*;

/// The face: one point of the rack a pixel, wider and higher than the plate, cut to it.
pub const FACE_W: f32 = 1024.0;
pub const FACE_H: f32 = 200.0;
/// The knob's rectangle (odd, so the middle is a pixel's middle) and its bleed.
pub const KNOB: f32 = 41.0;
const BLEED: f32 = 4.0;

pub(super) fn lfo_parts(out: &mut Vec<Part>) {
    out.push(Part::new("rack_face_lfo", FACE_W, FACE_H, face));
    out.push(Part::with_bleed(
        "rack_knob_lfo_body",
        KNOB,
        KNOB,
        BLEED,
        shadow,
    ));
    out.push(Part::with_bleed(
        "rack_knob_lfo_cap",
        KNOB,
        KNOB,
        BLEED,
        glint,
    ));
    out.push(Part::with_bleed(
        "rack_knob_lfo_pointer",
        KNOB,
        KNOB,
        BLEED,
        rotor,
    ));
}

/// A number from 0 to 1 that is the same for `i` every time.
fn noise(i: u32) -> f32 {
    let x = i.wrapping_mul(0x9e37_79b9) ^ 0x5bd1_e995;
    let x = (x ^ (x >> 15)).wrapping_mul(0x2c1b_3c6d);
    ((x ^ (x >> 13)) & 0xffff) as f32 / 65535.0
}

/// Aluminum with a brush: short streaks, lighter and darker, along every row of pixels. The
/// streaks of one shade are one path.
fn face(s: &mut Svg) {
    rect(s, 0.0, 0.0, FACE_W, FACE_H, 0.0, "#cbc7bb", "");
    let shades = [
        ("#fff", 0.045),
        ("#fff", 0.133),
        ("#000", 0.017),
        ("#000", 0.05),
    ];
    let mut paths: [String; 4] = Default::default();
    let mut i = 0u32;
    for row in 0..FACE_H as u32 {
        let y = row as f32 + 0.5;
        let mut x = -60.0 * noise(i);
        while x < FACE_W {
            let len = 40.0 + 180.0 * noise(i + 1);
            let v = noise(i + 2);
            let shade = ((v * 4.0) as usize).min(3);
            let shade = [3, 2, 0, 1][shade];
            let (a, b) = (x.max(0.0), (x + len).min(FACE_W));
            if b - a >= 1.0 {
                let _ = write!(paths[shade], "M{a:.0} {y}H{b:.0}");
            }
            x += len;
            i += 3;
        }
    }
    for ((color, opacity), d) in shades.into_iter().zip(paths) {
        s.raw(&format!(
            "<path d=\"{d}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"1\" \
             opacity=\"{}\"/>",
            n(opacity)
        ));
    }
}

const C: f32 = KNOB / 2.0;

/// The point at `deg` degrees (0 up, clockwise) at `r` from the middle.
fn at(r: f32, deg: f32) -> (f32, f32) {
    let a = deg.to_radians();
    (C + r * a.sin(), C - r * a.cos())
}

fn shadow(s: &mut Svg) {
    circle(
        s,
        C + 1.5,
        C + 3.0,
        20.0,
        "#000",
        r#"opacity="0.28" filter="url(#b05)""#,
    );
}

/// The fluted knob with its white pointer straight up: all of it turns.
fn rotor(s: &mut Svg) {
    circle(s, C, C, 18.0, "#141414", "");
    for k in 0..16 {
        let (x, y) = at(17.4, 22.5 * k as f32);
        circle(s, x, y, 3.0, "#141414", "");
    }
    for k in 0..16 {
        let a = 22.5 * k as f32 + 11.25;
        let ((x1, y1), (x2, y2)) = (at(14.0, a), at(18.0, a));
        line(s, x1, y1, x2, y2, "#fff", 1.0, r#"opacity="0.14""#);
    }
    circle(s, C, C, 13.5, "#2a2a2a", "");
    let (x1, y1) = at(3.0, 0.0);
    let (x2, y2) = at(19.5, 0.0);
    line(s, x1, y1, x2, y2, "#fbfaf6", 2.6, "");
}

/// The light on the cap: it stays where the light is while the knob turns.
fn glint(s: &mut Svg) {
    let ((x1, y1), (x2, y2)) = (at(12.5, -100.0), at(12.5, 10.0));
    let d = format!("M{} {}A12.5 12.5 0 0 1 {} {}", n(x1), n(y1), n(x2), n(y2));
    s.raw(&format!(
        "<path d=\"{d}\" fill=\"none\" stroke=\"#fff\" stroke-width=\"1.2\" opacity=\"0.22\"/>"
    ));
}
