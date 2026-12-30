//! Third-party Master Rack modules (docs/third_party_modules.md): what a module folder contains,
//! whether it is valid, and, with the Cargo feature `host`, the WebAssembly runtime that runs it
//! ([`host`]). Without the feature nothing here knows WebAssembly.
//!
//! - [`scan`] lists the modules folder into a [`Registry`]: it reads every `module.toml` and looks
//!   at the sizes of the other files (section 6.2).
//! - [`Registry::get`] (or [`ModuleEntry::checked`]) is the only way to a module's manifest and
//!   drawings: it reads and checks the drawings when they are first needed, so no unchecked SVG
//!   reaches a renderer and no rack gets a module with one. [`Module::load_presets`] reads its
//!   presets.
//! - [`license`] has the check of a free license for `orb module check`; a scan never refuses a
//!   module for its license.
//!
//! Everything here reads files that somebody else made: sizes are looked at before a file is read,
//! links are not followed, and no input makes it panic or recurse without a bound.

#![deny(unsafe_code)]

mod files;
#[cfg(feature = "host")]
pub mod host;
pub mod license;
pub mod manifest;
mod preset;
mod problem;
mod scan;
mod svg;

pub use manifest::{Manifest, parse_manifest};
pub use preset::{Preset, PresetValue, parse_preset};
pub use problem::{MAX_PROBLEMS, Problem, Severity, has_errors};
pub use scan::{
    Art, DirSource, MAX_MODULES_IN_FOLDER, Module, ModuleEntry, ModulesDir, Registry, ScanError,
    State, Unavailable, modules_dir, modules_dir_from, read_module, scan,
};
pub use svg::{MAX_PANEL_BYTES, MAX_PART_BYTES, Viewbox, check_svg};

/// The most bytes of `module.toml`.
pub const MAX_MANIFEST_BYTES: u64 = 64 * 1024;
/// The most bytes of `dsp.wasm`.
pub const MAX_WASM_BYTES: u64 = 8 * 1024 * 1024;
/// The most bytes of one preset file.
pub const MAX_PRESET_BYTES: u64 = 64 * 1024;
/// The most preset files of one module.
pub const MAX_PRESETS: usize = 64;
