//! The gain reduction meters: a sunken well of green LEDs, standing on ORB-ClassComp's front
//! and lying on ORB-VCA200's (task-271).

use eframe::egui::{Align2, FontId, Painter, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

use super::{CELL, GREEN, KNOB_SIZE, LABEL, PLATE_EDGE, WELL};

/// How a meter's LEDs run.
#[derive(Clone, Copy)]
pub(super) enum Run {
    /// A column, lit from the top down.
    Down,
    /// A row, lit from the right to the left.
    Leftward,
}

/// The well and its `segments` LEDs, `step_db` of gain reduction each; all dark unless `on`.
pub(super) fn leds(
    p: &Painter,
    well: Rect,
    run: Run,
    segments: usize,
    step_db: f32,
    gr_db: f32,
    on: bool,
) {
    p.rect_filled(well, 2.0, WELL);
    p.rect_stroke(well, 2.0, Stroke::new(1.0, PLATE_EDGE), StrokeKind::Inside);
    let inner = well.shrink(3.0);
    let gr = if on { gr_db.max(0.0) } else { 0.0 };
    for i in 0..segments {
        // segment i stands for `step_db` of reduction, from the end it is lit from
        let lit = gr > i as f32 * step_db + 0.5;
        let seg = match run {
            Run::Down => {
                let h = inner.height() / segments as f32;
                let y = inner.top() + i as f32 * h;
                Rect::from_min_size(pos2(inner.left(), y + 0.5), vec2(inner.width(), h - 1.5))
            }
            Run::Leftward => {
                let w = inner.width() / segments as f32;
                let x = inner.right() - (i + 1) as f32 * w;
                Rect::from_min_size(pos2(x + 0.5, inner.top()), vec2(w - 1.5, inner.height()))
            }
        };
        let color = if lit {
            GREEN
        } else {
            GREEN.gamma_multiply(0.14)
        };
        p.rect_filled(seg, 0.5, color);
    }
}

/// ORB-VCA200's LEDs, one a dB: the compressor works by a few dB.
const SEGMENTS: usize = 15;
/// The well of ORB-VCA200's meter.
const ROW: (f32, f32) = (216.0, 22.0);

/// ORB-VCA200's meter in the rest of the knobs' row: the row of LEDs level with the knobs, its
/// dB scale under it and its name level with the knobs' names.
pub(super) fn row_meter(ui: &mut Ui, gr_db: f32, on: bool) {
    let width = ui.available_width().max(ROW.0 + 16.0);
    let (cell, _) = ui.allocate_exact_size(vec2(width, CELL.y), Sense::hover());
    let center = pos2(cell.center().x, cell.top() + KNOB_SIZE / 2.0 + 8.0);
    let well = Rect::from_center_size(center, vec2(ROW.0, ROW.1));
    let p = ui.painter();
    leds(p, well, Run::Leftward, SEGMENTS, 1.0, gr_db, on);
    let inner = well.shrink(3.0);
    for db in (0..=SEGMENTS).step_by(3) {
        let x = inner.right() - db as f32 * inner.width() / SEGMENTS as f32;
        let text = if db == 0 {
            "0 dB".to_string()
        } else {
            format!("-{db}")
        };
        p.text(
            pos2(x, well.bottom() + 3.0),
            Align2::CENTER_TOP,
            text,
            FontId::proportional(8.5),
            LABEL,
        );
    }
    p.text(
        pos2(cell.center().x, cell.top() + KNOB_SIZE + 24.0),
        Align2::CENTER_TOP,
        "GAIN REDUCTION",
        FontId::proportional(10.0),
        LABEL,
    );
}

#[cfg(test)]
mod tests {
    use eframe::egui::epaint::{ClippedShape, RectShape};
    use eframe::egui::{self, Pos2, Shape};
    use orb_engine::master_rack::params::{ParamRef, Unit};
    use orb_engine::master_rack::{ModuleKind, ModuleRef};

    use super::super::patch::control_name;
    use super::super::plate::{Plate, kind_name, module_name};
    use super::super::{MasterRack, WINDOW_W, zoomed_rack_ui};
    use super::*;
    use crate::settings::RackTexture;

    const SCREEN: egui::Vec2 = vec2(1600.0, 5200.0);

    fn frame(ctx: &egui::Context, rack: &mut MasterRack) -> Vec<ClippedShape> {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui: &mut Ui| {
            let width = (WINDOW_W - 16.0) * rack.zoom;
            let r = Rect::from_min_size(ui.cursor().min, vec2(width, SCREEN.y));
            ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
                zoomed_rack_ui(ui, rack);
            });
        });
        out.textures_delta.clear();
        out.shapes
    }

    fn settled(ctx: &egui::Context, rack: &mut MasterRack) -> Vec<ClippedShape> {
        for _ in 0..10 {
            frame(ctx, rack);
        }
        frame(ctx, rack)
    }

    /// The filled rectangles and the texts (with their ink) of a frame.
    fn parts(shapes: &[ClippedShape]) -> (Vec<RectShape>, Vec<(String, Rect)>) {
        fn go(s: &Shape, r: &mut Vec<RectShape>, t: &mut Vec<(String, Rect)>) {
            match s {
                Shape::Vec(v) => v.iter().for_each(|s| go(s, r, t)),
                Shape::Rect(x) => r.push(x.clone()),
                Shape::Text(x) => t.push((
                    x.galley.text().to_string(),
                    x.galley.mesh_bounds.translate(x.pos.to_vec2()),
                )),
                _ => {}
            }
        }
        let (mut r, mut t) = (Vec::new(), Vec::new());
        shapes.iter().for_each(|c| go(&c.shape, &mut r, &mut t));
        (r, t)
    }

    /// The plate of `m` on the screen, as the shapes are.
    fn plate(ctx: &egui::Context, rack: &MasterRack, m: ModuleRef) -> Rect {
        let &(_, r) = rack
            .plates
            .iter()
            .find(|(p, _)| *p == Plate::Module(m))
            .expect("the module is drawn");
        let layer = egui::Id::unique("master_rack_zoom");
        [egui::Order::Background, egui::Order::Middle]
            .into_iter()
            .find_map(|o| ctx.layer_transform_to_global(egui::LayerId::new(o, layer)))
            .unwrap_or_default()
            * r
    }

    /// The meter's LEDs inside `at`, from left to right, then from top to bottom: each one's
    /// rectangle and whether it is lit.
    fn segments(rects: &[RectShape], at: Rect) -> Vec<(Rect, bool)> {
        let mut v: Vec<(Rect, bool)> = rects
            .iter()
            .filter(|r| at.contains_rect(r.rect))
            .filter(|r| r.fill == GREEN || r.fill == GREEN.gamma_multiply(0.14))
            .map(|r| (r.rect, r.fill == GREEN))
            .collect();
        v.sort_by(|a, b| {
            (a.0.left(), a.0.top())
                .partial_cmp(&(b.0.left(), b.0.top()))
                .unwrap()
        });
        v
    }

    fn rack(texture: RackTexture, zoom: f32) -> MasterRack {
        let mut rack = MasterRack {
            texture,
            zoom,
            ..Default::default()
        };
        rack.settings.active = true;
        rack.settings.banks[0].compressor.enabled = true;
        rack.settings.banks[1].compressor.enabled = true;
        rack.settings.banks[0].classcomp.enabled = true;
        rack
    }

    const FIRST: ModuleRef = ModuleRef::new(ModuleKind::Compressor, 0);
    const SECOND: ModuleRef = ModuleRef::new(ModuleKind::Compressor, 1);

    /// How many of `m`'s LEDs are lit; they are the rightmost ones.
    fn lit(ctx: &egui::Context, rack: &MasterRack, shapes: &[ClippedShape], m: ModuleRef) -> usize {
        let s = segments(&parts(shapes).0, plate(ctx, rack, m));
        assert_eq!(s.len(), 15);
        let n = s.iter().filter(|s| s.1).count();
        assert!(s[15 - n..].iter().all(|s| s.1), "from the right: {s:?}");
        n
    }

    /// AC #1: 1 dB a segment from the right, each copy its own value, dark with ACTIVE off or
    /// POWER in bypass.
    #[test]
    fn the_meter_follows_its_own_copy_and_is_dark_when_off() {
        let ctx = egui::Context::default();
        let mut rack = rack(RackTexture::Off, 1.0);
        rack.settings
            .patch
            .insert(ModuleKind::Compressor, 0)
            .unwrap();
        for (db, n) in [(0.0, 0), (0.4, 0), (0.6, 1), (3.2, 3), (7.0, 7), (40.0, 15)] {
            rack.meters.modules.compressor_gr_db[0] = db;
            rack.meters.modules.compressor_gr_db[1] = 2.0;
            let shapes = settled(&ctx, &mut rack);
            assert_eq!(lit(&ctx, &rack, &shapes, FIRST), n, "{db} dB");
            assert_eq!(lit(&ctx, &rack, &shapes, SECOND), 2, "{db} dB");
        }
        rack.settings.banks[0].compressor.enabled = false;
        let shapes = settled(&ctx, &mut rack);
        assert_eq!(lit(&ctx, &rack, &shapes, FIRST), 0, "ACTIVE off");
        assert_eq!(lit(&ctx, &rack, &shapes, SECOND), 2);
        rack.settings.banks[0].compressor.enabled = true;
        rack.settings.active = false;
        let shapes = settled(&ctx, &mut rack);
        assert_eq!(lit(&ctx, &rack, &shapes, FIRST), 0, "bypass");
        assert_eq!(lit(&ctx, &rack, &shapes, SECOND), 0, "bypass");
    }

    /// AC #2: at every skin and zoom the meter is at the right of SC FREQ, inside the plate and
    /// under ACTIVE, and the plate is as high as before (162 with the gap).
    #[test]
    fn the_meter_fits_at_the_right_of_sc_freq() {
        let _look = crate::art::LookGuard::take();
        for texture in [RackTexture::Off, RackTexture::Grain, RackTexture::Desk] {
            for zoom in [0.75, 1.0, 1.5] {
                let name = format!("{texture:?} {zoom}");
                let ctx = egui::Context::default();
                let mut rack = rack(texture, zoom);
                let shapes = settled(&ctx, &mut rack);
                assert_eq!(rack.unit_heights[&Plate::Module(FIRST)], 162.0, "{name}");
                assert_eq!(Plate::Module(FIRST).default_height(), 162.0, "{name}");
                let at = plate(&ctx, &rack, FIRST);
                let (rects, texts) = parts(&shapes);
                let text = |s: &str| {
                    texts
                        .iter()
                        .find(|(t, r)| t == s && at.contains(r.center()))
                        .unwrap_or_else(|| panic!("{name}: no {s}"))
                        .1
                };
                let sc = text("SC FREQ");
                let active = text("ACTIVE");
                let value = text("90 Hz");
                let mut meter: Vec<Rect> = segments(&rects, at).iter().map(|s| s.0).collect();
                meter.extend(["0 dB", "-3", "-15", "GAIN REDUCTION"].map(&text));
                for r in meter {
                    assert!(
                        at.shrink(12.0 * zoom).contains_rect(r),
                        "{name} {r:?} {at:?}"
                    );
                    assert!(
                        r.left() > sc.right().max(value.right()) + 16.0 * zoom,
                        "{name} {r:?}"
                    );
                    assert!(r.top() > active.bottom() + 4.0 * zoom, "{name} {r:?}");
                }
            }
        }
    }

    /// AC #3: what the user reads says ORB-VCA200, and the keys stay `compressor.*`.
    #[test]
    fn the_compressor_is_named_orb_vca200_and_keeps_its_keys() {
        let copy = Plate::Module(SECOND);
        assert_eq!(kind_name(ModuleKind::Compressor), "ORB-VCA200");
        assert_eq!(module_name(SECOND), "ORB-VCA200 #2");
        assert_eq!(copy.back_name(), "ORB-VCA200 #2  (VCA BUS COMPRESSOR)");
        assert_eq!(Unit::Compressor.name(), "ORB-VCA200");
        assert_eq!(Unit::Compressor.key(), "compressor");
        let id = ParamRef::from_key("compressor#2.threshold_db").unwrap();
        assert_eq!(control_name(id), "ORB-VCA200 #2 threshold");
    }

    /// AC #2: ORB-ClassComp's meter is as it was: ten LEDs of 2 dB, 14 by 4.3 points, 5.8 apart,
    /// lit from the top.
    #[test]
    fn the_classcomp_meter_is_as_before() {
        let ctx = egui::Context::default();
        let mut rack = rack(RackTexture::Off, 1.0);
        rack.meters.modules.classcomp_gr_db[0] = 7.0;
        let shapes = settled(&ctx, &mut rack);
        let at = plate(&ctx, &rack, ModuleRef::new(ModuleKind::ClassComp, 0));
        let s = segments(&parts(&shapes).0, at);
        assert_eq!(s.len(), 10);
        for (i, (r, lit)) in s.iter().enumerate() {
            assert!((r.size() - vec2(14.0, 4.3)).length() < 0.01, "{r:?}");
            assert!((r.left() - s[0].0.left()).abs() < 0.01, "{r:?}");
            assert!(
                (r.top() - s[0].0.top() - 5.8 * i as f32).abs() < 0.01,
                "{r:?}"
            );
            assert_eq!(*lit, 7.0 > 2.0 * i as f32 + 0.5, "segment {i}");
        }
    }
}
