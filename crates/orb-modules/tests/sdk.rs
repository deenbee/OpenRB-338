//! Modules written with orb-module-sdk, from their source to the host: the two of
//! `examples/modules`, and the one that the kit's README builds step by step, taken from its text.
//!
//! They are built here with cargo for `wasm32-unknown-unknown`. Without that target the tests skip
//! with a message (`rustup target add wasm32-unknown-unknown`); nothing else in the workspace
//! needs it.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;

use common::block;
use orb_engine::master_rack::{ExtFault, ExtIo, ExtModule, ExtTransport, SLICE, StereoBuf};
use orb_modules::host::{Host, Instance};
use orb_modules::license::check_free;
use orb_modules::manifest::PartKind;
use orb_modules::{DirSource, Module, ModulesDir, Registry, scan};

const TARGET: &str = "wasm32-unknown-unknown";
const README: &str = include_str!("../../orb-module-sdk/README.md");

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Whether this Rust can build for WebAssembly.
fn has_target() -> bool {
    static FOUND: OnceLock<bool> = OnceLock::new();
    *FOUND.get_or_init(|| {
        let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
        let out = Command::new(rustc)
            .args(["--print", "target-libdir", "--target", TARGET])
            .output()
            .unwrap();
        let dir = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let found = out.status.success() && Path::new(&dir).is_dir();
        if !found {
            println!("SKIPPED: no {TARGET} (rustup target add {TARGET})");
        }
        found
    })
}

/// The build's own folder, so that it does not wait for the one of this test.
fn target_dir() -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join("sdk")
}

/// cargo in the crate `dir`. Offline: every crate it needs is one of the workspace's too.
fn cargo(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO"))
        .args(args)
        .arg("--offline")
        .current_dir(dir)
        .env("CARGO_TARGET_DIR", target_dir())
        .env("CARGO_TERM_COLOR", "never")
        .output()
        .unwrap()
}

fn text(out: &Output) -> String {
    let [a, b] = [&out.stdout, &out.stderr].map(|x| String::from_utf8_lossy(x).into_owned());
    a + &b
}

/// Builds the crate `dir` as the README says, and gives its WebAssembly.
fn build(dir: &Path, name: &str) -> Vec<u8> {
    let out = cargo(dir, &["build", "--release", "--target", TARGET]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(!text(&out).contains("warning"), "{}", text(&out));
    let file = format!("{TARGET}/release/{name}.wasm");
    fs::read(target_dir().join(file)).unwrap()
}

/// A modules folder with the crate `dir` in it as the module `id`, and what a scan finds.
fn installed(dir: &Path, id: &str, wasm: &[u8]) -> (tempfile::TempDir, Registry) {
    let modules = tempfile::tempdir().unwrap();
    let to = modules.path().join(id);
    fs::create_dir(&to).unwrap();
    fs::write(to.join("dsp.wasm"), wasm).unwrap();
    for name in ["module.toml", "LICENSE", "panel.svg"] {
        if dir.join(name).exists() {
            fs::copy(dir.join(name), to.join(name)).unwrap();
        }
    }
    for folder in ["parts", "presets"] {
        let Ok(files) = fs::read_dir(dir.join(folder)) else {
            continue;
        };
        fs::create_dir(to.join(folder)).unwrap();
        for file in files.map(|f| f.unwrap()) {
            fs::copy(file.path(), to.join(folder).join(file.file_name())).unwrap();
        }
    }
    let registry = scanned(modules.path());
    (modules, registry)
}

fn scanned(folder: &Path) -> Registry {
    scan(&ModulesDir {
        path: folder.to_path_buf(),
        source: DirSource::Option,
    })
    .unwrap()
}

/// The module without a single problem, with its presets read and its license free.
fn good<'a>(registry: &'a Registry, id: &str, wasm: &[u8]) -> Module<'a> {
    let entry = &registry.modules()[0];
    assert_eq!(entry.all_problems(), []);
    let m = registry.get(id).unwrap();
    assert_eq!(check_free(&m.manifest().license), Ok(()));
    let license = fs::read_to_string(m.dir().join("LICENSE")).unwrap();
    assert!(license.contains("GNU GENERAL PUBLIC LICENSE"));
    assert!(wasm.len() < 100_000, "{} bytes", wasm.len());
    // A panic's text names files: none of them is a place of this computer.
    let shown = String::from_utf8_lossy(wasm);
    for place in [
        "Users",
        "home/",
        env!("CARGO_MANIFEST_DIR"),
        "crates/",
        "crates\\",
    ] {
        assert!(!shown.contains(place), "{place} in {id}");
    }
    m
}

