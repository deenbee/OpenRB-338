//! The runtime installs no signal or exception handler (docs/third_party_modules.md 1.4): those
//! are of the whole process, where the crash hook and a plugin's host have theirs. One test, so
//! that nothing else changes them meanwhile.

mod common;

use common::*;
use orb_modules::host::Host;

/// Loads a module and makes it break off in both ways that a runtime can catch with a handler.
fn use_the_host() {
    Host::prepare_audio_thread();
    for code in [
        "(drop (i32.load (i32.const -1)))",
        "(unreachable)",
        "(drop (i32.div_u (i32.const 1) (i32.const 0)))",
    ] {
        let mut m = load(&gain_doing(code)).unwrap();
        start(&mut m);
        play(&mut m).unwrap_err();
    }
}

/// The check sees what it looks for: the same runtime with its default settings has handlers.
fn a_runtime_with_handlers() {
    let engine = wasmtime::Engine::new(&wasmtime::Config::new()).unwrap();
    let nothing = wasmtime::Module::new(&engine, b"\0asm\x01\0\0\0").unwrap();
    let mut store = wasmtime::Store::new(&engine, ());
    wasmtime::Instance::new(&mut store, &nothing, &[]).unwrap();
}

/// Windows has no call that lists the vectored handlers, but the handle of one is its entry in
/// their list, which starts with the links to the next and the one before.
#[cfg(windows)]
#[test]
fn no_exception_handler() {
    use std::ffi::c_void;

    type Handler = unsafe extern "system" fn(*mut c_void) -> i32;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn AddVectoredExceptionHandler(first: u32, handler: Handler) -> *mut c_void;
        fn RemoveVectoredExceptionHandler(handle: *mut c_void) -> u32;
    }
    unsafe extern "system" fn pass(_: *mut c_void) -> i32 {
        0 // EXCEPTION_CONTINUE_SEARCH
    }
    let handlers = || {
        // SAFETY: the entry is this test's own until it is removed, and no other thread adds or
        // removes one. The list is a ring: it ends where it began.
        unsafe {
            let mine = AddVectoredExceptionHandler(1, pass);
            assert!(!mine.is_null());
            let mut n = 0;
            let mut at = *mine.cast::<*mut c_void>();
            while at != mine {
                n += 1;
                assert!(n < 1000);
                at = *at.cast::<*mut c_void>();
            }
            RemoveVectoredExceptionHandler(mine);
            n
        }
    };
    let before = handlers();
    use_the_host();
    assert_eq!(handlers(), before);
    a_runtime_with_handlers();
    assert_eq!(handlers(), before + 1);
}

#[cfg(unix)]
#[test]
fn no_signal_handler() {
    let handlers = || {
        [
            libc::SIGSEGV,
            libc::SIGBUS,
            libc::SIGILL,
            libc::SIGFPE,
            libc::SIGTRAP,
        ]
        .map(|signal| {
            // SAFETY: with no new action it only writes the current one to `now`.
            unsafe {
                let mut now: libc::sigaction = std::mem::zeroed();
                assert_eq!(libc::sigaction(signal, std::ptr::null(), &mut now), 0);
                now.sa_sigaction
            }
        })
    };
    let before = handlers();
    use_the_host();
    assert_eq!(handlers(), before);
    // (on macOS the default is a Mach exception port, which has no handler to look at)
    if cfg!(not(target_os = "macos")) {
        a_runtime_with_handlers();
        assert_ne!(handlers(), before);
    }
}
