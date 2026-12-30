//! Modules made to be expensive to load (docs/third_party_modules.md 3.1): over the limits they are
//! refused before anything is compiled; the largest ones that pass are measured by hand with
//! `cargo test --release -p orb-modules --features host --test host_compile -- --ignored
//! --nocapture --test-threads 1` (the variable `CASE` names one of them).

mod common;

use std::time::Instant;

use common::{gain_with, manifest, refused};
use orb_modules::host::Host;
use orb_modules::host::settings::{MAX_FUNCTION_BYTES, MAX_FUNCTIONS, MAX_LOCALS};

fn leb(mut n: usize) -> Vec<u8> {
    let mut out = vec![];
    loop {
        let low = (n & 0x7f) as u8;
        n >>= 7;
        if n == 0 {
            out.push(low);
            return out;
        }
        out.push(low | 0x80);
    }
}

fn section(id: u8, count: usize, body: &[u8]) -> Vec<u8> {
    let count = leb(count);
    let size = leb(count.len() + body.len());
    [&[id][..], &size, &count, body].concat()
}

const MAGIC: &[u8] = b"\0asm\x01\0\0\0";
const I32: u8 = 0x7f;

/// A module of `n` functions of `params` i32 parameters and as many results, with this body and
/// so many i32 locals. All of them are in a table, so none is left out. It has a memory.
fn module(n: usize, params: usize, locals: usize, body: &[u8]) -> Vec<u8> {
    let values = [leb(params), vec![I32; params]].concat();
    let ty = [&[0x60][..], &values, &values].concat();
    let code = [&[1][..], &leb(locals), &[I32], body, &[0x0b]].concat();
    let one = [leb(code.len()), code].concat();
    let indices: Vec<u8> = (0..n).flat_map(leb).collect();
    let elements = [&[0, 0x41, 0, 0x0b][..], &leb(n), &indices].concat();
    let table = [vec![0x70, 0], leb(n)].concat();
    [
        MAGIC.to_vec(),
        section(1, 1, &ty),
        section(3, n, &vec![0; n]),
        section(4, 1, &table),
        section(5, 1, &[0, 1]),
        section(9, 1, &elements),
        section(10, n, &one.repeat(n)),
    ]
    .concat()
}

/// A module that is only these sections.
fn bare(sections: &[Vec<u8>]) -> Vec<u8> {
    [MAGIC.to_vec(), sections.concat()].concat()
}

fn times(n: usize, bytes: &[u8]) -> Vec<u8> {
    bytes.repeat(n)
}

/// Why the module does not load: every one of them lacks the exports, which are checked after
/// the compile.
fn load(wasm: &[u8]) -> String {
    let host = Host::new().unwrap();
    let e = host.instance(&manifest(1), wasm).err().unwrap();
    format!("{}: {}", e.key, e.found)
}

const COMPILED: &str = "memory: no memory";
const MOST: usize = MAX_FUNCTIONS as usize;
const TOO_MUCH_WORK: &str = "units of work";

/// A function that keeps `n` values alive over `blocks` blocks.
fn alive(n: usize, blocks: usize) -> Vec<u8> {
    let block = [0x20, 0, 0x04, 0x40, 0x41, 2, 0x21, 0, 0x0b];
    [
        times(n, &[0x41, 1]),
        times(blocks, &block),
        times(n, &[0x1a]),
    ]
    .concat()
}

/// `n` times an instruction that takes the result of the one before.
fn chain(n: usize, op: &[u8]) -> Vec<u8> {
    [&[0x20, 0][..], &times(n, op), &[0x1a]].concat()
}

/// An assignment to each of the locals.
fn assign(locals: usize) -> Vec<u8> {
    let one = |i| [&[0x20][..], &leb(i), &[0x41, 1, 0x6a, 0x21], &leb(i)].concat();
    (0..locals).flat_map(one).collect()
}

/// `depth` loops in each other around an assignment to every local.
fn loops(depth: usize, locals: usize) -> Vec<u8> {
    let end = times(depth, &[0x20, 0, 0x0d, 0, 0x0b]);
    [times(depth, &[0x03, 0x40]), assign(locals), end].concat()
}

/// A block that changes every local and is left in `n` places, each time with another value of
/// one of them; then all are read.
fn exits(locals: usize, n: usize) -> Vec<u8> {
    let mut b = [vec![0x02, 0x40], assign(locals)].concat();
    for i in 0..n {
        let i = leb(i % locals);
        b.extend(
            [
                &[0x20][..],
                &i,
                &[0x41, 1, 0x6a, 0x21],
                &i,
                &[0x20, 0, 0x0d, 0],
            ]
            .concat(),
        );
    }
    [b, vec![0x0b], assign(locals)].concat()
}

