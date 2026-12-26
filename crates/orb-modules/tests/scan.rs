//! The modules folder: where it is, what a scan finds, the limits of 6.4, links, and the files
//! read later (docs/third_party_modules.md 4.5, 6).

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use orb_modules::{
    DirSource, MAX_MODULES_IN_FOLDER, ModuleEntry, ModulesDir, PresetValue, Problem, Registry,
    State, Unavailable, modules_dir_from, read_module, scan,
};

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/acme.tapedelay")
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// A copy of the example in `root` under the id `id`.
fn install(root: &Path, id: &str) -> PathBuf {
    let dir = root.join(id);
    copy(&fixture(), &dir);
    let manifest = fs::read_to_string(dir.join("module.toml")).unwrap();
    fs::write(
        dir.join("module.toml"),
        manifest.replace("\"acme.tapedelay\"", &format!("\"{id}\"")),
    )
    .unwrap();
    dir
}

fn at(path: &Path) -> ModulesDir {
    ModulesDir {
        path: path.to_path_buf(),
        source: DirSource::Option,
    }
}

fn files_of<'a>(problems: impl IntoIterator<Item = &'a Problem>) -> Vec<&'a str> {
    problems.into_iter().map(|p| p.file.as_str()).collect()
}

/// The scan found an error, or the drawings' check did.
fn bad(module: &ModuleEntry) -> bool {
    matches!(module.state(), State::Bad(_))
}

/// The scan of a folder with one module.
fn one(root: &Path) -> Registry {
    let registry = scan(&at(root)).unwrap();
    assert_eq!(registry.modules().len(), 1);
    registry
}

#[test]
fn the_example_module() {
    let entry = read_module(&fixture());
    assert_eq!(entry.state(), State::NotChecked, "{entry:#?}");
    assert_eq!(entry.id(), "acme.tapedelay");
    assert_eq!(entry.name(), Some("Tape Delay"));
    assert_eq!(entry.author(), Some("Acme Audio"));
    assert_eq!(entry.version(), Some((1, 2, 0)));
    assert_eq!(entry.license(), Some("GPL-3.0-only"));
    assert_eq!(entry.all_problems(), []);
    assert_eq!(entry.state(), State::Good);
    let module = entry.checked().unwrap();
    assert_eq!(module.manifest().id, "acme.tapedelay");
    assert!(module.art().panel.as_ref().unwrap().starts_with("<svg"));
    assert_eq!(
        module.art().parts.keys().collect::<Vec<_>>(),
        ["parts/tone_body.svg", "parts/tone_pointer.svg"]
    );
    let (presets, problems) = module.load_presets();
    assert_eq!(problems, []);
    assert_eq!(presets[0].name, "Slapback");
    // time_ms, feedback, tone_hz (its default), mix, freeze (its default).
    assert_eq!(
        presets[0].values,
        [
            PresetValue::Continuous(120.0),
            PresetValue::Continuous(0.1),
            PresetValue::Continuous(5000.0),
            PresetValue::Continuous(0.35),
            PresetValue::Switch(false),
        ]
    );
}

#[test]
fn good_and_bad_modules_sorted_by_id() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    install(root, "zeta.delay");
    install(root, "acme.tapedelay");
    install(root, "beta.delay");
    fs::remove_file(root.join("beta.delay/dsp.wasm")).unwrap();
    fs::remove_file(root.join("beta.delay/LICENSE")).unwrap();
    fs::create_dir(root.join("Acme.TapeDelay2")).unwrap();
    fs::create_dir(root.join(".git")).unwrap();
    fs::write(root.join("notes.txt"), "not a module").unwrap();

    let registry = scan(&at(root)).unwrap();
    let found: Vec<(&str, bool)> = registry
        .modules()
        .iter()
        .map(|m| (m.id(), !bad(m)))
        .collect();
    assert_eq!(
        found,
        [
            ("Acme.TapeDelay2", false),
            ("acme.tapedelay", true),
            ("beta.delay", false),
            ("zeta.delay", true),
        ]
    );
    let first = &registry.modules()[0];
    assert!(first.problems().any(|p| p.key == "folder name"));
    let beta = &registry.modules()[2];
    assert_eq!(files_of(beta.problems()), ["dsp.wasm", "LICENSE"]);
    // Its manifest is good, so a list can name it.
    assert_eq!(beta.name(), Some("Tape Delay"));
    let Err(Unavailable::Refused(problem)) = registry.get("beta.delay") else {
        panic!("beta.delay has no dsp.wasm");
    };
    assert_eq!(problem.file, "dsp.wasm");
    assert_eq!(
        registry.get("none.here").err(),
        Some(Unavailable::NotInstalled)
    );
    assert!(registry.get("zeta.delay").is_ok());
    assert!(registry.skipped().is_empty() && !registry.truncated());
}

