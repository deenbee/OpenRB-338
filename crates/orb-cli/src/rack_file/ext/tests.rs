//! task-252: version 5 files. A rack with third-party modules around the file and back, the
//! same without its modules installed or with another version of them, the version 4 bytes of a
//! rack without any, and files that are garbage.

use orb_engine::master_rack::params::{ExtControl, ExtParam, ParamRef};
use orb_engine::master_rack::{
    CvSource, ExtSettings, MAX_MODULES, ModuleKind, ModuleRef, RackCvCable, RackSettings,
    RackUpdate,
};
use orb_modules::{DirSource, ModulesDir, scan};
use toml::Table;

use super::super::{
    Cable, CableColor, CableColors, RackCvTrims, RackRead, Registry, default_rack,
    from_text_colored, from_text_with, read_rack, save_note, to_text_colored, to_text_with,
};
use super::{ModuleState, RackModules, Why, shape_of};

/// A module to install: its id, version, inputs, latency and controls (the manifest's text).
struct Fake {
    id: &'static str,
    version: &'static str,
    inputs: &'static [&'static str],
    latency: u32,
    controls: &'static str,
}

const CONTROLS: &str = r#"
[[control]]
key = "time_ms"
label = "TIME"
kind = "continuous"
min = 20.0
max = 2000.0
default = 350.0
curve = "log"

[[control]]
key = "freeze"
label = "FREEZE"
kind = "switch"
default = false

[[control]]
key = "mode"
label = "MODE"
kind = "stepped"
steps = ["CLEAN", "WORN", "BROKEN"]
default = 1
"#;

const ECHO: Fake = Fake {
    id: "acme.echo",
    version: "1.2.0",
    inputs: &["in"],
    latency: 0,
    controls: CONTROLS,
};
const DUCK: Fake = Fake {
    id: "acme.duck",
    version: "0.3.1",
    inputs: &["in", "key"],
    latency: 64,
    controls: "",
};

/// A registry of a folder with `modules`.
fn registry(modules: &[Fake]) -> (tempfile::TempDir, Registry) {
    let dir = tempfile::tempdir().unwrap();
    for f in modules {
        let folder = dir.path().join(f.id);
        std::fs::create_dir(&folder).unwrap();
        let inputs: String = f
            .inputs
            .iter()
            .map(|k| format!("[[input]]\nkey = \"{k}\"\nlabel = \"IN\"\n"))
            .collect();
        let text = format!(
            "format = \"orb-module\"\nmanifest = 1\n[module]\nid = \"{}\"\nname = \"{}\"\n\
             version = \"{}\"\nabi = \"1.0\"\nauthor = \"Acme\"\nlicense = \"GPL-3.0-only\"\n\
             latency = {}\n{inputs}[[output]]\nkey = \"out\"\nlabel = \"OUT\"\n{}",
            f.id, f.id, f.version, f.latency, f.controls
        );
        std::fs::write(folder.join("module.toml"), text).unwrap();
        std::fs::write(folder.join("dsp.wasm"), b"\0asm").unwrap();
        std::fs::write(folder.join("LICENSE"), "free").unwrap();
    }
    let at = ModulesDir {
        path: dir.path().into(),
        source: DirSource::Option,
    };
    let registry = scan(&at).unwrap();
    for f in modules {
        if let Err(e) = registry.get(f.id) {
            panic!("{}: {e}", f.id);
        }
    }
    (dir, registry)
}

struct Built {
    rack: RackSettings,
    trims: RackCvTrims,
    colors: CableColors,
    modules: RackModules,
}

impl Built {
    fn text(&self) -> String {
        to_text_with(&self.rack, &self.trims, &self.colors, &self.modules)
    }
}

