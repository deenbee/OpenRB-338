//! The WebAssembly host (docs/third_party_modules.md 1.4, 2.3, 2.4 and 3): the document's own
//! module, a module for each check of 3.4, and every kind of fault.

mod common;

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::*;
use orb_engine::master_rack::{
    ExtFault, ExtModule, ExtReason, ExtSettings, ExtSlot, ExtSlots, ExtStatus, MasterRack,
    RackSettings, SLICE,
};
use orb_modules::host::{Host, Instance};
use orb_modules::{Problem, read_module};

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/acme.tapedelay");

fn echo() -> Instance {
    let entry = read_module(Path::new(FIXTURE));
    let m = entry.checked().unwrap();
    Host::new().unwrap().load(&m).unwrap()
}

/// The echo's defaults: 350 ms, feedback 0.4, 5 kHz, mix 0.3, no freeze.
const DEFAULTS: [f64; 5] = [350.0, 0.4, 5000.0, 0.3, 0.0];

/// The echo from its start, over `input` in blocks of these sizes in turn.
fn run(m: &mut Instance, input: &[[f64; 2]], sizes: &[usize]) -> Vec<[f64; 2]> {
    m.reset().unwrap();
    m.controls(&DEFAULTS, (1 << 5) - 1).unwrap();
    let mut out = vec![[0.0; 2]; input.len()];
    let mut at = 0;
    for n in sizes.iter().cycle() {
        let end = (at + n).min(input.len());
        block(m, &input[at..end], &mut out[at..end], &mut [0.0]).unwrap();
        at = end;
        if at == input.len() {
            return out;
        }
    }
    out
}

/// Xorshift noise at 0.25.
fn noise(n: usize) -> Vec<[f64; 2]> {
    let mut s = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        (s as i64 as f64 / i64::MAX as f64) * 0.25
    };
    (0..n).map(|_| [next(), next()]).collect()
}

/// The committed `dsp.wasm` of the example was made from `fixtures/tapedelay.rs`, which is the
/// document's code, with (rustc 1.99.1)
///
/// ```text
/// rustc --edition 2024 --target wasm32-unknown-unknown --crate-type cdylib \
///     --crate-name tapedelay -C opt-level=3 -C panic=abort -C lto=fat -C codegen-units=1 \
///     -C strip=symbols -o acme.tapedelay/dsp.wasm tapedelay.rs
/// ```
#[test]
fn the_source_is_the_documents() {
    let doc = include_str!("../../../docs/third_party_modules.md").replace("\r\n", "\n");
    let rest = &doc[doc.find("### 3.6").unwrap()..];
    let start = rest.find("```rust\n").unwrap() + 8;
    let end = rest[start..].find("\n```").unwrap() + 1;
    let source = include_str!("fixtures/tapedelay.rs");
    assert_eq!(&rest[start..start + end], source);
}

#[test]
fn the_echo_comes_back_after_350_ms() {
    let mut m = echo();
    let mut input = vec![[0.0; 2]; 44_100];
    input[0] = [1.0, -1.0];
    let out = run(&mut m, &input, &[32]);
    let echo = (0.35f64 * 44_100.0) as usize;
    // the dry part of the impulse, then nothing until the echo
    assert_eq!(out[0], [0.7, -0.7]);
    assert!(out[1..echo - 1].iter().flatten().all(|x| *x == 0.0));
    let wet = out[echo - 1..echo + 2].iter().map(|x| x[0]);
    assert!(wet.sum::<f64>() > 0.2, "{:?}", &out[echo - 1..echo + 2]);
    // and the next one, softer, after the same time
    let again: f64 = out[2 * echo - 2..2 * echo + 60].iter().map(|x| x[0]).sum();
    assert!((0.05..0.2).contains(&again), "{again}");
}

/// The same blocks give the same bits, also in another instance; other blocks the same samples
/// to 1e-9.
#[test]
fn blocks_do_not_matter() {
    let input = noise(60_000);
    let mut m = echo();
    let whole = run(&mut m, &input, &[SLICE]);
    let bits = |v: &[[f64; 2]]| -> Vec<u64> { v.iter().flatten().map(|x| x.to_bits()).collect() };
    let mixed = run(&mut m, &input, &[7, 1, 25, 32, 3, 31, 16]);
    assert_eq!(bits(&whole), bits(&run(&mut m, &input, &[SLICE])));
    assert_eq!(bits(&whole), bits(&run(&mut echo(), &input, &[SLICE])));
    let mut others = vec![mixed];
    others.extend((1..SLICE).map(|n| run(&mut m, &input, &[n])));
    for other in others {
        let most = whole.iter().flatten().zip(other.iter().flatten());
        let most = most.map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
        assert!(most <= 1e-9, "{most}");
    }
}

