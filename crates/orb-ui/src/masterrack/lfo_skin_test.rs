//! ORB-LFO2000's look (task-278): the same whatever SKIN says and on every copy, readable, and
//! its parts the art generator's.

use eframe::egui::{self, Color32, Pos2, Rect, Shape, vec2};
use orb_engine::master_rack::{ModuleKind, ModuleRef};

use super::super::plate::Plate;
use super::super::tests::texts;
use super::super::{MasterRack, zoomed_rack_ui};
use super::*;
use crate::settings::RackTexture;

/// Two frames of the rack with four ORB-LFO2000 in it, and the second one's shapes.
fn draw(ctx: &egui::Context, rack: &mut MasterRack) -> Vec<egui::epaint::ClippedShape> {
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 4000.0))),
        ..Default::default()
    };
    crate::app::no_previews(ctx);
    let mut out = ctx.run_ui(input, |ui| {
        let r = Rect::from_min_size(ui.cursor().min, vec2(944.0, 4000.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
            zoomed_rack_ui(ui, rack);
        });
    });
    out.textures_delta.clear();
    crate::app::flush_part_textures(ctx);
    out.shapes
}

fn four() -> MasterRack {
    let mut rack = MasterRack::default();
    for _ in 1..4 {
        assert!(rack.insert_module(ModuleKind::Lfo, 0));
    }
    rack
}

fn plate_of(rack: &MasterRack, inst: u8) -> Rect {
    let p = Plate::Module(ModuleRef::new(ModuleKind::Lfo, inst));
    rack.plates.iter().find(|x| x.0 == p).expect("its plate").1
}

/// AC #2: SKIN changes nothing on any of the four plates, shape by shape.
#[test]
fn every_copy_has_the_look_at_every_skin() {
    let ctx = egui::Context::default();
    let mut rack = four();
    let mut first: Option<Vec<String>> = None;
    for texture in [RackTexture::Off, RackTexture::Grain, RackTexture::Desk] {
        rack.texture = texture;
        draw(&ctx, &mut rack);
        let shapes = draw(&ctx, &mut rack);
        let plates: Vec<String> = (0..4)
            .map(|i| {
                let r = plate_of(&rack, i).expand(0.5);
                let inside: Vec<&Shape> = shapes
                    .iter()
                    .map(|c| &c.shape)
                    .filter(|s| {
                        let b = s.visual_bounding_rect();
                        b.is_positive() && r.contains_rect(b)
                    })
                    .collect();
                assert!(inside.len() > 100, "{texture:?} #{i}: {}", inside.len());
                format!("{inside:?}")
            })
            .collect();
        let first = first.get_or_insert_with(|| plates.clone());
        assert!(*first == plates, "{texture:?}");
    }
    // the face and the knob are one texture each, shared by the copies
    for name in [FACE, KNOB[0], KNOB[1], KNOB[2]] {
        let part = art::classic_part(name).expect(name);
        let asked = crate::app::part_texture_ids(&ctx, part.uri);
        assert_eq!(asked.len(), 1, "{name}");
    }
}

/// A copy's number stays clear of the lines beside the title, inside the printed frame.
#[test]
fn the_title_row_is_clear_on_every_copy() {
    let ctx = egui::Context::default();
    let mut rack = four();
    draw(&ctx, &mut rack);
    let shapes = draw(&ctx, &mut rack);
    let all = texts(&shapes);
    let find = |want: &str, plate: Rect| {
        all.iter()
            .map(|t| (t.galley.text(), Rect::from_min_size(t.pos, t.galley.size())))
            .find(|(s, r)| *s == want && plate.contains_rect(*r))
            .unwrap_or_else(|| panic!("no {want:?}"))
            .1
    };
    for (i, number) in ["", " #2", " #3", " #4"].into_iter().enumerate() {
        let plate = plate_of(&rack, i as u8);
        let frame = plate.shrink2(vec2(16.0, 4.0));
        let title = find(&format!("ORB-LFO2000{number}"), plate);
        let sub = find("DUAL LFO  \u{b7}  CV ONLY", plate);
        let cv = find("CONTROL VOLTAGE", plate);
        for r in [title, sub, cv] {
            assert!(frame.shrink(4.0).contains_rect(r), "#{i}: {r:?} {frame:?}");
        }
        assert!(
            title.right() < sub.left() && sub.right() + 28.0 < cv.left(),
            "#{i}"
        );
    }
}

/// The print, the values and the ring stand off the aluminum.
#[test]
fn the_print_stands_off_the_aluminum() {
    fn luminance(c: Color32) -> f32 {
        let l = egui::Rgba::from(c);
        0.2126 * l.r() + 0.7152 * l.g() + 0.0722 * l.b()
    }
    let contrast = |a, b| {
        let (a, b) = (luminance(a) + 0.05, luminance(b) + 0.05);
        a.max(b) / a.min(b)
    };
    // the darkest of the brush's shades is about this
    let ground = rgb(0xbdb9ae);
    for (color, least) in [(INK, 7.0), (SOFT, 6.0), (VALUE, 4.5), (RING, 3.0)] {
        let got = contrast(color, ground);
        assert!(got > least, "{color:?}: {got}");
    }
    assert!(
        contrast(LAMP, LAMP_OFF) > 2.5,
        "a lit lamp stands off a dark one"
    );
    assert!(contrast(TRACE, GLASS) > 7.0 && contrast(LAMP, GLASS) > 3.0);
}