/// The default rack with two copies of the echo and a ducker put in by the app's calls, set,
/// cabled by CV and colored.
fn built(registry: &Registry) -> Built {
    let mut rack = default_rack();
    rack.active = true;
    let mut modules = RackModules::default();
    let mut put = |rack: &mut RackSettings, id: &str, pos: usize, values: &[f64], on: bool| {
        let index = registry.modules().iter().position(|m| m.id() == id);
        let manifest = registry.get(id).unwrap().manifest();
        let shape = shape_of(index.unwrap(), manifest).unwrap();
        let panel = ExtSettings::new(on, values);
        let m = rack.insert_ext(shape, panel, pos).unwrap().module;
        assert!(modules.add(&rack.patch, m, manifest));
        m
    };
    let a = put(&mut rack, "acme.echo", 1, &[123.456789, 1.0, 2.0], true);
    let b = put(&mut rack, "acme.echo", 2, &[2000.0, 0.0, 0.0], false);
    let d = put(&mut rack, "acme.duck", 3, &[], true);
    // the ducker's key input, from the 808
    let machine = ModuleRef::machine(2);
    rack.patch.connect(machine.output(0), d.input(1)).unwrap();
    let param = |m: ModuleRef, control| ExtParam {
        slot: m.inst,
        control,
    };
    for (from, to, trim) in [
        ("lfo1.out1", param(a, ExtControl::Nth(0)), 0.25),
        ("lfo1.out2", param(b, ExtControl::Active), -0.5),
    ] {
        let from = CvSource::from_key(from).unwrap();
        let to = to.into();
        rack.cv.plug(RackCvCable { from, to, trim }).unwrap();
    }
    let built_in = ParamRef::from_key("eq.band3.freq").unwrap();
    let from = CvSource::from_key("lfo1.out3").unwrap();
    rack.cv
        .plug(RackCvCable {
            from,
            to: built_in.into(),
            trim: 0.75,
        })
        .unwrap();
    let mut trims = RackCvTrims::default();
    trims.set_ext(param(a, ExtControl::Nth(1)), 0.125);
    let trims = trims.with_cables(&rack.cv);
    let mut colors = CableColors::default();
    colors.set(Cable::Cv(from, built_in), Some(CableColor::Green));
    let from_a = rack.patch.target(a.output(0)).unwrap();
    colors.set(Cable::Audio(a.output(0), from_a), Some(CableColor::Pink));
    Built {
        rack,
        trims,
        colors,
        modules,
    }
}

fn table(text: &str) -> Table {
    text.parse().unwrap_or_else(|e| panic!("{e}: {text}"))
}

fn read(text: &str, registry: &Registry) -> RackRead {
    from_text_with(text, registry).unwrap_or_else(|e| panic!("{e}: {text}"))
}

fn written(r: &RackRead) -> String {
    to_text_with(&r.settings, &r.trims, &r.colors, &r.modules)
}

#[test]
fn a_rack_with_modules_survives_the_file() {
    let (_dir, registry) = registry(&[ECHO, DUCK]);
    let b = built(&registry);
    let text = b.text();
    let t = table(&text);
    assert_eq!(t["version"].as_integer(), Some(5));
    let echo = t["acme.echo"].as_table().unwrap();
    assert_eq!(echo["module_version"].as_str(), Some("1.2.0"));
    let controls = echo["controls"].as_table().unwrap();
    assert_eq!(controls["time_ms"].as_float(), Some(123.456789));
    assert_eq!(controls["freeze"].as_bool(), Some(true));
    assert_eq!(controls["mode"].as_str(), Some("BROKEN"));
    assert_eq!(t["acme.echo#2"]["active"].as_bool(), Some(false));

    let r = read(&text, &registry);
    assert_eq!(r.report.note(), "", "{text}");
    assert_eq!(r.settings, b.rack, "{text}");
    assert_eq!(r.trims, b.trims);
    assert_eq!(r.colors, b.colors);
    assert_eq!(r.modules.of(&r.settings.patch).count(), 3);
    assert!(
        r.modules
            .of(&r.settings.patch)
            .all(|(_, s)| s.state == ModuleState::Installed)
    );
    assert_eq!(written(&r), text);
    RackUpdate::new(r.settings).unwrap();
}