/// Xorshift noise.
fn noise(n: usize) -> Vec<[f64; 2]> {
    let mut s = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        s as i64 as f64 / i64::MAX as f64
    };
    (0..n).map(|_| [next(), next()]).collect()
}

fn largest_difference(a: &[[f64; 2]], b: &[[f64; 2]]) -> f64 {
    assert_eq!(a.len(), b.len());
    let both = a.iter().flatten().zip(b.iter().flatten());
    both.map(|(a, b)| (a - b).abs()).fold(0.0, f64::max)
}

/// Runs `input` from a reset, in blocks of `sizes` in turn, with `controls` set from the frames
/// they are given with. The meter's values come with the audio.
fn run(
    m: &mut Instance,
    input: &[[f64; 2]],
    sizes: &[usize],
    controls: &[(usize, Vec<f64>)],
) -> (Vec<[f64; 2]>, Vec<f64>) {
    m.reset().unwrap();
    let (mut out, mut meters) = (vec![[0.0; 2]; input.len()], Vec::new());
    let (mut at, mut sizes) = (0, sizes.iter().cycle());
    let mut controls = controls.iter().peekable();
    while at < input.len() {
        while let Some((_, values)) = controls.next_if(|(from, _)| *from <= at) {
            m.controls(values, (1 << values.len()) - 1).unwrap();
        }
        // a block ends where the controls change
        let next = controls.peek().map_or(input.len(), |(from, _)| *from);
        let end = (at + sizes.next().unwrap()).min(next).min(input.len());
        let mut meter = [0.0];
        block(m, &input[at..end], &mut out[at..end], &mut meter).unwrap();
        meters.push(meter[0]);
        at = end;
    }
    (out, meters)
}

