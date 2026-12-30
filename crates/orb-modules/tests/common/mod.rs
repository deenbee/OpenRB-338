//! What the host's tests share: a small module in WebAssembly text, whose parts a test replaces,
//! and calls into an instance as the rack makes them.
#![allow(dead_code)] // each test takes some of it

use orb_engine::master_rack::{
    ExtFault, ExtHold, ExtId, ExtInfo, ExtIo, ExtModule, ExtShape, ExtTransport, SLICE, StereoBuf,
    params::ControlSpec,
};
use orb_modules::host::{Host, Instance};
use orb_modules::{Manifest, Problem, parse_manifest};

/// Every sample times the first control. One input, one output, two controls and a meter, which
/// is the first control too.
pub const GAIN: &str = r#"(module
  (memory (export "memory") 2)
  (global $gain (mut f64) (f64.const 0))
  ;; size, audio_in, audio_out, controls, meters, transport, message, and 5 reserved
  (data (i32.const 64)
    "\30\00\00\00\00\04\00\00\00\08\00\00\00\0c\00\00\40\0c\00\00\80\0c\00\00\00\0d\00\00")
  (data (i32.const 0xd00) "the module's text")
  (func (export "orb_abi") (result i32) (i32.const 0x10000))
  (func $init (export "orb_init") (param f64 i32) (result i32) (i32.const 0))
  (func (export "orb_layout") (result i32) (i32.const 64))
  (func (export "orb_reset") (global.set $gain (f64.const 0)))
  (func (export "orb_controls") (param i64) (global.set $gain (f64.load (i32.const 0xc00))))
  (func (export "orb_process") (param $n i32) (result i32) (local $i i32)
    (f64.store (i32.const 0xc40) (global.get $gain))
    (loop
      (f64.store (i32.add (i32.const 0x800) (local.get $i))
        (f64.mul (global.get $gain) (f64.load (i32.add (i32.const 0x400) (local.get $i)))))
      (f64.store (i32.add (i32.const 0x900) (local.get $i))
        (f64.mul (global.get $gain) (f64.load (i32.add (i32.const 0x500) (local.get $i)))))
      (br_if 0 (i32.lt_u (local.tee $i (i32.add (local.get $i) (i32.const 8)))
        (i32.shl (local.get $n) (i32.const 3)))))
    (i32.const 0)))"#;

/// The first line of [`GAIN`]'s `orb_process` body: a test puts its own code before it.
pub const IN_PROCESS: &str = "(f64.store (i32.const 0xc40) (global.get $gain))";
pub const IN_RESET: &str = "(global.set $gain (f64.const 0))";
pub const IN_CONTROLS: &str = "(global.set $gain (f64.load (i32.const 0xc00)))";
pub const LAYOUT: &str =
    r#""\30\00\00\00\00\04\00\00\00\08\00\00\00\0c\00\00\40\0c\00\00\80\0c\00\00\00\0d\00\00""#;

/// [`GAIN`] with the first of each `from` replaced.
pub fn gain_with(changes: &[(&str, &str)]) -> Vec<u8> {
    let mut text = GAIN.to_string();
    for (from, to) in changes {
        assert!(text.contains(from), "{from:?} is not in the module");
        text = text.replacen(from, to, 1);
    }
    wat::parse_str(&text).unwrap_or_else(|e| panic!("{e}\n{text}"))
}

/// [`GAIN`] with `code` before its own in `orb_process`.
pub fn gain_doing(code: &str) -> Vec<u8> {
    gain_with(&[(IN_PROCESS, &format!("{code} {IN_PROCESS}"))])
}

/// A data segment's text for the layout with these fields.
pub fn layout(fields: [u32; 7]) -> String {
    let bytes = fields.iter().flat_map(|f| f.to_le_bytes());
    let text: String = bytes.map(|b| format!("\\{b:02x}")).collect();
    format!("\"{text}\"")
}

/// The manifest of [`GAIN`] with so many inputs.
pub fn manifest(inputs: usize) -> Manifest {
    let mut text = r#"
format = "orb-module"
manifest = 1
[module]
id = "acme.gain"
name = "Gain"
version = "1.0.0"
abi = "1.0"
author = "Acme"
license = "GPL-3.0-only"
"#
    .to_string();
    for k in 0..inputs {
        text += &format!("[[input]]\nkey = \"in{k}\"\nlabel = \"IN {k}\"\n");
    }
    text += "[[output]]\nkey = \"out\"\nlabel = \"OUT\"\n";
    for key in ["gain", "other"] {
        text += &format!(
            "[[control]]\nkey = \"{key}\"\nlabel = \"{key}\"\nkind = \"continuous\"\n\
             min = 0.0\nmax = 2.0\ndefault = 1.0\n"
        );
    }
    text += "[[meter]]\nkey = \"m\"\nlabel = \"M\"\nmin = 0.0\nmax = 1.0\nhold = \"last\"\n";
    let (manifest, problems) = parse_manifest(&text, "acme.gain", false);
    manifest.unwrap_or_else(|| panic!("{problems:#?}"))
}

/// What the rack knows of [`manifest`].
pub fn info(inputs: usize) -> ExtInfo {
    let gain = ControlSpec {
        min: 0.0,
        max: 2.0,
        ..ControlSpec::SWITCH
    };
    let gain = ControlSpec {
        kind: orb_engine::master_rack::params::Kind::Continuous,
        ..gain
    };
    ExtInfo {
        shape: ExtShape::new(ExtId(0), inputs, 1, 0).unwrap(),
        controls: vec![gain; 2],
        meters: vec![ExtHold::Last],
    }
}

pub fn load(wasm: &[u8]) -> Result<Instance, Problem> {
    Host::new().unwrap().instance(&manifest(1), wasm)
}

/// The problem of a module that must not load.
pub fn refused(wasm: &[u8]) -> Problem {
    let e = load(wasm).err().expect("the module loaded");
    assert!(e.is_error() && e.file == "dsp.wasm");
    e
}

/// One call of `process` with one input and one output.
pub fn block(
    m: &mut Instance,
    input: &[[f64; 2]],
    output: &mut [[f64; 2]],
    meters: &mut [f64],
) -> Result<(), ExtFault> {
    let n = input.len();
    let mut buf: StereoBuf = [[0.0; SLICE]; 2];
    for (i, x) in input.iter().enumerate() {
        [buf[0][i], buf[1][i]] = *x;
    }
    let mut out = [[[0.0; SLICE]; 2]];
    m.process(&mut ExtIo {
        frames: n,
        inputs: &[&buf],
        outputs: &mut out,
        meters,
        transport: ExtTransport {
            playing: true,
            tempo: 125.0,
            ticks: 768.0,
        },
    })?;
    for (i, x) in output.iter_mut().enumerate() {
        *x = [out[0][0][i], out[0][1][i]];
    }
    Ok(())
}

/// One block of 32 frames of 0.5.
pub fn play(m: &mut Instance) -> Result<[[f64; 2]; SLICE], ExtFault> {
    let mut out = [[0.0; 2]; SLICE];
    block(m, &[[0.5, -0.5]; SLICE], &mut out, &mut [0.0])?;
    Ok(out)
}

/// The calls before the first block, with the gain at 1.
pub fn start(m: &mut Instance) {
    m.reset().unwrap();
    m.controls(&[1.0, 2.0], u64::MAX).unwrap();
}