#[test]
fn without_its_modules_a_rack_keeps_everything() {
    let (_dir, registry) = registry(&[ECHO, DUCK]);
    // with things no version of this app knows, and a color on a module's CV cable
    let text = built(&registry)
        .text()
        .replace(
            "[\"acme.echo\"]\n",
            "[\"acme.echo\"]\nfuture = [1, { deep = 1979-05-27T07:32:00Z }]\n",
        )
        .replace(
            "[\"acme.echo\".controls]\n",
            "[\"acme.echo\".controls]\nshimmer = 0.123456789\n",
        )
        .replace(
            "to = \"acme.echo.time_ms\"",
            "to = \"acme.echo.time_ms\"\ncolor = \"cyan\"",
        );
    for added in ["future", "shimmer", "cyan"] {
        assert!(text.contains(added), "{added}: {text}");
    }
    let r = read(&text, &Registry::default());
    assert_eq!(
        r.report.note(),
        "2 modules not installed: acme.echo 1.2.0, acme.duck 0.3.1"
    );
    let modules: Vec<_> = r.modules.of(&r.settings.patch).collect();
    assert_eq!(modules.len(), 3);
    for (m, s) in &modules {
        assert!(matches!(s.state, ModuleState::Missing { .. }));
        let shape = r.settings.patch.ext(m.inst).unwrap().shape;
        assert_eq!(shape.latency(), 0);
    }
    assert_eq!(
        r.settings.patch.cables().count(),
        table(&text)["audio"].as_array().unwrap().len()
    );
    assert_eq!(r.settings.cv.cables().count(), 3);
    RackUpdate::new(r.settings).unwrap();
    // value by value, unknown keys, cables, colors and trims included
    let again = written(&r);
    assert_eq!(table(&again), table(&text), "{again}");
    // and it runs as before once they are back; the unknown control is counted
    let back = read(&again, &registry);
    assert_eq!(back.report.note(), "1 unknown control kept");
    assert_eq!(table(&written(&back)), table(&text));
}

#[test]
fn removing_the_modules_writes_version_4() {
    let (_dir, registry) = registry(&[ECHO, DUCK]);
    let mut r = read(&built(&registry).text(), &Registry::default());
    let slots: Vec<_> = r.modules.of(&r.settings.patch).map(|(m, _)| m).collect();
    for m in slots {
        r.settings.remove(m).unwrap();
    }
    let text = written(&r);
    assert!(
        text.contains("version = 4") && !text.contains("acme"),
        "{text}"
    );
    assert_eq!(from_text_colored(&text).unwrap().report.note(), "");
}

/// The fixture is the version 4 writer's output from before version 5 (commit 7297bd8), of a
/// rack with copies, CV cables, trims and colors.
#[test]
fn a_rack_without_modules_is_written_as_version_4_as_before() {
    let fixture = include_str!("v4.rbr");
    let r = from_text_colored(fixture).unwrap();
    assert_eq!(r.report.note(), "");
    assert_eq!(written(&r), fixture);
    assert_eq!(to_text_colored(&r.settings, &r.trims, &r.colors), fixture);
}

/// An echo written by `version`, read with `installed`.
fn with_version(installed: &'static str, version: &str) -> (RackRead, String) {
    let (_dir, registry) = registry(&[Fake {
        version: installed,
        ..ECHO
    }]);
    let text = format!(
        "format = \"OpenRB-F38 Master Rack\"\nversion = 5\nrack = [\"acme.echo\"]\n\
         [\"acme.echo\"]\nmodule_version = \"{version}\"\nname = \"Echo\"\ninputs = [\"in\"]\n\
         outputs = [\"out\"]\n[\"acme.echo\".controls]\ntime_ms = 9000.0\nmode = \"TAPE\"\n\
         shimmer = 2\n"
    );
    (read(&text, &registry), text)
}

#[test]
fn another_version_runs_or_is_missing() {
    for (installed, saved) in [("1.2.0", "1.0.0"), ("1.2.0", "1.9.3"), ("0.3.0", "0.3.9")] {
        let (r, text) = with_version(installed, saved);
        let (m, s) = r.modules.of(&r.settings.patch).next().unwrap();
        assert_eq!(s.state, ModuleState::Installed, "{installed} {saved}");
        assert_eq!(
            r.report.note(),
            "1 unknown control kept, 1 value clamped, 1 invalid value ignored"
        );
        let panel = r.settings.ext[usize::from(m.inst)].unwrap();
        // clamped, the default of a switch not in the file, the default of an unknown step
        assert_eq!(panel.controls[..3], [2000.0, 0.0, 1.0]);
        // the file's values stay while the control is not moved
        let again = table(&written(&r));
        let controls = &again["acme.echo"]["controls"];
        assert_eq!(controls["time_ms"].as_float(), Some(9000.0), "{text}");
        assert_eq!(controls["mode"].as_str(), Some("TAPE"));
        assert_eq!(controls["shimmer"].as_integer(), Some(2));
        assert_eq!(
            again["acme.echo"]["module_version"].as_str(),
            Some(installed)
        );
        // a moved control is written
        let mut moved = r;
        moved.settings.ext[usize::from(m.inst)]
            .as_mut()
            .unwrap()
            .controls[0] = 40.0;
        let t = table(&written(&moved));
        assert_eq!(t["acme.echo"]["controls"]["time_ms"].as_float(), Some(40.0));
    }
    for (installed, saved) in [("2.0.1", "1.2.0"), ("0.4.0", "0.3.0"), ("1.0.0", "latest")] {
        let (r, text) = with_version(installed, saved);
        let (_, s) = r.modules.of(&r.settings.patch).next().unwrap();
        let ModuleState::Missing { why, installed: v } = s.state else {
            panic!("{installed} runs {saved}");
        };
        assert_eq!((why, s.title().as_str()), (Why::OtherVersion, "Echo"));
        assert!(v.is_some());
        let note = r.report.note();
        assert!(
            note.ends_with(&format!("({installed} is installed)")),
            "{note}"
        );
        assert_eq!(table(&written(&r))["acme.echo"], table(&text)["acme.echo"]);
    }
}