/// `n` br_tables in `depth` blocks, each to all of them, with every local changed before.
fn table(locals: usize, depth: usize, n: usize) -> Vec<u8> {
    let targets: Vec<u8> = (0..=depth).flat_map(leb).collect();
    let one = [
        vec![0x02, 0x40],
        assign(locals),
        vec![0x20, 0, 0x0e],
        leb(depth),
        targets,
        vec![0x0b],
    ];
    let end = [vec![0x0b], assign(1)].concat();
    [
        times(depth, &[0x02, 0x40]),
        times(n, &one.concat()),
        times(depth, &end),
        assign(locals),
    ]
    .concat()
}

/// `n` function types that differ: the parameters are the bits of a number.
fn types(n: u32) -> Vec<u8> {
    let one = |i: u32| {
        let bits = (0..20).map(move |b| if i >> b & 1 == 1 { I32 } else { 0x7e });
        [0x60, 20].into_iter().chain(bits).chain([0])
    };
    (0..n).flat_map(one).collect()
}

/// `n` calls of a function that takes and gives `values`.
fn calls(values: usize, n: usize) -> Vec<u8> {
    [times(values, &[0x41, 0]), times(n, &[0x10, 0])].concat()
}

#[test]
fn over_the_limits() {
    let nop = &[0x01][..];
    for (wasm, found) in [
        (vec![0; 9 << 20], "bytes"),
        (
            bare(&[section(1, 300_000, &types(300_000))]),
            "300000 types",
        ),
        (
            bare(&[
                section(5, 1, &[0, 1]),
                section(11, 100_000, &[0, 0x41, 0, 0x0b, 0].repeat(100_000)),
            ]),
            "100000 data segments",
        ),
        (module(MOST + 1, 0, 1, nop), "20001 functions"),
        (
            module(1, 0, MAX_LOCALS as usize + 1, nop),
            "function 0: 2001 locals",
        ),
        (
            module(1, 0, 1, &times(MAX_FUNCTION_BYTES, nop)),
            "function 0: 1310",
        ),
        // small files that a compiler would work on for minutes or hours
        (module(MOST, 0, 2000, nop), TOO_MUCH_WORK),
        (
            module(1, 0, 2000, &loops(400, 2000)),
            "compile the function",
        ),
        (module(20, 0, 2000, &loops(10_000, 2000)), TOO_MUCH_WORK),
        (module(30, 0, 1, &loops(18_000, 1)), TOO_MUCH_WORK),
        (module(20, 0, 1, &alive(9_000, 9_000)), TOO_MUCH_WORK),
        (module(100, 1000, 1, &calls(1000, 20_000)), TOO_MUCH_WORK),
        (
            module(60, 0, 1, &chain(40_000, &[0x28, 2, 0])),
            TOO_MUCH_WORK,
        ),
    ] {
        let start = Instant::now();
        let e = load(&wasm);
        assert!(e.contains(found), "{e}");
        // (in a debug build too: nothing was compiled)
        assert!(start.elapsed().as_secs() < 60, "{e}");
    }
}

/// Deep nesting and long chains do not overflow the compiler's stack.
#[test]
fn deep_functions_compile() {
    let n = 5_000;
    let nested = [times(n, &[0x02, 0x40]), times(n, &[0x0b])].concat();
    let left = chain(n, &[0x20, 0, 0x6a]);
    let right = [times(n, &[0x20, 0]), times(n - 1, &[0x6a]), vec![0x1a]].concat();
    for body in [nested, left, right] {
        assert_eq!(load(&module(1, 0, 1, &body)), COMPILED);
    }
}

/// A start function that uses its whole budget in loads that each miss the cache, the slowest
/// loop known for its fuel (docs/third_party_modules.md 2.3).
#[test]
#[ignore = "a measurement of some minutes"]
fn the_longest_start() {
    // a permutation of 2^18 cache lines with one cycle, then the loads
    let code = r#"(module (start $s) (func $s (local i32 i32)
          (loop
            (local.set 1 (i32.and (i32.add (i32.mul (local.get 0) (i32.const 1664525))
              (i32.const 1013904223)) (i32.const 262143)))
            (i32.store (i32.shl (local.get 0) (i32.const 6))
              (i32.shl (local.get 1) (i32.const 6)))
            (local.set 0 (i32.add (local.get 0) (i32.const 1)))
            (br_if 0 (i32.lt_u (local.get 0) (i32.const 262144))))
          (local.set 0 (i32.const 0))
          (loop (local.set 0 (i32.load (i32.load (i32.load (i32.load
            (i32.load (i32.load (i32.load (i32.load (local.get 0)))))))))) (br 0)))"#;
    let memory = "(memory (export \"memory\") 256)";
    let wasm = gain_with(&[
        ("(module", code),
        ("(memory (export \"memory\") 2)", memory),
    ]);
    let start = Instant::now();
    let e = refused(&wasm);
    println!("{:.1} s: {e}", start.elapsed().as_secs_f64());
    assert_eq!(e.key, "start function");
}