#[test]
fn controls_meters_and_transport_arrive() {
    let mut m = load(gain_doing("").as_slice()).unwrap();
    start(&mut m);
    let (mut out, mut meters) = ([[0.0; 2]; 3], [0.0]);
    let input = [[0.5, -0.25], [1.0, 2.0], [0.0, -1.0]];
    block(&mut m, &input, &mut out, &mut meters).unwrap();
    assert_eq!((out, meters), (input, [1.0]));
    // only the marked control is written
    m.controls(&[0.5, 9.0], 1 << 1).unwrap();
    block(&mut m, &input, &mut out, &mut meters).unwrap();
    assert_eq!(meters, [1.0]);
    m.controls(&[0.5, 9.0], 1).unwrap();
    block(&mut m, &input, &mut out, &mut meters).unwrap();
    assert_eq!((out[1], meters), ([0.5, 1.0], [0.5]));

    // playing, tempo, ticks: added up in the meter
    let sum = "(global.set $gain (f64.add (f64.convert_i64_u (i64.load (i32.const 0xc80)))
      (f64.add (f64.load (i32.const 0xc88)) (f64.load (i32.const 0xc90)))))";
    let mut m = load(&gain_doing(sum)).unwrap();
    start(&mut m);
    block(&mut m, &input, &mut out, &mut meters).unwrap();
    assert_eq!(meters, [1.0 + 125.0 + 768.0]);
}

/// Two copies share the compiled code and nothing else.
#[test]
fn instances_are_apart() {
    let host = Host::new().unwrap();
    let wasm = gain_with(&[]);
    let mut a = host.instance(&manifest(1), &wasm).unwrap();
    let mut b = host.instance(&manifest(1), &wasm).unwrap();
    start(&mut a);
    b.reset().unwrap();
    b.controls(&[2.0, 0.0], 3).unwrap();
    assert_eq!(play(&mut a).unwrap()[0], [0.5, -0.5]);
    assert_eq!(play(&mut b).unwrap()[0], [1.0, -1.0]);
}

/// A module that breaks a check, and the check that finds it.
fn fails(changes: &[(&str, &str)], key: &str, found: &str) -> Problem {
    let e = refused(&gain_with(changes));
    assert_eq!(e.key, key, "{e}");
    assert!(e.found.contains(found), "{e}");
    e
}