/// A port or a control jack the installed version does not have, and a latency that leaves no
/// room: nothing is lost.
#[test]
fn what_an_installed_module_cannot_take_is_kept() {
    let (_dir, only) = registry(&[ECHO]);
    let text = "format = \"OpenRB-F38 Master Rack\"\nversion = 5\nrack = [\"lfo\", \
        \"acme.echo\"]\n[\"acme.echo\"]\n[[audio]]\nfrom = \"master_in.key808\"\n\
        to = \"acme.echo.side\"\n[[cv]]\nfrom = \"lfo1.out1\"\nto = \"acme.echo.shimmer\"\n\
        trim = 0.25\ncolor = \"blue\"\n[cv_trim]\n\"acme.echo.shimmer\" = 0.25\n";
    let r = read(text, &only);
    let (_, s) = r.modules.of(&r.settings.patch).next().unwrap();
    assert!(matches!(
        s.state,
        ModuleState::Missing {
            why: Why::Ports,
            ..
        }
    ));
    assert_eq!(r.settings.patch.cables().count(), 1);
    // without the cable it runs, and keeps the CV cable to the control it does not have
    let text = text.replace("acme.echo.side", "acme.echo.in");
    let r = read(&text, &only);
    let (_, s) = r.modules.of(&r.settings.patch).next().unwrap();
    assert_eq!(s.state, ModuleState::Installed);
    assert!(r.settings.cv.is_empty());
    assert_eq!(r.report.note(), "");
    let t = table(&written(&r));
    assert_eq!(t["cv"].as_array(), table(&text)["cv"].as_array());
    assert_eq!(t["cv_trim"], table(&text)["cv_trim"]);
    // two long delays in a row do not fit: they pass the audio, cabled as before
    let (_dir, long) = registry(&[Fake {
        latency: 4096,
        ..ECHO
    }]);
    let text = "format = \"OpenRB-F38 Master Rack\"\nversion = 5\nrack = [\"acme.echo\", \
        \"acme.echo#2\"]\n[[audio]]\nfrom = \"master_in.mix\"\nto = \"acme.echo.in\"\n\
        [[audio]]\nfrom = \"acme.echo.out\"\nto = \"acme.echo#2.in\"\n";
    let r = read(text, &long);
    assert_eq!(
        (r.report.audio_dropped, r.settings.patch.cables().count()),
        (0, 2)
    );
    assert!(r.report.note().contains("latency"), "{}", r.report.note());
}

#[test]
fn entries_that_are_no_modules_are_dropped() {
    let text = "format = \"OpenRB-F38 Master Rack\"\nversion = 5\nrack = [\"acme.echo\", \
        \"acme.echo#1\", \"acme.echo#9\", \"orb.thing\", \"Acme.Echo\", \"sparkle\"]\n\
        [\"acme.other\"]\nactive = true\n";
    let r = from_text_colored(text).unwrap();
    assert_eq!(r.report.modules_dropped, 6, "{}", r.report.note());
    assert_eq!(r.settings.patch.len(), 1);
    // version 4 knows no third-party module
    let old = from_text_colored(&text.replace("version = 5", "version = 4")).unwrap();
    assert!(old.settings.patch.is_empty());
    let new = text.replace("version = 5", "version = 6");
    assert!(
        from_text_colored(&new)
            .unwrap_err()
            .contains("reads up to 5")
    );
}

