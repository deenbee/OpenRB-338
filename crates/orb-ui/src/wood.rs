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
const GAP: f32 = 8.0;

/// Draws `add` between two wood cheeks as tall as it, and returns what `add` returned.
pub fn cheeks<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let (left, right) = art::wood_part_names();
    let side = (WOOD_W + GAP) as i8;
    let out = egui::Frame::new()
        .inner_margin(Margin {
            left: side,
            right: side,
            top: 0,
            bottom: 0,
        })
        .show(ui, add);
    let r = out.response.rect;
    paint_part(
        ui,
        left,
        Rect::from_min_size(r.min, vec2(WOOD_W, r.height())),
    );
    paint_part(
        ui,
        right,
        Rect::from_min_size(pos2(r.max.x - WOOD_W, r.min.y), vec2(WOOD_W, r.height())),
    );
    out.inner
}