/// Check 1: the file, WebAssembly, the features, no imports.
#[test]
fn what_is_not_a_module_is_refused() {
    assert_eq!(refused(b"").key, "$");
    assert_eq!(refused(b"(module)").key, "$"); // text is not a module
    let wasm = gain_with(&[]);
    for cut in [8, 100, wasm.len() - 1] {
        assert_eq!(refused(&wasm[..cut.min(wasm.len())]).file, "dsp.wasm");
    }
    let component = wat::parse_str("(component)").unwrap();
    assert_eq!(refused(&component).key, "$");
    // valid but for one instruction's types
    let e = fails(
        &[(IN_RESET, "(global.set $gain (f64.const 0)) (drop (nop))")],
        "$",
        "",
    );
    assert!(e.expected.contains("valid"), "{e}");

    let start = "(module";
    for (feature, code) in [
        ("threads", "(func (atomic.fence))"),
        ("shared memory", "(memory 1 1 shared)"),
        ("several memories", "(memory 1)"),
        ("64-bit table", "(table i64 1 funcref)"),
        ("tail calls", "(func $t (return_call $t))"),
        ("exceptions", "(tag)"),
        ("garbage collection", "(type (struct))"),
        (
            "typed references",
            "(type $f (func)) (func (param (ref $f)))",
        ),
        ("externref", "(func (param externref))"),
        (
            "externref result",
            "(func (result externref) (unreachable))",
        ),
        ("externref local", "(func (local externref))"),
        (
            "externref block",
            "(func (drop (block (result externref) (unreachable))))",
        ),
        (
            "externref select",
            "(func (drop (select (result externref) (unreachable))))",
        ),
        ("externref global", "(global externref (ref.null extern))"),
        ("externref table", "(table 1 externref)"),
        ("externref elements", "(elem externref (ref.null extern))"),
        ("null externref", "(func (drop (ref.null extern)))"),
        (
            "extended constants",
            "(global i32 (i32.add (i32.const 1) (i32.const 2)))",
        ),
        (
            "relaxed SIMD",
            "(func (param v128) (result v128) (f32x4.relaxed_min (local.get 0) (local.get 0)))",
        ),
        (
            "wide arithmetic",
            "(func (param i64) (result i64 i64) (i64.mul_wide_s (local.get 0) (local.get 0)))",
        ),
    ] {
        let e = refused(&gain_with(&[(start, &format!("(module {code}"))]));
        assert_eq!(e.key, "$", "{feature}: {e}");
        assert!(e.expected.contains("valid"), "{feature}: {e}");
    }
    let memory64 = [(
        "(memory (export \"memory\") 2)",
        "(memory (export \"memory\") i64 2)",
    )];
    assert_eq!(fails(&memory64, "$", "").key, "$");

    for (import, found) in [
        ("(import \"env\" \"now\" (func))", "env.now"),
        (
            "(import \"wasi_snapshot_preview1\" \"fd_write\" (func (param i32)))",
            "fd_write",
        ),
        ("(import \"a\" \"b\" (global i32))", "a.b"),
    ] {
        fails(&[(start, &format!("(module {import}"))], "import", found);
    }
}

/// What ABI 1.0 allows beyond WebAssembly 1.0 loads.
#[test]
fn the_allowed_features() {
    let code = r#"(module
      (table 4 funcref) (elem declare func $init)
      (func (param i32 f64) (result i64 i32)
        (i64.extend8_s (i64.const 200)) (i32.trunc_sat_f64_s (local.get 1)))
      (func (result v128) (f64x2.mul (v128.const f64x2 1 2) (v128.const f64x2 3 4)))
      (func (table.set (i32.const 1) (ref.func $init))
        (memory.fill (i32.const 0) (i32.const 0) (i32.const 8))
        (memory.copy (i32.const 0) (i32.const 8) (i32.const 8)))"#;
    load(&gain_with(&[("(module", code)])).unwrap();
}

/// Check 2: the exports and their types, and the start function.
#[test]
fn the_exports_and_the_start_function() {
    fails(&[("(export \"memory\")", "")], "memory", "no memory");
    // each function, and the same with another type
    let process = "(param $n i32) (result i32) (local $i i32)";
    for (name, from, to, found) in [
        (
            "orb_abi",
            "(result i32) (i32.const 0x10000)",
            "(result i64) (i64.const 0x10000)",
            "() -> i64",
        ),
        (
            "orb_init",
            "(param f64 i32)",
            "(param f32 i32)",
            "(f32, i32) -> i32",
        ),
        (
            "orb_layout",
            "(result i32) (i32.const 64)",
            "(result f64) (f64.const 64)",
            "() -> f64",
        ),
        (
            "orb_reset",
            IN_RESET,
            "(result i32) (i32.const 0)",
            "() -> i32",
        ),
        ("orb_controls", "(param i64)", "(param i32)", "(i32) -> ()"),
        (
            "orb_process",
            process,
            &process.replace("(result i32)", "(param i32) (result i32)"),
            "(i32, i32) -> i32",
        ),
    ] {
        let export = format!("(export \"{name}\")");
        fails(&[(&export, "")], name, "no export");
        fails(&[(from, to)], name, found);
        let global = format!("(module (global (export \"{name}\") i32 (i32.const 0))");
        fails(&[(&export, ""), ("(module", &global)], name, "no function");
    }
    let initialize = "(module (func (export \"_initialize\") (param i32))";
    fails(&[("(module", initialize)], "_initialize", "(i32) -> ()");

    let endless = "(module (start $s) (func $s (loop (br 0)))";
    let e = fails(&[("(module", endless)], "start function", "out of fuel");
    assert!(e.found.contains("1000000000"), "{e}");
    let bad = "(module (start $s) (func $s (unreachable))";
    fails(&[("(module", bad)], "start function", "unreachable");
    // without a start function too: a segment that does not fit
    for code in [
        "(module (data (i32.const 0x1ffff) \"ab\")",
        "(module (table 1 funcref) (elem (i32.const 1) $init)",
        "(module (start $s) (func $s (drop (i32.load (i32.const -1))))",
    ] {
        let e = fails(&[("(module", code)], "segments or start function", "bounds");
        assert!(e.expected.starts_with("segments inside"), "{e}");
    }
}

