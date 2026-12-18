//! The windows' ZOOM: its range and steps, shared by the Master Rack and ORB-TKR (task-223), and
//! the zoomed layers' text (task-209).
//!
//! The zoomed rack (and the zoomed part of ORB-TKR) is laid out at its 1x size in a layer that
//! egui scales by the zoom; egui lays text out with the font atlas at the window's density, so a
//! scaled galley would stretch glyph bitmaps rasterized for 1x. After the rack is drawn, every
//! text of its layer is laid out again with its sizes times the zoom (glyphs rasterized at their
//! size on the screen) and scaled back by 1 / zoom in the layer: the layer's transform scales it
//! by the zoom again, so each glyph lands on the screen one atlas texel per physical pixel, as
//! at 1x. The parts' textures follow the zoom on their own (`app::layer_pixels_per_point`).
//! Only the zoom layer's own text is laid out again: a sublayer of it would keep 1x text (the
//! rack has none; its tooltips and popups are layers of their own, not zoomed). The module
//! column's pictures of the fronts (`masterrack/column.rs`) are a layer scaled down and go the
//! same way.

use std::collections::HashMap;
use std::sync::Arc;

use eframe::egui::{
    self, Galley, Shape,
    epaint::{TextShape, text::LayoutJob},
    layers::ShapeIdx,
};

/// The least and greatest zoom of the Master Rack's and ORB-TKR's ZOOM.
pub const ZOOM_MIN: f32 = 0.75;
pub const ZOOM_MAX: f32 = 1.5;

/// The step of the ZOOM's − and + buttons.
pub const ZOOM_STEP: f32 = 0.25;

/// The zoom one − (`dir` -1) or + (1) step from `z`, on the grid of [`ZOOM_STEP`]s.
pub fn zoom_step(z: f32, dir: f32) -> f32 {
    let k = (z / ZOOM_STEP).round() + dir;
    clamp_zoom(k * ZOOM_STEP)
}

/// `z` as a zoom a window takes: within [`ZOOM_MIN`]..=[`ZOOM_MAX`], 1 for no number.
pub fn clamp_zoom(z: f32) -> f32 {
    if z.is_finite() {
        z.clamp(ZOOM_MIN, ZOOM_MAX)
    } else {
        1.0
    }
}

/// The zoomed galleys of the last two frames (egui temp data), by the address of the 1x galley and
/// the zoom. egui's galley cache gives an unchanged text the same 1x galley every frame, so its
/// zoomed galley costs a lookup, not a layout and a copy of its glyphs (task-209 review: without
/// it `sharp_text` was a quarter of the rack's frame).
#[derive(Clone, Default)]
struct Zoomed {
    map: HashMap<(usize, u32), ZoomedGalley>,
}

#[derive(Clone)]
struct ZoomedGalley {
    /// The 1x galley, held so its address is not reused while it is a key.
    _original: Arc<Galley>,
    /// The galley `relayout` made from it.
    zoomed: Arc<Galley>,
    /// The pass it was last drawn in.
    used: u64,
}

/// Lays out again, at `zoom` times its size, the text of the shapes painted so far in `layer`
/// (the zoomed rack's; see the module).
pub(crate) fn sharp_text(ctx: &egui::Context, layer: egui::LayerId, zoom: f32) {
    sharp_text_from(ctx, layer, ShapeIdx(0), zoom);
}

/// [`sharp_text`] of the shapes painted in `layer` from `first` on.
pub(crate) fn sharp_text_from(
    ctx: &egui::Context,
    layer: egui::LayerId,
    first: ShapeIdx,
    zoom: f32,
) {
    // the shapes with text, copied out: the fonts and the paint lists share the context's lock
    let found: Vec<(ShapeIdx, Shape)> = ctx.graphics(|g| {
        g.get(layer).map_or_else(Vec::new, |list| {
            list.all_entries()
                .enumerate()
                .skip(first.0)
                .filter(|(_, c)| has_text(&c.shape))
                .map(|(i, c)| (ShapeIdx(i), c.shape.clone()))
                .collect()
        })
    });
    let id = egui::Id::unique("zoomed_galleys");
    let mut cache: Zoomed = ctx.data_mut(|d| d.remove_temp(id)).unwrap_or_default();
    let pass = ctx.cumulative_pass_nr();
    let sharp: Vec<(ShapeIdx, Shape)> = ctx.fonts_mut(|fonts| {
        let mut zoomed = |job| fonts.layout_job(job);
        found
            .into_iter()
            .map(|(i, mut shape)| {
                relayout(&mut zoomed, &mut cache, pass, &mut shape, zoom);
                (i, shape)
            })
            .collect()
    });
    // the galleys of the texts drawn in this frame and the last one stay: each scaled layer
    // (the zoomed rack, the module column's pictures) comes here once a frame, and must not
    // drop the galleys of the layers still to come
    cache.map.retain(|_, e| e.used + 1 >= pass);
    ctx.data_mut(|d| d.insert_temp(id, cache));
    ctx.graphics_mut(|g| {
        let list = g.entry(layer);
        for (i, shape) in sharp {
            list.mutate_shape(i, |c| c.shape = shape);
        }
    });
}

fn has_text(shape: &Shape) -> bool {
    match shape {
        Shape::Text(_) => true,
        Shape::Vec(v) => v.iter().any(has_text),
        _ => false,
    }
}