#[test]
fn file_sizes_and_named_drawings() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = install(tmp.path(), "acme.tapedelay");
    let grow = |file: &str, bytes: u64| {
        fs::File::create(dir.join(file))
            .unwrap()
            .set_len(bytes)
            .unwrap();
    };
    let restore = |file: &str| {
        fs::copy(fixture().join(file), dir.join(file)).unwrap();
    };
    for (file, limit) in [
        ("dsp.wasm", 8 * 1024 * 1024),
        ("module.toml", 64 * 1024),
        ("panel.svg", 512 * 1024),
        ("parts/tone_body.svg", 128 * 1024),
    ] {
        grow(file, limit + 1);
        let registry = one(tmp.path());
        let module = &registry.modules()[0];
        assert!(bad(module), "{file}");
        assert!(files_of(module.problems()).contains(&file), "{file}");
        assert!(module.checked().is_err(), "{file}");
        restore(file);
        assert!(one(tmp.path()).get("acme.tapedelay").is_ok(), "{file}");
    }
    // A drawing named and missing.
    fs::remove_file(dir.join("parts/tone_pointer.svg")).unwrap();
    let registry = one(tmp.path());
    let module = &registry.modules()[0];
    assert!(bad(module));
    assert_eq!(files_of(module.problems()), ["parts/tone_pointer.svg"]);
    assert_eq!(files_of(&module.all_problems()), ["parts/tone_pointer.svg"]);
    restore("parts/tone_pointer.svg");
    // Without panel.svg the rack's plate is used.
    fs::remove_file(dir.join("panel.svg")).unwrap();
    let registry = one(tmp.path());
    let module = registry.get("acme.tapedelay").unwrap();
    assert!(module.art().panel.is_none());
}

#[test]
fn a_module_with_a_bad_drawing_cannot_be_used() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = install(tmp.path(), "acme.tapedelay");
    fs::write(dir.join("panel.svg"), "<svg/>").unwrap();
    // The scan does not read the drawings, and a list says so.
    let registry = one(tmp.path());
    let entry = &registry.modules()[0];
    assert_eq!(entry.state(), State::NotChecked);
    assert_eq!(entry.problems().count(), 0);
    // Asking for it reads them.
    let Err(refused) = registry.get("acme.tapedelay") else {
        panic!("a module with a bad panel.svg was given");
    };
    assert!(refused.to_string().contains("panel.svg"), "{refused}");
    assert!(matches!(entry.state(), State::Bad(p) if p.file == "panel.svg"));
    assert_eq!(files_of(entry.problems()), ["panel.svg"]);
    assert_eq!(files_of(&entry.all_problems()), ["panel.svg"]);
    // It stays refused until a new scan.
    fs::copy(fixture().join("panel.svg"), dir.join("panel.svg")).unwrap();
    assert!(registry.get("acme.tapedelay").is_err());
    assert!(one(tmp.path()).get("acme.tapedelay").is_ok());
}

#[test]
fn at_most_256_modules() {
    let tmp = tempfile::tempdir().unwrap();
    for i in 0..MAX_MODULES_IN_FOLDER + 3 {
        fs::create_dir(tmp.path().join(format!("acme.m{i:03}"))).unwrap();
    }
    let registry = scan(&at(tmp.path())).unwrap();
    assert_eq!(registry.modules().len(), 256);
    assert_eq!(registry.skipped(), ["acme.m256", "acme.m257", "acme.m258"]);
}

#[test]
fn presets_that_are_wrong_are_left_out() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = install(tmp.path(), "acme.tapedelay");
    let head = "format = \"orb-module-preset\"\nid = \"acme.tapedelay\"\n";
    let write = |file: &str, text: &str| fs::write(dir.join("presets").join(file), text).unwrap();
    write(
        "a.toml",
        &format!("{head}name = \"A\"\n[controls]\nactive = 1\nold = 2\n"),
    );
    write(
        "b.toml",
        &format!("{head}name = \"B\"\n[controls]\ntime_ms = 9999.0\n"),
    );
    write("c.toml", &format!("{head}name = \"A\"\n"));
    write("d.toml", "format = \"x\"\nid = \"other.one\"\n");
    write("e.toml", "not toml");
    write("f.toml", &" ".repeat(65 * 1024));
    write("notes.txt", "passed over");
    let entry = read_module(&dir);
    let module = entry.checked().unwrap();
    let (presets, problems) = module.load_presets();
    let names: Vec<&str> = presets.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["A", "Slapback"]);
    let mut wrong = files_of(&problems);
    wrong.dedup();
    let want = ["b.toml", "c.toml", "d.toml", "e.toml", "f.toml"];
    assert_eq!(wrong, want.map(|f| format!("presets/{f}")));
    assert!(problems.iter().any(|p| p.key == "controls.time_ms"));
    // At most 64.
    for i in 0..70 {
        write(
            &format!("p{i:02}.toml"),
            &format!("{head}name = \"P{i}\"\n"),
        );
    }
    let (presets, problems) = module.load_presets();
    assert!(presets.len() <= 64);
    assert!(problems.iter().any(|p| p.file == "presets" && p.is_error()));
}