/// The start function runs first, then `_initialize`, then the rest, once each, and none of
/// them again: each looks for the number the one before it left.
#[test]
fn the_order_of_the_calls() {
    let step = |from: u32| {
        format!(
            "(if (i32.ne (global.get $step) (i32.const {from})) (then (unreachable)))
             (global.set $step (i32.const {}))",
            from + 1
        )
    };
    let start = format!(
        "(module (global $step (mut i32) (i32.const 0)) (start $s) (func $s {})
         (func (export \"_initialize\") {})",
        step(0),
        step(1)
    );
    let abi = format!("(result i32) {} (i32.const 0x10000)", step(2));
    let init = format!(
        "(result i32) {} (if (f64.ne (local.get 0) (f64.const 44100)) (then (unreachable)))
         (if (i32.ne (local.get 1) (i32.const 32)) (then (unreachable))) (i32.const 0)",
        step(3)
    );
    let layout = format!("(result i32) {} (i32.const 64)", step(4));
    let reset = format!("{} {IN_RESET}", step(5));
    let controls = format!("{} {IN_CONTROLS}", step(6));
    let mut m = load(&gain_with(&[
        ("(module", &start),
        ("(result i32) (i32.const 0x10000)", &abi),
        ("(result i32) (i32.const 0)", &init),
        ("(result i32) (i32.const 64)", &layout),
        (IN_RESET, &reset),
        (IN_CONTROLS, &controls),
    ]))
    .unwrap();
    common::start(&mut m);
    play(&mut m).unwrap();
}

/// Check 3.
#[test]
fn the_abi_version() {
    for (abi, found) in [
        ("0x10001", "1.1"),
        ("0x20000", "2.0"),
        ("0", "0.0"),
        ("-1", "65535.65535"),
    ] {
        let to = format!("(i32.const {abi})");
        fails(&[("(i32.const 0x10000)", &to)], "orb_abi", found);
    }
    fails(
        &[("(i32.const 0x10000)", "(unreachable)")],
        "orb_abi",
        "unreachable",
    );
}

const INIT: &str = "(param f64 i32) (result i32) (i32.const 0)";

fn init(code: &str) -> String {
    format!("(param f64 i32) (result i32) {code}")
}

/// Check 4: `orb_init`'s result, with the module's text, and its budget.
#[test]
fn a_failed_init() {
    let e = fails(&[(INIT, &init("(i32.const -1)"))], "orb_init", "-1");
    assert_eq!(
        e.found,
        "-1 (this sample rate is not supported): the module's text"
    );
    let e = fails(&[(INIT, &init("(i32.const -100)"))], "orb_init", "-100");
    assert_eq!(e.found, "-100: the module's text");
    // 1 and above are reserved, and good
    load(&gain_with(&[(INIT, &init("(i32.const 1)"))])).unwrap();
    fails(
        &[(INIT, &init("(loop (br 0)) (i32.const 0)"))],
        "orb_init",
        "out of fuel",
    );
    fails(
        &[(INIT, &init("(call $init (f64.const 0) (i32.const 0))"))],
        "orb_init",
        "stack",
    );
}

/// The layout of a failed `orb_init` was never checked: a pointer outside the memory gives the
/// number alone.
#[test]
fn a_failed_init_with_bad_pointers() {
    let number = "-4 (an internal error)";
    let failed = init("(i32.const -4)");
    let found = |layout_at: &str, message: u32| {
        let data = layout([48, 0, 0, 0, 0, 0, message]);
        let to = format!("(result i32) {layout_at}");
        let e = refused(&gain_with(&[
            (INIT, &failed),
            (LAYOUT, &data),
            ("(result i32) (i32.const 64)", &to),
        ]));
        assert_eq!(e.key, "orb_init");
        e.found
    };
    let end = 2 << 16;
    for at in ["-1", "-48", "-4", "0x1ffd4", "0x20000", "0x7fffffff"] {
        assert_eq!(found(&format!("(i32.const {at})"), 0xd00), number, "{at}");
    }
    assert_eq!(found("(unreachable)", 0xd00), number);
    assert_eq!(found("(loop (br 0)) (i32.const 64)", 0xd00), number);
    for message in [0, u32::MAX, u32::MAX - 255, end - 255, end, 1 << 31] {
        assert_eq!(found("(i32.const 64)", message), number, "{message}");
    }
    // the last place that fits: 256 zero bytes, so no text
    assert_eq!(found("(i32.const 64)", end - 256), number);
    assert_eq!(
        found("(i32.const 64)", 0xd00),
        format!("{number}: the module's text")
    );
}

/// A text without an end, with bytes that are not UTF-8 or would turn a terminal around.
#[test]
fn a_hostile_message() {
    let text = format!("(data (i32.const 0xd00) \"{}\")", "a".repeat(300));
    let changes = [
        (INIT, &*init("(i32.const -4)")),
        ("(data (i32.const 0xd00) \"the module's text\")", &text),
    ];
    let e = fails(&changes, "orb_init", "aaa");
    assert_eq!(
        e.found.matches('a').count(),
        255 + "an internal".matches('a').count()
    );
    let text = r#"(data (i32.const 0xd00) "a\ff\0a\e2\80\ae\1b[2Jb")"#;
    let changes = [changes[0], (changes[1].0, text)];
    let e = fails(&changes, "orb_init", "");
    assert!(
        e.found.ends_with("a\u{fffd}\\u{a}\\u{202e}\\u{1b}[2Jb"),
        "{e}"
    );
}

/// Check 5.
#[test]
fn the_layout() {
    // size, audio_in, audio_out, controls, meters, transport, message
    const GOOD: [u32; 7] = [48, 0x400, 0x800, 0xc00, 0xc40, 0xc80, 0xd00];
    let end = 2 << 16;
    let with = |field: usize, value: u32| {
        let mut fields = GOOD;
        fields[field] = value;
        gain_with(&[(LAYOUT, &layout(fields))])
    };
    let fails = |field: usize, value: u32, key: &str, found: &str| {
        let e = refused(&with(field, value));
        assert_eq!(e.key, format!("layout.{key}"), "{e}");
        assert!(e.found.contains(found) || e.expected.contains(found), "{e}");
    };
    fails(0, 0, "size", "at least 48");
    fails(0, 47, "size", "at least 48");
    load(&with(0, 64)).unwrap();
    for (field, name, bytes) in [
        (1, "audio_in", 512),
        (2, "audio_out", 512),
        (3, "controls", 16),
        (4, "meters", 8),
        (5, "transport", 32),
        (6, "message", 256),
    ] {
        if field < 5 {
            fails(field, 0, name, "module.toml declares it");
        } else {
            load(&with(field, 0)).unwrap();
        }
        if name != "message" {
            fails(field, GOOD[field] + 4, name, "a multiple of 8");
        }
        for at in [end - bytes + 8, end, 0xffff_fff8, 0x8000_0000] {
            fails(field, at, name, "inside the memory");
        }
        load(&with(field, end - bytes)).unwrap();
        // over the layout itself, and over another region's last or first bytes
        fails(field, 64, name, "layout");
    }
    fails(2, 0x400 + 504, "audio_out", "do not overlap");
    fails(1, 0x800 - 8, "audio_out", "do not overlap");
    fails(3, 0xc40, "controls", "do not overlap");
    load(&with(6, 0xe01)).unwrap(); // the message needs no alignment
    for (at, found) in [
        ("66", "a multiple of 4"),
        ("0x1fff0", "inside"),
        ("-16", "inside"),
    ] {
        let to = format!("(result i32) (i32.const {at})");
        let e = refused(&gain_with(&[("(result i32) (i32.const 64)", &to)]));
        assert_eq!(e.key, "layout.pointer", "{e}");
        assert!(e.expected.contains(found), "{e}");
    }
    // every input needs room: the third one's buffers would reach the controls
    let host = Host::new().unwrap();
    let mut fields = GOOD;
    (fields[1], fields[2]) = (0x800, 0x4000);
    let inputs = gain_with(&[(LAYOUT, &layout(fields))]);
    host.instance(&manifest(2), &inputs).unwrap();
    let e = host.instance(&manifest(3), &inputs).err().unwrap();
    assert_eq!(e.key, "layout.controls", "{e}");
    // what is not declared is not looked at
    let source = with(1, 0xffff_ffff);
    host.instance(&manifest(0), &source).unwrap();
}

/// The memory and the tables: over the limit at the start the module does not load; `orb_init`
/// may grow them up to it.
#[test]
fn memory_and_table_limits() {
    let memory = |pages: &str| {
        let to = format!("(memory (export \"memory\") {pages})");
        gain_with(&[("(memory (export \"memory\") 2)", &to)])
    };
    load(&memory("256")).unwrap();
    load(&memory("2 65536")).unwrap();
    let e = refused(&memory("257"));
    assert_eq!(
        e.found,
        "memory minimum size of 257 pages exceeds memory limits"
    );
    let table = |code: &str| gain_with(&[("(module", &format!("(module {code}"))]);
    load(&table("(table 10000 funcref)")).unwrap();
    for code in [
        "(table 10001 funcref)",
        "(table 6000 funcref) (table 4001 funcref)",
    ] {
        let e = refused(&table(code));
        assert!(e.found.contains("exceeds table limits"), "{e}");
    }
    // each in orb_init: the result is checked there
    let is = |code: &str, value: i32| {
        format!("(if (i32.ne {code} (i32.const {value})) (then (unreachable)))")
    };
    let grow = |pages: i64| format!("(memory.grow (i32.const {pages}))");
    let fill = |n: i64| format!("(table.grow $t (ref.null func) (i32.const {n}))");
    let small = |n: i64| format!("(table.grow $u (ref.null func) (i32.const {n}))");
    let code = [
        is(&grow(255), -1),
        is(&grow(0xffff_ffff), -1),
        is(&grow(254), 2),
        is(&grow(1), -1),
        is(&grow(0), 256),
        is(&small(6), -1), // its own maximum
        is(&fill(9_989), -1),
        is(&fill(1_000_000), -1),
        is(&fill(9_988), 10),
        is(&small(1), -1),
        "(i32.const 0)".to_string(),
    ]
    .concat();
    load(&gain_with(&[
        (
            "(module",
            "(module (table $t 10 funcref) (table $u 2 5 funcref)",
        ),
        (INIT, &init(&code)),
    ]))
    .unwrap();
}

/// After `orb_init` nothing grows, and that is no fault. The gain shows each result. The fuel of
/// a `table.grow` is one unit per element it asks for, also when it is refused.
#[test]
fn growing_after_init() {
    for (grow, end) in [
        ("(memory.grow (i32.const 1))", None),
        ("(memory.grow (i32.const -1))", None),
        ("(table.grow $t (ref.null func) (i32.const 1))", None),
        ("(table.grow $t (ref.null func) (i32.const 600000))", None),
        (
            "(table.grow $t (ref.null func) (i32.const -1))",
            Some(ExtFault::OutOfFuel),
        ),
    ] {
        let code = format!("(global.set $gain (f64.convert_i32_s {grow})) {IN_PROCESS}");
        let mut m = load(&gain_with(&[
            ("(module", "(module (table $t 1 funcref)"),
            (IN_PROCESS, &code),
        ]))
        .unwrap();
        start(&mut m);
        for _ in 0..3 {
            let first = play(&mut m).map(|out| out[0]);
            assert_eq!(first, end.map_or(Ok([-0.5, 0.5]), Err), "{grow}");
        }
    }
}

/// Every way to break off in a call is a fault, with its cause and the module's text, and the
/// process goes on.
#[test]
fn faults() {
    let trap = |cause: &str| (ExtFault::Trap, Some(cause.to_string()));
    let cases = [
        (
            "(drop (f64.load (i32.const 0x1fffc)))",
            trap("out of bounds memory access"),
        ),
        (
            "(drop (f64.load offset=0xffffffff (i32.const -1)))",
            trap("out of bounds memory access"),
        ),
        (
            "(memory.fill (i32.const 0x1ffff) (i32.const 0) (i32.const 2))",
            trap("out of bounds memory access"),
        ),
        (
            "(unreachable)",
            trap("wasm `unreachable` instruction executed"),
        ),
        ("(drop (call $deep))", trap("call stack exhausted")),
        (
            "(drop (i32.div_u (i32.const 1) (i32.const 0)))",
            trap("integer divide by zero"),
        ),
        (
            "(drop (i32.trunc_f64_s (f64.const nan)))",
            trap("invalid conversion to integer"),
        ),
        (
            "(call_indirect (type $f) (i32.const 1))",
            trap("uninitialized element"),
        ),
        (
            "(call_indirect (type $f) (i32.const 9))",
            trap("undefined element: out of bounds table access"),
        ),
        (
            "(call_indirect (type $f) (i32.const 0))",
            trap("indirect call type mismatch"),
        ),
        (
            "(loop (br 0))",
            (
                ExtFault::OutOfFuel,
                Some("all fuel consumed by WebAssembly".to_string()),
            ),
        ),
        ("(return (i32.const -4))", (ExtFault::Returned(-4), None)),
        (
            "(return (i32.const -2147483648))",
            (ExtFault::Returned(i32::MIN), None),
        ),
    ];
    let deep = "(module (type $f (func)) (table 2 funcref) (elem (i32.const 0) $deep)
      (func $deep (result i32) (i32.add (i32.const 1) (call $deep)))";
    let host = Host::new().unwrap();
    for (code, (fault, cause)) in cases {
        let code = format!("{code} {IN_PROCESS}");
        let wasm = gain_with(&[("(module", deep), (IN_PROCESS, &code)]);
        let mut m = host.instance(&manifest(1), &wasm).unwrap();
        let note = m.fault_note();
        start(&mut m);
        assert_eq!(note.read(), None);
        // on another thread, as the audio thread is
        let ends = std::thread::spawn(move || {
            Host::prepare_audio_thread();
            let first = play(&mut m).err();
            // it is not called again, whatever the rack does
            (first, play(&mut m).err(), m.reset().err())
        });
        let ends = ends.join().unwrap();
        assert_eq!(ends, (Some(fault), Some(fault), Some(fault)), "{code}");
        let text = note.read().unwrap();
        assert_eq!(text.cause, cause, "{code}");
        assert_eq!(text.message.as_deref(), Some("the module's text"));
    }
    // 1 and above are taken as 0
    let mut m = load(&gain_doing(
        "(if (i32.const 1) (then (return (i32.const 7))))",
    ))
    .unwrap();
    start(&mut m);
    play(&mut m).unwrap();

    for (at, name) in [(IN_RESET, "reset"), (IN_CONTROLS, "controls")] {
        let mut m = load(&gain_with(&[(at, "(loop (br 0))")])).unwrap();
        let result = match name {
            "reset" => m.reset(),
            _ => m.reset().and_then(|()| m.controls(&[1.0, 1.0], 3)),
        };
        assert_eq!(result, Err(ExtFault::OutOfFuel), "{name}");
    }
}

/// Bulk memory is charged by the byte before the work: 16 MiB do not fit in a call's fuel, and
/// not a byte is written. (A later wasmtime could change its cost table.)
#[test]
fn bulk_memory_costs_its_bytes() {
    let memory = (
        "(memory (export \"memory\") 2)",
        "(memory (export \"memory\") 256)",
    );
    // the first byte that would change is in the message
    for bulk in [
        "(memory.fill (i32.const 0xd00) (i32.const 0x21) (i32.const 0xfff300))",
        "(memory.copy (i32.const 0xd00) (i32.const 0xd01) (i32.const 0xfff2ff))",
    ] {
        for at in [IN_PROCESS, IN_RESET] {
            let code = format!("{bulk} {at}");
            let mut m = load(&gain_with(&[memory, (at, &code)])).unwrap();
            let note = m.fault_note();
            let result = m.reset().and_then(|()| {
                m.controls(&[1.0, 1.0], 3)?;
                play(&mut m).map(|_| ())
            });
            assert_eq!(result, Err(ExtFault::OutOfFuel), "{bulk}");
            let text = note.read().unwrap().message.unwrap();
            assert_eq!(text, "the module's text", "{bulk} wrote");
        }
    }
    // what fits, works: 2 MB less some in a reset, 600 KB in a block of 32 frames
    for (at, n, ok) in [
        (IN_RESET, 1_990_000, true),
        (IN_RESET, 2_000_000, false),
        (IN_PROCESS, 640_000, true),
        (IN_PROCESS, 650_000, false),
    ] {
        let code = format!("(memory.fill (i32.const 0x4000) (i32.const 0) (i32.const {n})) {at}");
        let mut m = load(&gain_with(&[memory, (at, &code)])).unwrap();
        let result = m.reset().and_then(|()| {
            m.controls(&[1.0, 1.0], 3)?;
            play(&mut m).map(|_| ())
        });
        assert_eq!(result.is_ok(), ok, "{n}");
    }
}

/// In the rack: a module whose sample is not finite is stopped by the rack, and the audio goes
/// on dry.
#[test]
fn in_the_rack() {
    let nan = "(if (f64.gt (f64.load (i32.const 0x400)) (f64.const 0.4))
      (then (f64.store (i32.const 0x400) (f64.const nan))))";
    for (code, fault) in [
        ("(nop)", None),
        (nan, Some(ExtFault::NotFinite)),
        ("(unreachable)", Some(ExtFault::Trap)),
    ] {
        let mut s = RackSettings {
            active: true,
            ..RackSettings::default()
        };
        let panel = ExtSettings::new(true, &[1.0, 1.0]);
        let place = s.insert_ext(info(1).shape, panel, 0).unwrap().module;
        let slot = place.inst as usize;
        let mut ext = ExtSlots::default();
        let module = load(&gain_doing(code)).unwrap();
        ext[slot] = Some(ExtSlot::new(&info(1), Box::new(module)).unwrap());
        let mut rack = MasterRack::with_ext(s, ext).unwrap();
        let (mut l, mut r) = ([0.5f32; 1024], [0.5f32; 1024]);
        rack.process_stereo(&mut l, &mut r);
        let status = rack.meters.modules.ext[slot].status;
        let reason = match status {
            ExtStatus::Stopped(stop) => Some(stop.reason),
            _ => None,
        };
        assert_eq!(reason, fault.map(ExtReason::Fault), "{code}");
        assert!(l.iter().chain(&r).all(|x| x.is_finite()));
        assert!(l[1000] != 0.0);
    }
}

/// A module's files are read as they are when it is loaded, and a refused one is remembered.
#[test]
fn loading_from_the_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("acme.tapedelay");
    std::fs::create_dir_all(dir.join("parts")).unwrap();
    for file in [
        "module.toml",
        "panel.svg",
        "LICENSE",
        "dsp.wasm",
        "parts/tone_body.svg",
        "parts/tone_pointer.svg",
    ] {
        std::fs::copy(Path::new(FIXTURE).join(file), dir.join(file)).unwrap();
    }
    let entry = read_module(&dir);
    let m = entry.checked().unwrap();
    let host = Host::new().unwrap();
    host.load(&m).unwrap();
    std::fs::write(dir.join("dsp.wasm"), "not wasm").unwrap();
    let first = host.load(&m).err().unwrap();
    assert_eq!(host.load(&m).err().unwrap(), first);
    std::fs::remove_file(dir.join("dsp.wasm")).unwrap();
    assert_eq!(host.load(&m).err().unwrap().found, "no file");
    // a load that the caller need not wait for
    let host = Arc::new(host);
    let long = Duration::from_secs(60);
    let mut loading = host.begin(&m);
    let e = loading.wait(long).unwrap().err().unwrap();
    assert_eq!(e.found, "no file");
    assert!(loading.poll().is_none(), "given once");
    std::fs::copy(Path::new(FIXTURE).join("dsp.wasm"), dir.join("dsp.wasm")).unwrap();
    let mut good = host.begin(&m).wait(long).unwrap().unwrap();
    good.reset().unwrap();
    // the start function uses the whole budget: nobody waits, and the thread ends by itself
    let endless = "(module (start $s) (func $s (loop (br 0)))";
    let endless = gain_with(&[("(module", endless)]);
    std::fs::write(dir.join("dsp.wasm"), &endless).unwrap();
    let mut loading = host.begin(&m);
    assert!(loading.poll().is_none());
    drop(loading);
    let end = Instant::now() + long;
    while Arc::strong_count(&host) > 1 {
        assert!(Instant::now() < end, "the thread goes on");
        std::thread::sleep(Duration::from_millis(5));
    }
    // several threads that need the same module get one each
    let wasm = gain_with(&[]);
    let manifest = manifest(1);
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| host.instance(&manifest, &wasm).unwrap());
        }
    });
}