/// Lays out the text of `shape` (and of the shapes it holds) at `zoom` times its size with
/// `layout`, and scales it back by 1 / `zoom`. A text that wraps into other rows at the zoomed
/// size keeps its 1x galley. The galleys made are kept in `cache`, marked used in `pass`.
fn relayout(
    layout: &mut dyn FnMut(LayoutJob) -> Arc<Galley>,
    cache: &mut Zoomed,
    pass: u64,
    shape: &mut Shape,
    zoom: f32,
) {
    match shape {
        Shape::Text(t) => {
            let key = (Arc::as_ptr(&t.galley) as usize, zoom.to_bits());
            if let Some(e) = cache.map.get_mut(&key) {
                e.used = pass;
                t.galley = e.zoomed.clone();
                return;
            }
            let original = t.galley.clone();
            let big = layout(scaled_job(&t.galley.job, zoom));
            if big.rows.len() == t.galley.rows.len() {
                // the galley alone is scaled: the place and the underline stay
                let mut s = TextShape {
                    pos: egui::Pos2::ZERO,
                    galley: big,
                    ..t.clone()
                };
                s.transform(egui::emath::TSTransform::from_scaling(1.0 / zoom));
                t.galley = s.galley;
            }
            let entry = ZoomedGalley {
                _original: original,
                zoomed: t.galley.clone(),
                used: pass,
            };
            cache.map.insert(key, entry);
        }
        Shape::Vec(v) => {
            for s in v {
                relayout(layout, cache, pass, s, zoom);
            }
        }
        _ => {}
    }
}

/// `job` with every length times `zoom`: the font sizes, the spacings, the line heights, the
/// strokes and the wrap width.
fn scaled_job(job: &LayoutJob, zoom: f32) -> LayoutJob {
    let mut job = job.clone();
    job.first_row_min_height *= zoom;
    if job.wrap.max_width.is_finite() {
        job.wrap.max_width *= zoom;
    }
    for s in &mut job.sections {
        s.leading_space *= zoom;
        let f = &mut s.format;
        f.font_id.size *= zoom;
        f.extra_letter_spacing *= zoom;
        f.line_height = f.line_height.map(|h| h * zoom);
        f.expand_bg *= zoom;
        f.underline.width *= zoom;
        f.strikethrough.width *= zoom;
    }
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    /// − and + walk 0.75x to 1.5x in quarter steps, stop at the ends, and snap a stored zoom
    /// off the grid onto it.
    #[test]
    fn zoom_buttons_step_by_a_quarter() {
        assert_eq!(zoom_step(1.0, 1.0), 1.25);
        assert_eq!(zoom_step(1.0, -1.0), 0.75);
        assert_eq!(zoom_step(1.5, 1.0), 1.5);
        assert_eq!(zoom_step(0.75, -1.0), 0.75);
        assert_eq!(zoom_step(1.1, 1.0), 1.25);
        assert_eq!(clamp_zoom(f32::NAN), 1.0);
        assert_eq!(clamp_zoom(9.0), 1.5);
        assert_eq!(clamp_zoom(0.5), 0.75);
    }

    /// The zoomed text keeps its place and its size in the layer, and its glyphs are the
    /// atlas's glyphs of the zoomed size.
    #[test]
    fn a_relaid_text_keeps_its_place_and_size() {
        let ctx = egui::Context::default();
        ctx.run_ui(Default::default(), |_| {})
            .textures_delta
            .clear();
        for zoom in [0.75f32, 1.25, 1.5] {
            let mut shape = ctx.fonts_mut(|f| {
                Shape::text(
                    f,
                    egui::pos2(10.0, 20.0),
                    egui::Align2::LEFT_TOP,
                    "MASTERING RACK",
                    egui::FontId::proportional(12.0),
                    egui::Color32::WHITE,
                )
            });
            let rect = |s: &Shape| match s {
                Shape::Text(t) => (t.pos, t.galley.rect),
                _ => panic!("a text"),
            };
            let (pos, before) = rect(&shape);
            let mut cache = Zoomed::default();
            let original = shape.clone();
            ctx.fonts_mut(|f| {
                relayout(
                    &mut |job| f.layout_job(job),
                    &mut cache,
                    1,
                    &mut shape,
                    zoom,
                );
            });
            // the same 1x galley again: the cached galley, no layout
            let mut again = original;
            relayout(
                &mut |_| panic!("laid out again"),
                &mut cache,
                2,
                &mut again,
                zoom,
            );
            match (&again, &shape) {
                (Shape::Text(a), Shape::Text(b)) => assert!(Arc::ptr_eq(&a.galley, &b.galley)),
                _ => panic!("texts"),
            }
            let (pos_after, after) = rect(&shape);
            assert_eq!(pos_after, pos, "zoom {zoom}");
            // within a physical pixel or so of the 1x layout
            assert!(
                (after.min - before.min).length() < 1.0
                    && (after.size() - before.size()).length() < 2.0,
                "zoom {zoom}: {before:?} {after:?}"
            );
            let Shape::Text(t) = shape else {
                panic!("a text")
            };
            assert_eq!(t.galley.job.sections[0].format.font_id.size, 12.0 * zoom);
        }
    }
}