#[test]
fn the_tape_delay_is_the_documents() {
    if !has_target() {
        return;
    }
    let dir = repository().join("examples/modules/acme.tapedelay");
    let wasm = build(&dir, "tapedelay");
    let (_folder, registry) = installed(&dir, "acme.tapedelay", &wasm);
    let m = good(&registry, "acme.tapedelay", &wasm);
    assert!(m.art().panel.is_some());
    assert_eq!(m.art().parts.len(), 2);
    let (presets, problems) = m.load_presets();
    let names: Vec<&str> = presets.iter().map(|p| p.name.as_str()).collect();
    assert_eq!((names, problems), (vec!["Dub", "Slapback"], vec![]));

    // The same ports, controls and meters as the module without the SDK, whose code is 3.6's.
    let fixtures = scanned(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures"));
    let old = fixtures.get("acme.tapedelay").unwrap();
    assert_eq!(m.manifest(), old.manifest());

    let host = Host::new().unwrap();
    let (mut ours, mut theirs) = (host.load(&m).unwrap(), host.load(&old).unwrap());
    // The defaults, everything moved, FREEZE on and off, and both ends of TIME.
    let settings = [
        (0, vec![350.0, 0.4, 5000.0, 0.3, 0.0]),
        (40_000, vec![20.0, 0.95, 16_000.0, 1.0, 0.0]),
        (80_000, vec![333.3, 0.95, 500.0, 0.7, 1.0]),
        (120_000, vec![2000.0, 0.6, 1234.5, 0.5, 0.0]),
        (300_000, vec![20.0, 0.0, 9000.0, 0.0, 0.0]),
        (310_000, vec![61.7, 0.9, 9000.0, 1.0, 0.0]),
    ];
    let mut input = noise(400_000);
    // Full scale, then a quiet end for the tail.
    input[200_000..].iter_mut().for_each(|x| *x = [0.0; 2]);
    input[305_000] = [1.0, -1.0];
    // Twice, so that a reset is in it.
    for sizes in [&[SLICE][..], &[7, 1, 25, 32, 3]] {
        let (a, meters) = run(&mut ours, &input, sizes, &settings);
        let (b, wanted) = run(&mut theirs, &input, sizes, &settings);
        let difference = largest_difference(&a, &b);
        println!("blocks of {sizes:?}: largest difference {difference:e}");
        assert!(difference <= 1e-9);
        let most = meters.iter().zip(&wanted).map(|(a, b)| (a - b).abs());
        assert!(most.fold(0.0, f64::max) <= 1e-9);
        assert!(a.iter().flatten().any(|x| x.abs() > 0.5));
    }
    // Any blocks, the same samples.
    let (whole, _) = run(&mut ours, &input, &[SLICE], &settings);
    let (cut, _) = run(&mut ours, &input, &[5, 32, 1], &settings);
    assert!(largest_difference(&whole, &cut) <= 1e-9);
}

/// One block with the song at `ticks`.
fn play(m: &mut Instance, x: f64, frames: usize, ticks: f64) -> StereoBuf {
    let mut out = [[[0.0; SLICE]; 2]];
    m.process(&mut ExtIo {
        frames,
        inputs: &[&[[x; SLICE]; 2]],
        outputs: &mut out,
        meters: &mut [],
        transport: ExtTransport {
            playing: true,
            tempo: 125.0,
            ticks,
        },
    })
    .unwrap();
    out[0]
}

#[test]
fn the_tremolo_needs_no_drawing() {
    if !has_target() {
        return;
    }
    let dir = repository().join("examples/modules/acme.tremolo");
    for name in ["panel.svg", "parts"] {
        assert!(!dir.join(name).exists());
    }
    let wasm = build(&dir, "tremolo");
    let (_folder, registry) = installed(&dir, "acme.tremolo", &wasm);
    let m = good(&registry, "acme.tremolo", &wasm);
    // orb lays it out: no part, no height, no art
    assert!(m.manifest().panel.parts.is_empty() && m.manifest().panel.height.is_none());
    assert!(m.art().panel.is_none() && m.art().parts.is_empty());

    let mut m = Host::new().unwrap().load(&m).unwrap();
    // an eighth, all the way down, no PAN: 96 ticks, so 48 is the softest place
    let step = 125.0 * 192.0 / (60.0 * 44_100.0);
    let mut sound = |sizes: &[usize]| {
        m.reset().unwrap();
        m.controls(&[2.0, 1.0, 0.0], 0b111).unwrap();
        let mut out = Vec::new();
        for n in sizes.iter().cycle() {
            let ticks = out.len() as f64 * step;
            out.extend_from_slice(&play(&mut m, 1.0, *n, ticks)[0][..*n]);
            if out.len() >= 21_168 {
                return out;
            }
        }
        out
    };
    let whole = sound(&[SLICE]);
    assert!(whole[0] > 0.999 && whole[5292] < 0.01 && whole[10_584] > 0.99);
    let cut = sound(&[1, 32, 9]);
    let difference = whole.iter().zip(&cut).map(|(a, b)| (a - b).abs());
    assert!(difference.fold(0.0, f64::max) <= 1e-9);
}

/// The code block of the README after `after`.
fn code(after: &str) -> &'static str {
    let from = README.find(after).unwrap_or_else(|| panic!("no {after:?}"));
    let rest = &README[from..];
    let start = rest.find("\n```").unwrap() + 4;
    let start = start + rest[start..].find('\n').unwrap() + 1;
    let end = start + rest[start..].find("\n```").unwrap() + 1;
    &rest[start..end]
}

/// The README's module, written into an empty folder as the README says, with one text changed.
/// The kit is where this repository is, not beside it; and the versions of the crates are the
/// workspace's, so that nothing is downloaded.
fn from_the_readme(change: Option<(&str, &str)>) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let sdk = repository().join("crates/orb-module-sdk");
    let sdk = sdk.canonicalize().unwrap().display().to_string();
    let sdk = sdk.trim_start_matches(r"\\?\").replace('\\', "/");
    fs::create_dir(dir.path().join("src")).unwrap();
    let mut changed = change.is_none();
    for (step, file) in [
        ("**3. `Cargo.toml`.**", "Cargo.toml"),
        ("**4. `module.toml`.**", "module.toml"),
        ("**5. `src/lib.rs`.**", "src/lib.rs"),
    ] {
        let mut text = code(step).to_string();
        if file == "Cargo.toml" {
            let path = "../OpenRB-338/crates/orb-module-sdk";
            assert!(text.contains(path));
            text = text.replace(path, &sdk);
        }
        if let Some((from, to)) = change
            && text.contains(from)
        {
            text = text.replacen(from, to, 1);
            changed = true;
        }
        fs::write(dir.path().join(file), text).unwrap();
    }
    assert!(changed, "{change:?}");
    fs::copy(repository().join("LICENSE"), dir.path().join("LICENSE")).unwrap();
    fs::copy(
        repository().join("Cargo.lock"),
        dir.path().join("Cargo.lock"),
    )
    .unwrap();
    dir
}

