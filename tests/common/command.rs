//! A `Command` for a test to start a program with, shared by every crate's tests
//! (`#[path = "../../../tests/common/command.rs"] mod command;`).
//!
//! On Windows a console program started by a process without a console gets a console window of
//! its own, which flashes up and takes the keyboard focus. `CREATE_NO_WINDOW` prevents it; the
//! output is still captured through pipes as usual. Nothing changes on other platforms.
#![allow(dead_code)]

use std::ffi::OsStr;
use std::process::Command;

/// `Command::new(program)`, started without a console window on Windows.
pub fn test_command(program: impl AsRef<OsStr>) -> Command {
    #[cfg_attr(not(windows), allow(unused_mut))] // only Windows changes it
    let mut c = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c
}