/// The largest modules the limits let through.
#[test]
#[ignore = "a measurement of some minutes"]
fn the_slowest_compiles() {
    let full = |unit: &[u8]| (MAX_FUNCTION_BYTES - 100) / unit.len();
    let locals_add = [0x20, 0, 0x41, 1, 0x6a, 0x21, 0];
    let load_i32 = [0x28, 2, 0];
    let nest = |n| [times(n, &[0x02, 0x40]), times(n, &[0x0b])].concat();
    // parameters, locals and the body: of as many functions as the limits let be
    let functions = [
        ("functions of nothing", 0, 1, vec![]),
        ("functions of 700 locals", 0, 700, vec![]),
        ("nested blocks", 0, 1, nest(full(&[0; 3]))),
        ("nested loops", 0, 1, loops(700, 1)),
        ("nested loops, 200 locals", 0, 200, loops(500, 200)),
        ("nested loops, 2000 locals", 0, 2000, loops(120, 2000)),
        ("additions", 0, 1, times(full(&locals_add), &locals_add)),
        ("loads", 0, 1, chain(full(&load_i32), &load_i32)),
        (
            "divisions",
            0,
            1,
            chain(full(&[0; 4]), &[0x41, 0xe7, 0, 0x6d]),
        ),
        (
            "conversions",
            0,
            1,
            chain(full(&[0; 3]), &[0xb7, 0x9f, 0xaa]),
        ),
        ("values alive over blocks", 0, 1, alive(2_000, 2_000)),
        ("many blocks", 0, 1, alive(10, 14_000)),
        ("calls of 8 values", 8, 1, calls(8, 30_000)),
        ("calls of 100 values", 100, 1, calls(100, 2_900)),
        ("calls of 1000 values", 1000, 1, calls(1000, 300)),
        ("exits, 200 locals", 0, 200, exits(200, 8_000)),
        ("br_table, 200 locals", 0, 200, table(200, 100, 60)),
    ];
    let segment = [&[0, 0x41, 0, 0x0b, 16][..], &[0; 16]].concat();
    let long = [&[0x41, 0, 0x0b][..], &leb(9_000), &[0; 9_000]].concat();
    let long = [vec![0], long].concat();
    let names = (0..900_000).flat_map(|i: u32| {
        let name = format!("{i:x}");
        [leb(name.len()), name.into_bytes(), vec![3, 0]].concat()
    });
    let global = [I32, 0, 0x41, 0, 0x0b];
    let others = [
        ("5000 types", bare(&[section(1, 5_000, &types(5_000))])),
        (
            "5000 data segments",
            bare(&[
                section(5, 1, &[0, 1]),
                section(11, 5_000, &segment.repeat(5_000)),
            ]),
        ),
        (
            "8 million table elements",
            bare(&[
                section(1, 1, &[0x60, 0, 0]),
                section(3, 1, &[0]),
                section(4, 1, &[&[0x70, 0][..], &leb(9_000)].concat()),
                section(9, 900, &long.repeat(900)),
                section(10, 1, &[2, 0, 0x0b]),
            ]),
        ),
        (
            "900000 exports",
            bare(&[
                section(6, 1, &global),
                section(7, 900_000, &names.collect::<Vec<_>>()),
            ]),
        ),
        (
            "1000000 globals",
            bare(&[section(6, 1_000_000, &global.repeat(1_000_000))]),
        ),
    ];
    let measure = |name: &str, wasm: &[u8]| {
        let start = Instant::now();
        let e = load(wasm);
        let (time, size) = (start.elapsed().as_secs_f64(), wasm.len());
        println!("{name}: {size} bytes, {time:.2} s: {e}");
        e
    };
    let only = std::env::var("CASE").unwrap_or_default();
    for (name, wasm) in others {
        if only.is_empty() || name == only {
            assert_eq!(measure(name, &wasm), COMPILED);
        }
    }
    for (name, params, locals, body) in functions {
        if !only.is_empty() && name != only {
            continue;
        }
        let mut n = (8 << 20) / (body.len() + 20);
        let mut e = String::new();
        while e != COMPILED {
            n = (n * 9 / 10).min(MOST);
            assert!(n > 0, "{name}: {e}");
            let wasm = module(n, params, locals, &body);
            e = measure(&format!("{name} x {n}"), &wasm);
            if n == MOST {
                n -= 1;
            }
        }
    }
}