#[test]
fn a_file_of_garbage_does_not_panic() {
    let (dir, registry) = registry(&[ECHO, DUCK]);
    let good = built(&registry).text();
    let mut x = 0x2545_f491_u64;
    let mut next = |n: usize| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x % n as u64) as usize
    };
    let lines: Vec<&str> = good.lines().collect();
    let mut read_some = 0;
    for _ in 0..600 {
        // a few lines of the good file lost, repeated or with a byte changed
        let mut l: Vec<Vec<u8>> = lines.iter().map(|l| l.as_bytes().to_vec()).collect();
        for _ in 0..=next(4) {
            let i = next(l.len());
            match next(4) {
                0 => {
                    l.remove(i);
                }
                1 => {
                    let line = l[next(l.len())].clone();
                    l.insert(i, line);
                }
                _ => {
                    if !l[i].is_empty() {
                        let at = next(l[i].len());
                        l[i][at] = b" .#=[]\"019az-_{},\n"[next(18)];
                    }
                }
            }
        }
        let text = String::from_utf8_lossy(&l.join(&b'\n')).into_owned();
        for r in [&registry, &Registry::default()] {
            if let Ok(read) = from_text_with(&text, r) {
                read_some += 1;
                let again = written(&read);
                from_text_with(&again, r).unwrap_or_else(|e| panic!("{e}: {again}"));
            }
        }
    }
    assert!(read_some > 100, "{read_some}");
    let file = dir.path().join("x.rbr");
    for len in [1, 100, 5000] {
        let bytes: Vec<u8> = (0..len).map(|_| next(256) as u8).collect();
        std::fs::write(&file, bytes).unwrap();
        assert!(read_rack(&file).is_err());
    }
    std::fs::write(&file, vec![b'#'; 4 * 1024 * 1024 + 1]).unwrap();
    assert!(read_rack(&file).unwrap_err().contains("too large"));
}

/// A module moved in the rack keeps everything through two saves with an edit of something
/// else between them, with the modules installed and without them.
#[test]
fn a_moved_module_keeps_its_values_over_two_saves() {
    let (_dir, registry) = registry(&[ECHO, DUCK]);
    let text = built(&registry).text();
    let keys = ["acme.echo", "acme.echo#2", "acme.duck"];
    for installed in [&registry, &Registry::default()] {
        let mut first = read(&text, installed);
        // the last of the three to the top
        let order: Vec<_> = first.modules.of(&first.settings.patch).collect();
        assert_eq!(order.len(), 3);
        let moved = order[2].0;
        first.settings.patch.move_to(moved, 0).unwrap();
        first.settings.banks[0].eq.output_db = 2.5;
        let saved = written(&first);
        let mut second = read(&saved, installed);
        assert_eq!(second.settings.patch.modules()[0].kind, ModuleKind::Ext);
        second.settings.banks[0].stereo.width = 1.5;
        let saved_again = written(&second);
        let last = read(&saved_again, installed);
        assert_eq!(written(&last), saved_again);
        assert_eq!(last.settings.banks[0].eq.output_db, 2.5);
        assert_eq!(last.settings.banks[0].stereo.width, 1.5);
        let (was, now) = (table(&text), table(&saved_again));
        for key in keys {
            assert_eq!(now[key], was[key], "{key}");
        }
        assert_eq!(now["cv_trim"], was["cv_trim"]);
        assert_eq!(now["rack"], table(&saved)["rack"]);
        assert_ne!(now["rack"], was["rack"]);
        assert_eq!(last.settings.cv.cables().count(), 3);
        assert_eq!(last.settings.patch.cables().count(), {
            first.settings.patch.cables().count()
        });
    }
}