/// One test, because its crates have one name and so one place in the build's folder.
#[test]
fn the_readme_is_true() {
    if !has_target() {
        return;
    }
    // The commands are the README's.
    for command in [
        "rustup target add wasm32-unknown-unknown",
        "cargo test",
        "cargo build --release --target wasm32-unknown-unknown",
        "cp target/wasm32-unknown-unknown/release/drive.wasm dsp.wasm",
    ] {
        assert!(README.contains(&format!("\n{command}\n")), "{command}");
    }
    let dir = from_the_readme(None);
    let out = cargo(dir.path(), &["test"]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(!text(&out).contains("warning"), "{}", text(&out));
    // two times two seconds
    let wav = fs::metadata(dir.path().join("drive.wav")).unwrap();
    assert_eq!(wav.len(), 44 + 4 * 176_400);

    let wasm = build(dir.path(), "drive");
    let (_folder, registry) = installed(dir.path(), "acme.drive", &wasm);
    let m = good(&registry, "acme.drive", &wasm);
    let mut m = Host::new().unwrap().load(&m).unwrap();
    m.reset().unwrap();
    m.controls(&[20.0], 1).unwrap();
    let mut out = [[0.0; 2]; 2];
    block(&mut m, &[[0.05, -0.05]; 2], &mut out, &mut []).unwrap();
    assert!((out[1][0] - 0.5f64.tanh() * 0.5).abs() < 1e-12 && out[1][1] == -out[1][0]);

    // A panic: orb gets the line and the text. An error: the number and the text.
    let first = "        let [in_left, in_right] = io.input::<0>();\n";
    let before = code("**5. `src/lib.rs`.**").split(first).next().unwrap();
    let line = 1 + before.lines().count();
    for (code, fault, message) in [
        (
            "assert!(io.frames() > 99, \"only {} frames\", io.frames());",
            ExtFault::Trap,
            format!("src/lib.rs:{line}: only 32 frames"),
        ),
        (
            "if io.frames() < 99 { return Err(Error::with_code(-107, \"é, no\")); }",
            ExtFault::Returned(-107),
            "é, no".to_string(),
        ),
    ] {
        let dir = from_the_readme(Some((first, &format!("{code}\n{first}"))));
        let wasm = build(dir.path(), "drive");
        let (_folder, registry) = installed(dir.path(), "acme.drive", &wasm);
        let m = registry.get("acme.drive").unwrap();
        let mut m = Host::new().unwrap().load(&m).unwrap();
        m.reset().unwrap();
        m.controls(&[20.0], 1).unwrap();
        let note = m.fault_note();
        let mut out = [[0.0; 2]; 32];
        assert_eq!(
            block(&mut m, &[[0.0; 2]; 32], &mut out, &mut []),
            Err(fault)
        );
        let shown = note.read().unwrap().message.unwrap();
        assert_eq!(shown.replace('\\', "/"), message);
    }

    // An error of `new` is the reason why the module does not load; so is a panic there.
    let first = "        // 10 ms, so that turning the knob makes no click\n";
    for (code, problem) in [
        ("DelayLine::new(5_000_000)?;", "-3 (not enough memory)"),
        (
            "let _ = DelayLine::new(1)?; panic!(\"not today\");",
            "wasm `unreachable`",
        ),
        (
            "return Err(Error::new(\"not today\"));",
            "-4 (an internal error): not today",
        ),
    ] {
        let code = format!("#[allow(unreachable_code)] {{ {code} }}\n{first}");
        let dir = from_the_readme(Some((first, &code)));
        let out = cargo(dir.path(), &["build", "--release", "--target", TARGET]);
        assert!(out.status.success(), "{}", text(&out));
        let wasm = target_dir().join(format!("{TARGET}/release/drive.wasm"));
        let (_folder, registry) = installed(dir.path(), "acme.drive", &fs::read(wasm).unwrap());
        let m = registry.get("acme.drive").unwrap();
        let e = Host::new().unwrap().load(&m).err().unwrap();
        assert_eq!(e.key, "orb_init");
        assert!(e.found.contains(problem), "{e}");
    }

    // A bad manifest does not compile, and the error is the README's.
    let shown = "error: module.toml: control[0].max: found 0.0; expected more than min";
    assert!(README.contains(shown));
    let check = |from: &str, to: &str| {
        let dir = from_the_readme(Some((from, to)));
        // Not `cargo check`: a port that is not there is found when the machine code is made, and
        // only the functions orb calls, which are in WebAssembly alone, need that code.
        let out = cargo(dir.path(), &["build", "--release", "--target", TARGET]);
        (out.status.success(), text(&out))
    };
    let (good, said) = check("max = 36.0", "max = 0.0");
    assert!(!good && said.contains(shown), "{said}");
    let (good, said) = check("\nunit =", "\nunti =");
    let warned = "module.toml: control[0].unti: found an unknown key";
    assert!(good && said.contains(warned), "{said}");
    let (good, said) = check("key = \"drive_db\"", "key = \"drive\"");
    assert!(
        !good && said.contains("no field `drive_db` on type `&Controls`"),
        "{said}"
    );
    let (good, said) = check("io.input::<0>()", "io.input::<1>()");
    assert!(
        !good && said.contains("module.toml has no such input"),
        "{said}"
    );

    the_drawings_are_checked_again();
}

/// A change of a drawing alone makes cargo run the macro again. Part of the test above, whose crate
/// it builds.
fn the_drawings_are_checked_again() {
    let knob = "[panel]\nheight = 104\n[[panel.part]]\nkind = \"knob\"\ncontrol = \"drive_db\"\n\
        x = 100\ny = 52\nbody = \"parts/body.svg\"\npointer = \"parts/pointer.svg\"\n";
    let key = "[[control]]\nkey = \"drive_db\"";
    let dir = from_the_readme(Some((key, &format!("{knob}{key}"))));
    let svg = |inside: &str, viewbox: &str| {
        format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{viewbox}\">{inside}</svg>")
    };
    let write = |file: &str, text: &str| fs::write(dir.path().join(file), text).unwrap();
    let check = || {
        let out = cargo(dir.path(), &["check"]);
        (out.status.success(), text(&out))
    };
    let (part, panel) = ("0 0 40 40", "0 0 840 104");
    fs::create_dir(dir.path().join("parts")).unwrap();
    write("parts/body.svg", &svg("", part));
    // One that is missing, and then there.
    let missing = "error: parts/pointer.svg: cannot be read";
    let (good, said) = check();
    assert!(!good && said.contains(missing), "{said}");
    write("parts/pointer.svg", &svg("", part));
    let (good, said) = check();
    assert!(good, "{said}");
    // A new panel.svg: with the next change of the manifest.
    write("panel.svg", &svg("<text>A</text>", panel));
    let manifest = fs::read_to_string(dir.path().join("module.toml")).unwrap();
    write("module.toml", &manifest);
    let (good, said) = check();
    assert!(!good && said.contains("error: panel.svg: "), "{said}");
    write("panel.svg", &svg("", panel));
    let (good, said) = check();
    assert!(good, "{said}");
    // Each one made bad after a good build, and then good again.
    for (file, viewbox) in [
        ("panel.svg", panel),
        ("parts/body.svg", part),
        ("parts/pointer.svg", part),
    ] {
        write(file, &svg("<text>A</text>", viewbox));
        let (good, said) = check();
        assert!(
            !good && said.contains(&format!("error: {file}: ")),
            "{said}"
        );
        write(file, &svg("", viewbox));
        let (good, said) = check();
        assert!(good, "{said}");
    }
    // One that goes.
    fs::remove_file(dir.path().join("parts/body.svg")).unwrap();
    let (good, said) = check();
    assert!(!good && said.contains("error: parts/body.svg: "), "{said}");
}

/// What the example's README and document show: the manifest names the two drawings of one knob,
/// and the others are the rack's.
#[test]
fn one_knob_of_the_tape_delay_is_its_own() {
    let dir = repository().join("examples/modules/acme.tapedelay");
    let entry = orb_modules::read_module(&dir);
    let text = fs::read_to_string(dir.join("module.toml")).unwrap();
    // Without dsp.wasm, which is built, the folder is no module yet.
    let problems: Vec<String> = entry.problems().map(|p| p.file.clone()).collect();
    assert_eq!(problems, ["dsp.wasm"]);
    let (manifest, _) = orb_modules::parse_manifest(&text, "acme.tapedelay", true);
    let arts = manifest.unwrap().panel.parts;
    let own = arts.iter().filter_map(|p| match &p.kind {
        PartKind::Knob { control, art, .. } => Some((*control, art.is_some())),
        _ => None,
    });
    assert_eq!(
        own.collect::<Vec<_>>(),
        [(0, false), (1, false), (2, true), (3, false)]
    );
}
