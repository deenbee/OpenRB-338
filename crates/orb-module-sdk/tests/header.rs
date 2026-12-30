//! `include/orb_module.h` compiles as C and as C++, and its sizes, offsets and numbers are Rust's.
//! Without a C compiler the test skips with a message.

use std::mem::offset_of;
use std::path::Path;
use std::process::{Command, Output};

use orb_module_sdk::abi::{self, Layout, TransportCells};

/// This computer's target, as rustc names it.
fn target() -> String {
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let out = Command::new(rustc).arg("-vV").output().expect("rustc runs");
    let text = String::from_utf8(out.stdout).unwrap();
    let host = text.lines().find_map(|l| l.strip_prefix("host: "));
    host.expect("rustc -vV names the host").to_string()
}

fn compiler(cpp: bool, dir: &Path) -> Option<cc::Tool> {
    let target = target();
    let mut build = cc::Build::new();
    build
        .cpp(cpp)
        .target(&target)
        .host(&target)
        .opt_level(0)
        .debug(false)
        .out_dir(dir)
        .cargo_metadata(false)
        .try_get_compiler()
        .ok()
        // a name that is not a program is found out here
        .filter(|c| c.to_command().arg("--version").output().is_ok())
}

fn succeeded(what: &str, out: Output) -> String {
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{what}\n{stdout}\n{stderr}");
    stdout
}

fn numbers() -> String {
    let mut text = String::new();
    let mut show = |name: &str, value: i64| text += &format!("{name} {value}\n");
    macro_rules! places {
        ($name:literal, $type:ty, $($field:ident)*) => {
            show($name, size_of::<$type>() as i64);
            $(show(concat!($name, ".", stringify!($field)), offset_of!($type, $field) as i64);)*
        };
    }
    places!("layout", Layout, size audio_in audio_out controls meters transport message reserved);
    places!("transport", TransportCells, flags reserved0 tempo ticks reserved1);
    for (name, value) in [
        ("abi", abi::ABI),
        ("ok", abi::OK),
        ("sample_rate", abi::E_SAMPLE_RATE),
        ("block", abi::E_BLOCK),
        ("memory", abi::E_MEMORY),
        ("internal", abi::E_INTERNAL),
        ("message", abi::MESSAGE_BYTES as i32),
    ] {
        show(name, value.into());
    }
    text
}

#[test]
fn the_header_is_the_rust_layout() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let source = here.join("tests/header.c");
    for cpp in [false, true] {
        let language = if cpp { "C++" } else { "C" };
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("header-{cpp}"));
        std::fs::create_dir_all(&dir).unwrap();
        let Some(tool) = compiler(cpp, &dir) else {
            println!("SKIPPED: no {language} compiler found");
            continue;
        };
        let program = dir.join(format!("header{}", std::env::consts::EXE_SUFFIX));
        let mut c = tool.to_command();
        c.current_dir(&dir).arg("-I").arg(here.join("include"));
        if tool.is_like_msvc() {
            c.args(["/W4", "/WX", if cpp { "/TP" } else { "/TC" }]);
            c.arg(&source).arg(format!("/Fe{}", program.display()));
        } else {
            let strict = if cpp { "-std=c++11" } else { "-std=c99" };
            c.args([strict, "-pedantic", "-Wall", "-Wextra", "-Werror", "-x"]);
            c.arg(if cpp { "c++" } else { "c" });
            c.arg(&source).arg("-o").arg(&program);
        }
        succeeded(language, c.output().unwrap());
        let shown = succeeded("header", Command::new(&program).output().unwrap());
        assert_eq!(shown.replace("\r\n", "\n"), numbers(), "{language}");
        println!("{language}: {}", tool.path().file_name().unwrap().display());
    }
}
