//! The bundled desktop UI (milestone m-3): the song window of the original, drawn from the
//! SVG art set `assets/ui` with egui, with the original's widget behavior
//! (docs/ui_spec.md). `model` holds the state and the events the engine must hear; `link`
//! turns them into the original panel's messages and the real-time player's commands and
//! takes the player's snapshot back into the panel (task-045); `session` opens songs and the
//! built-in kit; `behavior` is the widgets' interaction math; `app` is the window.

pub mod about;
pub mod ai_song;
pub mod app;
pub mod art;
pub mod automation_editor;
pub mod backdrop;
pub mod behavior;
pub mod browser;
pub mod clipboard;
pub mod crash;
pub mod document;
pub mod drum_editor;
pub mod drum_presets;
pub mod error_box;
mod escape;
pub mod hires;
pub mod info;
pub mod key_help;
pub mod keys;
pub mod layout;
pub mod link;
pub mod logo_anim;
pub mod masterrack;
pub mod menu;
pub mod mod_info;
pub mod model;
pub mod modules;
pub mod palette;
pub mod pattern_automation;
pub mod rack_file;
mod rbr_keep;
pub mod session;
pub mod settings;
pub mod shortcuts;
pub mod tb303_editor;
pub mod tracker;
pub mod tracker_vu;
pub mod version;
pub mod wood;
pub mod zoom;
