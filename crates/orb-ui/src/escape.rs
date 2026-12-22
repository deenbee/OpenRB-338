//! Who takes Escape among the floating windows (task-243): the one on top, which is the one in
//! use (egui raises a window when it opens and when it is clicked). A window on top that has no
//! use for Escape leaves it alone: the windows under it do not take it. The file browser, the
//! unsaved-changes prompt and the error box are modals above every window and take it first.

use eframe::egui::{Context, Id, Key, LayerId, Modifiers, Order};

/// Consumes an Escape press when `window` (the id its `egui::Window` was given) is the topmost
/// window; gives whether it did.
pub(crate) fn take(ctx: &Context, window: Id) -> bool {
    let top = ctx.memory(|m| {
        // the order keeps closed windows: only those drawn in the last frame count
        m.layer_ids()
            .filter(|l| l.order == Order::Middle && m.areas().visible_last_frame(l))
            .last()
    });
    top == Some(LayerId::new(Order::Middle, window))
        && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
}

#[cfg(test)]
mod tests;