/// A link to the folder `to`: a junction on Windows (it needs no privilege).
fn link_dir(to: &Path, link: &Path) {
    #[cfg(windows)]
    {
        let done = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(to)
            .output()
            .unwrap();
        assert!(done.status.success(), "{done:?}");
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(to, link).unwrap();
}

#[test]
fn links_are_not_followed() {
    let outside = tempfile::tempdir().unwrap();
    let whole = install(outside.path(), "acme.tapedelay");
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("modules");
    fs::create_dir(&root).unwrap();
    // A module that is a link.
    link_dir(&whole, &root.join("acme.tapedelay"));
    let registry = one(&root);
    let module = &registry.modules()[0];
    assert!(bad(module) && module.name().is_none());
    fs::remove_dir(root.join("acme.tapedelay"))
        .or_else(|_| fs::remove_file(root.join("acme.tapedelay")))
        .unwrap();
    // Folders inside a module that are links.
    let dir = install(&root, "acme.tapedelay");
    for folder in ["parts", "presets"] {
        fs::remove_dir_all(dir.join(folder)).unwrap();
        link_dir(&whole.join(folder), &dir.join(folder));
    }
    let registry = one(&root);
    let module = &registry.modules()[0];
    assert!(bad(module), "{module:#?}");
    let files = files_of(module.problems());
    assert!(files.contains(&"presets") && files.contains(&"parts/tone_body.svg"));
    assert!(module.checked().is_err());
    // Its presets are not read through the link.
    let all = module.all_problems();
    assert!(!all.iter().any(|p| p.file.starts_with("presets/")));
    // A file that is a link (Windows needs a privilege to make one).
    #[cfg(unix)]
    {
        fs::remove_file(dir.join("dsp.wasm")).unwrap();
        std::os::unix::fs::symlink(whole.join("dsp.wasm"), dir.join("dsp.wasm")).unwrap();
        assert!(files_of(one(&root).modules()[0].problems()).contains(&"dsp.wasm"));
    }
    // The modules folder itself may be one.
    let alias = tmp.path().join("alias");
    link_dir(outside.path(), &alias);
    assert!(one(&alias).get("acme.tapedelay").is_ok());
}

#[test]
fn a_folder_that_is_not_there() {
    let tmp = tempfile::tempdir().unwrap();
    let mut dir = at(&tmp.path().join("none"));
    assert!(scan(&dir).is_err());
    dir.source = DirSource::Env;
    assert!(scan(&dir).is_err());
    dir.source = DirSource::Default;
    assert!(scan(&dir).unwrap().modules().is_empty());
    fs::write(tmp.path().join("file"), "").unwrap();
    assert!(scan(&at(&tmp.path().join("file"))).is_err());
}

#[test]
fn where_the_folder_is() {
    let dir = |option: Option<&str>, vars: &[(&str, &str)]| {
        modules_dir_from(option.map(Path::new), |name| {
            vars.iter()
                .find(|v| v.0 == name)
                .map(|v| OsString::from(v.1))
        })
        .map(|d| (d.path, d.source))
    };
    let env = [("ORB_MODULES_DIR", "env"), ("ORB_UI_CONFIG", "cfg/ui.toml")];
    assert_eq!(
        dir(Some("opt"), &env),
        Some(("opt".into(), DirSource::Option))
    );
    assert_eq!(dir(None, &env), Some(("env".into(), DirSource::Env)));
    assert_eq!(
        dir(None, &[("ORB_MODULES_DIR", ""), env[1]]),
        Some((Path::new("cfg").join("modules"), DirSource::Default))
    );
    let (base, key) = if cfg!(windows) {
        ("appdata", "APPDATA")
    } else {
        ("config", "XDG_CONFIG_HOME")
    };
    let want = Path::new(base).join("OpenRB-338").join("modules");
    assert_eq!(dir(None, &[(key, base)]), Some((want, DirSource::Default)));
    assert_eq!(dir(None, &[]), None);
}

#[test]
fn random_bytes_in_every_file() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = install(tmp.path(), "acme.tapedelay");
    let files = [
        "module.toml",
        "panel.svg",
        "parts/tone_body.svg",
        "presets/slapback.toml",
        "dsp.wasm",
        "LICENSE",
    ];
    let mut state = 0x2545_f491_4f6c_dd1du64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for round in 0..120 {
        let file = files[round % files.len()];
        let good = fs::read(fixture().join(file)).unwrap();
        let mut bytes = good.clone();
        if round % 12 < 6 {
            bytes = (0..next() % 400).map(|_| next() as u8).collect();
        } else {
            for _ in 0..1 + next() % 8 {
                let at = (next() % bytes.len() as u64) as usize;
                bytes[at] = next() as u8;
            }
        }
        fs::write(dir.join(file), bytes).unwrap();
        one(tmp.path()).modules()[0].all_problems();
        fs::write(dir.join(file), good).unwrap();
    }
}
