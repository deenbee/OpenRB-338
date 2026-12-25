//! The wood cheeks of the editor windows (the piano roll, the drum step editors, the pattern
//! and automation windows, ORB-TKR), as the Master Rack has them: the wood border the user chose
//! (Options, the `wood_border` setting; [`art::wood_part_names`]) down the left and the right side
//! of the window's content.

use eframe::egui::{self, Margin, Rect, Ui, pos2, vec2};

use crate::app::paint_part;
use crate::art;

/// The width of a cheek, in points (the Master Rack's).
pub const WOOD_W: f32 = 22.0;
/// The room between a cheek and the content.
pub const GAP: f32 = 8.0;

/// Draws `add` between two wood cheeks as tall as it, and returns what `add` returned.
pub fn cheeks<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    cheeks_sized(ui, WOOD_W, GAP, add).0
}

/// [`cheeks`] with cheeks `wood` wide and `gap` from the content, for a window with less room;
/// also where the two were drawn.
pub fn cheeks_sized<R>(
    ui: &mut Ui,
    wood: f32,
    gap: f32,
    add: impl FnOnce(&mut Ui) -> R,
) -> (R, [Rect; 2]) {
    let (left, right) = art::wood_part_names();
    let side = (wood + gap) as i8;
    let out = egui::Frame::new()
        .inner_margin(Margin {
            left: side,
            right: side,
            top: 0,
            bottom: 0,
        })
        .show(ui, add);
    let r = out.response.rect;
    let size = vec2(wood, r.height());
    let at = [
        Rect::from_min_size(r.min, size),
        Rect::from_min_size(pos2(r.max.x - wood, r.min.y), size),
    ];
    paint_part(ui, left, at[0]);
    paint_part(ui, right, at[1]);
    (out.inner, at)
}
