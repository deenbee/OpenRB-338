//! Write modules for the Master Rack of OpenRB-338 in Rust.
//!
//! The crate's `README.md` goes step by step from an empty folder to a module that sounds, and
//! `examples/modules` in the repository has two whole ones. In short, a module is a type with
//! [`Module`], a `module.toml` beside its `Cargo.toml`, and one line, [`orb_module!`]:
//!
//! ```
//! use orb_module_sdk::prelude::*;
//!
//! pub struct Gain;
//!
//! impl Module for Gain {
//!     fn new(_: &Init) -> Result<Self, Error> {
//!         Ok(Gain)
//!     }
//!
//!     fn reset(&mut self) {}
//!
//!     fn process(&mut self, io: &mut Io) -> Result<(), Error> {
//!         let gain = db_to_gain(io.controls.gain);
//!         let input = io.input::<0>();
//!         for (from, to) in input.into_iter().zip(io.output::<0>()) {
//!             for (x, y) in from.iter().zip(to) {
//!                 *y = x * gain;
//!             }
//!         }
//!         Ok(())
//!     }
//! }
//!
//! orb_module!(Gain, "tests/gain.toml");
//! # fn main() {}
//! ```
//!
//! The contract between a module and orb is `docs/third_party_modules.md`, section 3 (this crate
//! follows it for you), and the manifest is section 4. Whoever writes a module in C has
//! `include/orb_module.h`.
//!
//! **License**: GPL-3.0-only. This crate becomes part of every module built with it, so such a
//! module is passed on under the GNU GPL too, with its source. Its author may charge for it.
//!
//! There is no `unsafe` block here. The buffers that orb writes into while the module does not run
//! are [`Cell`](std::cell::Cell)s and atomics, and a block's samples are copied out of them.

#![forbid(unsafe_code)]

pub mod abi;
mod dsp;
mod error;
mod module;
pub mod test;

pub use dsp::{Biquad, Coefficients, DelayLine, OnePole, Smooth, db_to_gain, flush};
pub use error::Error;
pub use module::{Init, Io, Module, Transport};

/// Joins a module's type to its manifest: `orb_module!(MyModule, "module.toml");`, once, in
/// the file of the module. The path begins at the crate's folder.
///
/// The macro reads `module.toml` while the crate compiles, and makes, beside the line:
///
/// - `Controls`, with a public field for each control's key: an `f64` in the control's own
///   unit, a `bool` for a switch, and for a stepped control a `usize`, the number of its step;
/// - `Changed`, with a method for each control's key;
/// - `Meters`, with an `f64` for each meter's key;
/// - `Io`, the [`Io`] of this module;
/// - for WebAssembly, the functions that orb calls.
///
/// A manifest that orb would refuse is a compile error that names the key, and so is a drawing
/// (`panel.svg` or a knob's) that orb would refuse. A key that orb does not know is a warning.
/// Cargo checks them again when one of these files changes; a `panel.svg` that is new it sees
/// with the next change of the manifest or the code.
///
/// A key that is a word of Rust needs `r#`: the control `loop` is `c.r#loop`.
pub use orb_module_sdk_macros::orb_module;

/// What a module needs: `use orb_module_sdk::prelude::*;`.
pub mod prelude {
    pub use crate::{
        Biquad, Coefficients, DelayLine, Error, Init, Module, OnePole, Smooth, Transport,
        db_to_gain, flush, orb_module,
    };
}
