//! Third-party modules for the player's tests: the WebAssembly text of orb-modules' tests in
//! folders, as an application finds them.
#![allow(dead_code)] // each test takes some of it

use std::time::{Duration, Instant};

use orb_engine::master_rack::{ExtId, ExtSettings, ExtShape, ModuleRef, RackSettings};
use orb_modules::host::shape_of;
use orb_modules::read_module;
use orb_player::Player;
use tempfile::TempDir;

#[path = "../../../orb-modules/tests/common/mod.rs"]
pub mod text;

const TOML: &str = r#"
format = "orb-module"
manifest = 1
[module]
id = "acme.gain"
name = "Gain"
version = "1.0.0"
abi = "1.0"
author = "Acme"
license = "GPL-3.0-only"
[[input]]
key = "in"
label = "IN"
[[output]]
key = "out"
label = "OUT"
[[control]]
key = "gain"
label = "GAIN"
kind = "continuous"
min = 0.0
max = 2.0
default = 1.0
[[control]]
key = "other"
label = "OTHER"
kind = "continuous"
min = 0.0
max = 2.0
default = 0.0
[[meter]]
key = "m"
label = "M"
min = 0.0
max = 1.0
hold = "last"
"#;

/// An installed module, whose files are there as long as this is.
pub struct Installed {
    pub shape: ExtShape,
    _files: TempDir,
}

/// Installs the module of these bytes as the `id`-th.
pub fn install(player: &mut Player, id: u32, wasm: &[u8]) -> Installed {
    let files = tempfile::tempdir().unwrap();
    let dir = files.path().join("acme.gain");
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("module.toml"), TOML).unwrap();
    std::fs::write(dir.join("LICENSE"), "GPL-3.0-only").unwrap();
    std::fs::write(dir.join("dsp.wasm"), wasm).unwrap();
    let entry = read_module(&dir);
    let module = entry.checked().unwrap_or_else(|e| panic!("{e:?}"));
    player.install_module(ExtId(id), &module);
    Installed {
        shape: shape_of(id as usize, module.manifest()).unwrap(),
        _files: files,
    }
}

/// Puts the module into the rack at `at`, with GAIN at `gain` and OTHER at 0.
pub fn insert(rack: &mut RackSettings, module: &Installed, gain: f64, at: usize) -> ModuleRef {
    let panel = ExtSettings::new(true, &[gain, 0.0]);
    rack.insert_ext(module.shape, panel, at).unwrap().module
}

/// Polls until every load ended and what is ready was sent.
pub fn load_all(player: &mut Player) {
    let t = Instant::now();
    while player.poll_modules() {
        assert!(t.elapsed() < Duration::from_secs(120), "a load hangs");
        std::thread::sleep(Duration::from_millis(1));
    }
}