/// A kept CV cable stays in the file until another cable takes its LFO output; then it is left
/// out, the save says so, and it is written again once the output is free.
#[test]
fn a_kept_cable_that_gives_way_is_reported() {
    let (_dir, registry) = registry(&[ECHO, DUCK]);
    let text = built(&registry).text()
        + "[[cv]]\nfrom = \"lfo1.out4\"\nto = \"acme.echo.shimmer\"\ntrim = 0.3\n";
    let mut r = read(&text, &registry);
    let has = |r: &RackRead| written(r).contains("acme.echo.shimmer");
    assert!(has(&r));
    assert_eq!(save_note(&r.settings, &r.modules), "");
    let from = CvSource::from_key("lfo1.out4").unwrap();
    let to = ParamRef::from_key("eq.band1.freq").unwrap();
    let cable = RackCvCable {
        from,
        to: to.into(),
        trim: 0.5,
    };
    r.settings.cv.plug(cable).unwrap();
    assert!(!has(&r));
    assert_eq!(
        save_note(&r.settings, &r.modules),
        "1 kept CV cable not saved: its LFO output has another cable"
    );
    r.settings.cv.unplug_input(to);
    assert!(has(&r));
    assert_eq!(save_note(&r.settings, &r.modules), "");
}

/// Appends `item(0)`, `item(1)`, ... to `text` until it is about `upto` bytes long.
fn fill(text: &mut String, upto: usize, item: impl Fn(usize) -> String) {
    for i in 0.. {
        if text.len() >= upto {
            return;
        }
        text.push_str(&item(i));
    }
}

const HEAD: &str = "format = \"OpenRB-F38 Master Rack\"\nversion = 5\n";

/// Files near the size limit with everything that is looked up: many distinct ids, cables,
/// port and control names, tables.
fn large_files() -> Vec<(&'static str, String)> {
    let full = 4 * 1024 * 1024 - 4096;
    // more modules than the rack takes, and cables between them
    let mut ids = format!("{HEAD}rack = [");
    fill(&mut ids, full / 2, |i| format!("\"ab.i{i}\","));
    ids.push_str("]\naudio = [");
    fill(&mut ids, full - 4, |i| {
        format!("{{from=\"ab.i{i}.out\",to=\"ab.i{}.in\"}},", i + 1)
    });
    ids.push_str("]\n");
    // a table for each of them
    let mut tables = format!("{HEAD}rack = [");
    let n = 60_000;
    (0..n).for_each(|i| tables.push_str(&format!("\"ab.i{i}\",")));
    tables.push_str("]\n");
    fill(&mut tables, full, |i| format!("[\"ab.i{i}\"]\n"));
    // one module with many cables, ports, controls and trims
    let many = |module: &str| {
        let mut t = format!("{HEAD}rack = [\"lfo\", \"{module}\"]\naudio = [");
        fill(&mut t, full / 4, |i| {
            format!("{{from=\"{module}.p{i}\",to=\"{module}.q{i}\"}},")
        });
        t.push_str("]\ncv = [");
        fill(&mut t, full / 2, |i| {
            let out = 1 + i % 4;
            format!("{{from=\"lfo1.out{out}\",to=\"{module}.c{i}\",color=\"cyan\"}},")
        });
        t.push_str("]\n[cv_trim]\n");
        fill(&mut t, full * 3 / 4, |i| {
            format!("\"{module}.c{i}\" = 0.1\n")
        });
        t.push_str(&format!("[\"{module}\".controls]\n"));
        fill(&mut t, full, |i| format!("c{i} = 1\n"));
        t
    };
    vec![
        ("modules", ids),
        ("tables", tables),
        ("a missing module", many("ab.mm")),
        ("an installed module", many("acme.echo")),
    ]
}

#[test]
fn large_files_are_read_in_bounded_time() {
    let (_dir, registry) = registry(&[ECHO, DUCK]);
    for (name, text) in large_files() {
        assert!(text.len() <= 4 * 1024 * 1024, "{name}: {}", text.len());
        let start = std::time::Instant::now();
        let r = read(&text, &registry);
        let again = written(&r);
        let took = start.elapsed();
        eprintln!("{name}: {} bytes, read and written in {took:?}", text.len());
        assert!(r.report.note().len() < 1000, "{name}: {}", r.report.note());
        // the modules were looked up: the rack took as many as it holds, or the one named
        let third = r.modules.of(&r.settings.patch).count();
        let expected = if name.starts_with('a') {
            1
        } else {
            MAX_MODULES
        };
        assert_eq!(third, expected, "{name}");
        assert!(again.len() <= 2 * text.len(), "{name}");
        // far above what a slow machine needs; a reader that is quadratic takes minutes
        assert!(took.as_secs() < 60, "{name}: {took:?}");
    }
}
