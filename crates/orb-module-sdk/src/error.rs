use std::borrow::Cow;
use std::fmt;

use crate::abi::{E_BLOCK, E_INTERNAL, E_MEMORY, E_SAMPLE_RATE};

/// Why a module cannot start or go on: a number and, if there is one, a text, which orb shows.
///
/// After an error of [`process`](crate::Module::process) orb calls the module no more, and the
/// rack goes on without it. So this is for what cannot be mended, not for a loud signal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    code: i32,
    message: Cow<'static, str>,
}

impl Error {
    /// The module does not work at this sample rate.
    pub const SAMPLE_RATE: Error = Error::plain(E_SAMPLE_RATE);
    /// The module does not work with blocks of this size.
    pub const BLOCK: Error = Error::plain(E_BLOCK);
    /// There is not enough memory: a module has 16 MiB in all.
    pub const MEMORY: Error = Error::plain(E_MEMORY);

    const fn plain(code: i32) -> Error {
        Error {
            code,
            message: Cow::Borrowed(""),
        }
    }

    /// Any other error, with a text for the user (orb shows its first 255 bytes).
    pub fn new(message: impl Into<Cow<'static, str>>) -> Error {
        Error {
            code: E_INTERNAL,
            message: message.into(),
        }
    }

    /// An error with a number of the module's own, -100 or below. The numbers above are orb's:
    /// one of them becomes `ORB_E_INTERNAL`, -4.
    pub fn with_code(code: i32, message: impl Into<Cow<'static, str>>) -> Error {
        Error {
            code: if code <= -100 { code } else { E_INTERNAL },
            message: message.into(),
        }
    }

    /// The number orb gets.
    pub fn code(&self) -> i32 {
        self.code
    }

    /// The text orb shows; empty if there is none.
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self.code {
            _ if !self.message.is_empty() => &self.message,
            E_SAMPLE_RATE => "this sample rate is not supported",
            E_BLOCK => "this block size is not supported",
            E_MEMORY => "not enough memory",
            _ => "an error of the module",
        };
        write!(f, "{text} ({})", self.code)
    }
}

impl std::error::Error for Error {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orbs_own_numbers_are_not_taken() {
        for (code, given) in [
            (-100, -100),
            (i32::MIN, i32::MIN),
            (-99, -4),
            (0, -4),
            (7, -4),
        ] {
            assert_eq!(Error::with_code(code, "").code(), given);
        }
        assert_eq!(Error::new("no").to_string(), "no (-4)");
        assert_eq!(Error::MEMORY.to_string(), "not enough memory (-3)");
    }
}
