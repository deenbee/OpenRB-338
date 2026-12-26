//! The rack scrolls by itself while a module or a cable is in the hand near the top or the
//! bottom of its view (task-282), by the same rule for both. Speeds are in points of the
//! screen per second, so they do not depend on the ZOOM or on the frame rate.

use eframe::egui::{Context, Rect};

/// How far into the view from its top and its bottom the rack scrolls; at most a quarter of
/// the view's height, so that half of a small view stays still.
pub(super) const BAND: f32 = 64.0;
/// The speed at the view's edge and beyond it, points per second.
pub(super) const MAX_SPEED: f32 = 420.0;

/// The speed with the pointer at height `y`, positive down the rack: zero up to the inner edge
/// of a band, then growing as the square of the way into it, to [`MAX_SPEED`] at the view's
/// edge.
pub(super) fn speed(y: f32, view: Rect) -> f32 {
    let band = BAND.min(view.height() / 4.0);
    if band <= 0.0 {
        return 0.0;
    }
    let ramp = |into: f32| MAX_SPEED * (into / band).clamp(0.0, 1.0).powi(2);
    ramp(y - (view.bottom() - band)) - ramp(view.top() + band - y)
}

/// The scroll offset of the rack's next frame, when it moves: `held` says a module or a cable
/// is in the hand, `view` is the rack's scroll area on the screen, `content` its content's
/// height and `offset` the present offset. The pointer is within the view's sides (the module
/// column and what is beside the window are not it), at any height. Stays within the content,
/// and still while the program's window does not have the focus.
pub(super) fn next(
    ctx: &Context,
    held: bool,
    view: Rect,
    content: f32,
    offset: f32,
) -> Option<f32> {
    let (p, down, dt) = ctx.input(|i| {
        let p = &i.pointer;
        (p.latest_pos(), i.focused && p.primary_down(), i.stable_dt)
    });
    let p = p.filter(|p| held && down && view.x_range().contains(p.x))?;
    let max = (content - view.height()).max(0.0);
    let to = (offset + speed(p.y, view) * dt.min(0.1)).clamp(0.0, max);
    if to == offset {
        return None;
    }
    ctx.request_repaint();
    Some(to)
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Rect, pos2};

    use super::*;

    #[test]
    fn the_speed_grows_from_zero_to_the_maximum_and_the_bands_never_meet() {
        let view = Rect::from_min_max(pos2(0.0, 100.0), pos2(800.0, 700.0));
        let (top, bottom) = (view.top(), view.bottom());
        for y in [top + BAND, view.center().y, bottom - BAND] {
            assert_eq!(speed(y, view), 0.0);
        }
        assert_eq!(speed(bottom - BAND / 2.0, view), MAX_SPEED / 4.0);
        assert_eq!(speed(top + BAND / 2.0, view), -MAX_SPEED / 4.0);
        for y in [bottom, bottom + 500.0] {
            assert_eq!(speed(y, view), MAX_SPEED);
        }
        for y in [top, top - 500.0] {
            assert_eq!(speed(y, view), -MAX_SPEED);
        }
        let small = Rect::from_min_max(pos2(0.0, 0.0), pos2(800.0, 100.0));
        assert_eq!(speed(25.0, small), 0.0);
        assert_eq!(speed(75.0, small), 0.0);
        assert_eq!(speed(0.0, small), -MAX_SPEED);
        assert_eq!(speed(5.0, Rect::from_min_max(small.min, small.min)), 0.0);
    }
}
