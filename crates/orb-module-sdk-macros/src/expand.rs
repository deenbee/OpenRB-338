//! From `module.toml` to the code of [`orb_module!`](crate::orb_module), as text.

use std::fmt::Write;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use orb_modules::manifest::{Control, ControlKind, Manifest, PartKind};
use orb_modules::{
    MAX_MANIFEST_BYTES, MAX_PANEL_BYTES, MAX_PART_BYTES, Problem, Viewbox, check_svg,
    parse_manifest,
};

/// The code for the type `module` with the manifest `file`, a path from the crate's folder `dir`;
/// or everything that is wrong with it.
pub fn expand(module: &str, dir: &Path, file: &str) -> Result<String, Vec<String>> {
    let path = dir.join(file);
    let bytes = read(&path, file, MAX_MANIFEST_BYTES).map_err(|e| vec![e])?;
    let text = String::from_utf8(bytes)
        .map_err(|_| vec![format!("{file}: bytes that are not UTF-8; expected TOML")])?;
    let folder = path.parent().unwrap_or(dir);
    let has_panel = folder.join("panel.svg").exists();
    // A crate's folder may have any name. Only an installed module's is its id, and that is
    // checked when the app reads it.
    let (manifest, found) = parse_manifest(&text, &id(&text), has_panel);
    let (errors, warnings): (Vec<Problem>, Vec<Problem>) =
        found.into_iter().partition(Problem::is_error);
    let Some(manifest) = manifest else {
        return Err(errors.iter().map(line).collect());
    };
    let drawings = drawings(&manifest, has_panel);
    let mut problems = check(&drawings, folder);
    for (what, names) in [
        (
            "control",
            manifest.controls.iter().map(|c| &c.key).collect(),
        ),
        ("meter", manifest.meters.iter().map(|m| &m.key).collect()),
    ] as [(&str, Vec<&String>); 2]
    {
        for (i, key) in names.iter().enumerate() {
            // The only words that not even `r#` makes a name of.
            if matches!(key.as_str(), "self" | "super" | "crate") {
                problems.push(format!(
                    "{file}: {what}[{i}].key: found {key:?}; expected another key: Rust has no \
                     field of that name"
                ));
            }
        }
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    let mut files = vec![path.clone()];
    files.extend(drawings.iter().map(|(file, _)| folder.join(file)));
    Ok(code(module, &files, &manifest, &warnings))
}

/// The bytes of the file `path`, which the messages call `name`. A file of more than `max` bytes
/// is not read.
fn read(path: &Path, name: &str, max: u64) -> Result<Vec<u8>, String> {
    let unreadable = |e: std::io::Error| format!("{name}: cannot be read: {e}");
    let too_long = |len| format!("{name}: found {len} bytes; expected at most {max}");
    let file = fs::File::open(path).map_err(unreadable)?;
    let len = file.metadata().map_err(unreadable)?.len();
    if len > max {
        return Err(too_long(len));
    }
    let mut bytes = Vec::new();
    // One more than allowed, for a file that grows meanwhile.
    file.take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(unreadable)?;
    if bytes.len() as u64 > max {
        return Err(too_long(bytes.len() as u64));
    }
    Ok(bytes)
}

/// `module.id` of the manifest, empty if it has none (which the reader then reports).
fn id(text: &str) -> String {
    let table = toml::from_str::<toml::Table>(text.strip_prefix('\u{feff}').unwrap_or(text));
    let id = table
        .ok()
        .and_then(|t| Some(t.get("module")?.get("id")?.as_str()?.to_string()));
    id.unwrap_or_default()
}

fn line(p: &Problem) -> String {
    let (file, key) = (&p.file, &p.key);
    format!("{file}: {key}: found {}; expected {}", p.found, p.expected)
}

/// The module's drawings, each once: `panel.svg` if there is one, and the knobs' own.
fn drawings(m: &Manifest, has_panel: bool) -> Vec<(&str, Viewbox)> {
    let mut files: Vec<(&str, Viewbox)> = Vec::new();
    if has_panel {
        let height = m.panel.height.unwrap_or_default();
        files.push(("panel.svg", Viewbox::Panel { height }));
    }
    for part in &m.panel.parts {
        if let PartKind::Knob { art: Some(art), .. } = &part.kind {
            for file in [&art.body, &art.pointer] {
                if !files.iter().any(|(f, _)| f == file) {
                    files.push((file, Viewbox::Knob));
                }
            }
        }
    }
    files
}

/// What is wrong with the drawings, which are in `folder`.
fn check(drawings: &[(&str, Viewbox)], folder: &Path) -> Vec<String> {
    let mut problems = Vec::new();
    for (file, viewbox) in drawings {
        let max = match viewbox {
            Viewbox::Panel { .. } => MAX_PANEL_BYTES,
            Viewbox::Knob => MAX_PART_BYTES,
        };
        match read(&folder.join(file), file, max) {
            Ok(bytes) => problems.extend(check_svg(file, &bytes, *viewbox).iter().map(line)),
            Err(e) => problems.push(e),
        }
    }
    problems
}

/// The value of a control as the ABI has it: its default, its least and its largest.
fn range(c: &Control) -> [f64; 3] {
    match &c.kind {
        ControlKind::Continuous {
            min, max, default, ..
        } => [*default, *min, *max],
        ControlKind::Switch { default } => [f64::from(u8::from(*default)), 0.0, 1.0],
        ControlKind::Stepped { steps, default } => {
            [*default as f64, 0.0, steps.len().saturating_sub(1) as f64]
        }
    }
}

const SDK: &str = "::orb_module_sdk";

/// `files` are those the macro read.
fn code(module: &str, files: &[PathBuf], m: &Manifest, warnings: &[Problem]) -> String {
    let mut out = String::new();
    // Cargo runs the macro again when one of these changes or goes. A file that is not there
    // cannot be named: a `panel.svg` that comes later is seen when something else changes.
    for file in files {
        let file = file.to_string_lossy();
        out += &format!("const _: &[u8] = ::core::include_bytes!({file:?});\n");
    }
    // A macro has no other way to give a warning. A load ignores an unknown key.
    for w in warnings {
        let w = line(w);
        out += &format!(
            "const _: () = {{ #[deprecated(note = {w:?})] const MODULE_TOML: () = (); \
             MODULE_TOML }};\n"
        );
    }
    controls(&mut out, m);
    changed(&mut out, m);
    meters(&mut out, m);

    let keys: String = m.meters.iter().map(|x| format!("{:?}, ", x.key)).collect();
    let infos: String = m
        .controls
        .iter()
        .map(|c| {
            let [default, min, max] = range(c);
            let whole = !matches!(c.kind, ControlKind::Continuous { .. });
            format!(
                "{SDK}::abi::ControlInfo {{ key: {:?}, default: {default:?}f64, \
                 min: {min:?}f64, max: {max:?}f64, whole: {whole} }}, ",
                c.key
            )
        })
        .collect();
    let (inputs, outputs) = (m.inputs.len(), m.outputs.len());
    out += &format!(
        "/// The audio, the controls and the meters of one block.\n\
         #[allow(dead_code)]\n\
         pub type Io<'a> = {SDK}::Io<'a, {module}>;\n\
         impl {SDK}::abi::Interface for {module} {{\n\
         type Controls = Controls;\n\
         type Changed = Changed;\n\
         type Meters = Meters;\n\
         const INPUTS: usize = {inputs};\n\
         const OUTPUTS: usize = {outputs};\n\
         const CONTROLS: &'static [{SDK}::abi::ControlInfo] = &[{infos}];\n\
         const METERS: &'static [&'static str] = &[{keys}];\n\
         }}\n"
    );
    exports(&mut out, module);
    out
}

fn controls(out: &mut String, m: &Manifest) {
    let (mut fields, mut read, mut defaults) = (String::new(), String::new(), String::new());
    for (k, c) in m.controls.iter().enumerate() {
        let (key, label) = (&c.key, &c.label);
        let [default, min, max] = range(c);
        // The label is a text of the file, so it goes through `{:?}`.
        let (doc, ty, from) = match &c.kind {
            ControlKind::Continuous { unit, .. } => {
                let unit = unit.as_deref().unwrap_or_default();
                (
                    format!("{label}, {min:?} to {max:?} {unit}"),
                    "f64",
                    format!("value({k})"),
                )
            }
            ControlKind::Switch { .. } => (
                format!("{label}, on or off"),
                "bool",
                format!("value({k}) != 0.0"),
            ),
            ControlKind::Stepped { steps, .. } => (
                format!("{label}, the number of the step: {}", steps.join(", ")),
                "usize",
                format!("value({k}) as usize"),
            ),
        };
        let default = match ty {
            "f64" => format!("{default:?}"),
            "bool" => (default != 0.0).to_string(),
            _ => (default as usize).to_string(),
        };
        let _ = writeln!(fields, "#[doc = {doc:?}] pub r#{key}: {ty},");
        let _ = writeln!(read, "r#{key}: {from},");
        let _ = writeln!(defaults, "r#{key}: {default},");
    }
    *out += &format!(
        "/// The controls of `module.toml`, with the CV cables in them.\n\
         #[derive(Clone, Copy, Debug, PartialEq)]\n\
         #[allow(dead_code)]\n\
         pub struct Controls {{\n{fields}}}\n\
         impl ::core::default::Default for Controls {{\n\
         /// The defaults of `module.toml`.\n\
         fn default() -> Self {{ Self {{ {defaults} }} }}\n}}\n\
         impl {SDK}::abi::ControlSet for Controls {{\n\
         #[allow(unused_variables)]\n\
         fn read(value: impl ::core::ops::Fn(usize) -> f64) -> Self {{\n\
         Self {{ {read} }}\n}}\n}}\n"
    );
}

fn changed(out: &mut String, m: &Manifest) {
    let mut methods = String::new();
    for (k, c) in m.controls.iter().enumerate() {
        let (key, doc) = (&c.key, format!("Whether {} changed.", c.label));
        let _ = writeln!(
            methods,
            "#[doc = {doc:?}] pub fn r#{key}(self) -> bool {{ self.0 & (1 << {k}) != 0 }}"
        );
    }
    *out += &format!(
        "/// Which controls changed since the last call.\n\
         #[derive(Clone, Copy, Debug, PartialEq, Eq)]\n\
         pub struct Changed(#[allow(dead_code)] u64);\n\
         #[allow(dead_code, clippy::wrong_self_convention, clippy::should_implement_trait)]\n\
         impl Changed {{\n{methods}}}\n\
         impl ::core::convert::From<u64> for Changed {{\n\
         fn from(bits: u64) -> Self {{ Self(bits) }}\n}}\n"
    );
}

fn meters(out: &mut String, m: &Manifest) {
    let (mut fields, mut write) = (String::new(), String::new());
    for (k, x) in m.meters.iter().enumerate() {
        let (key, doc) = (&x.key, format!("{}, {:?} to {:?}", x.label, x.min, x.max));
        let _ = writeln!(fields, "#[doc = {doc:?}] pub r#{key}: f64,");
        let _ = writeln!(write, "put({k}, self.r#{key});");
    }
    *out += &format!(
        "/// The meters of `module.toml`: a value stays until it is set again.\n\
         #[derive(Clone, Copy, Debug, Default, PartialEq)]\n\
         #[allow(dead_code)]\n\
         pub struct Meters {{\n{fields}}}\n\
         impl {SDK}::abi::MeterSet for Meters {{\n\
         #[allow(unused_variables, unused_mut)]\n\
         fn write(&self, mut put: impl ::core::ops::FnMut(usize, f64)) {{ {write} }}\n}}\n"
    );
}

/// The functions of ABI 1.0, in WebAssembly only: natively two modules may be in one program, and
/// the tests do not need them. The attribute is the one unsafe thing in a module (another
/// function of the same name in the program would be called instead); the names that begin with
/// `orb_` are reserved for these six.
fn exports(out: &mut String, module: &str) {
    *out += &format!(
        "#[cfg(target_family = \"wasm\")]\nconst _: () = {{\n\
         ::std::thread_local! {{\n\
         static INSTANCE: {SDK}::abi::Instance<{module}> =\n\
         const {{ {SDK}::abi::Instance::new() }};\n}}\n"
    );
    let instance = "INSTANCE.with(|i| i.";
    for (name, args, result, body) in [
        ("abi", "", "i32", format!("{SDK}::abi::ABI")),
        (
            "init",
            "sample_rate: f64, max_block: i32",
            "i32",
            format!("{instance}init(sample_rate, max_block))"),
        ),
        ("layout", "", "i32", format!("{SDK}::abi::layout()")),
        ("reset", "", "()", format!("{instance}reset())")),
        (
            "controls",
            "changed: i64",
            "()",
            format!("{instance}controls(changed))"),
        ),
        (
            "process",
            "frames: i32",
            "i32",
            format!("{instance}process(frames))"),
        ),
    ] {
        *out += &format!(
            "#[unsafe(no_mangle)]\n\
             pub extern \"C\" fn orb_{name}({args}) -> {result} {{ {body} }}\n"
        );
    }
    *out += "};\n";
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "format = \"orb-module\"\nmanifest = 1\n[module]\nid = \"acme.thing\"\n\
        name = \"Thing\"\nversion = \"1.0.0\"\nabi = \"1.0\"\nauthor = \"Acme\"\n\
        license = \"GPL-3.0-only\"\n[[output]]\nkey = \"out\"\nlabel = \"OUT\"\n";

    fn made(rest: &str) -> Result<String, Vec<String>> {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("module.toml"), format!("{HEAD}{rest}")).unwrap();
        expand("Thing", tmp.path(), "module.toml")
    }

    fn control(rest: &str) -> String {
        format!("[[control]]\nkey = \"gain\"\nlabel = \"GAIN\"\nkind = \"continuous\"\n{rest}")
    }

    #[test]
    fn a_field_per_key() {
        let text = control("min = -1\nmax = 1e9\ndefault = 0.5\nunit = \"dB\"\n")
            + "[[control]]\nkey = \"type\"\nlabel = \"TYPE\"\nkind = \"stepped\"\n\
               steps = [\"A\", \"B\\\"\"]\ndefault = 1\n\
               [[control]]\nkey = \"any\"\nlabel = \"ANY\"\nkind = \"switch\"\ndefault = true\n\
               [[meter]]\nkey = \"wet\"\nlabel = \"WET\"\nmin = 0\nmax = 1\nhold = \"max\"\n";
        let code = made(&text).unwrap();
        for part in [
            "pub r#gain: f64,",
            "pub r#type: usize,",
            "pub r#any: bool,",
            "pub r#wet: f64,",
            "fn r#type(self) -> bool { self.0 & (1 << 1) != 0 }",
            "key: \"gain\", default: 0.5f64, min: -1.0f64, max: 1000000000.0f64, whole: false",
            "key: \"any\", default: 1.0f64, min: 0.0f64, max: 1.0f64, whole: true",
            "const INPUTS: usize = 0;",
            "const OUTPUTS: usize = 1;",
        ] {
            assert!(code.contains(part), "{part}\n{code}");
        }
    }

    #[test]
    fn errors_name_the_file_and_the_key() {
        let bad = control("min = 2\nmax = 1\ndefault = \"x\"\n");
        let errors = made(&bad).unwrap_err();
        assert!(
            errors
                .iter()
                .any(|e| e.starts_with("module.toml: control[0].max: found 1.0;"))
        );
        assert!(
            errors
                .iter()
                .any(|e| e.starts_with("module.toml: control[0].default: "))
        );
        assert_eq!(errors.len(), 2, "{errors:?}");

        let errors = made("= 3").unwrap_err();
        assert!(
            errors[0].starts_with("module.toml: $: found line 13:"),
            "{errors:?}"
        );

        let named = "[[meter]]\nkey = \"self\"\nlabel = \"S\"\nmin = 0\nmax = 1\nhold = \"max\"\n";
        let errors = made(named).unwrap_err();
        assert!(errors[0].starts_with("module.toml: meter[0].key: found \"self\""));

        let errors = expand("T", Path::new("no such folder"), "module.toml").unwrap_err();
        assert!(errors[0].starts_with("module.toml: cannot be read: "));
    }

    #[test]
    fn an_unknown_key_is_a_warning() {
        let code = made(&control("min = 0\nmax = 1\ndefault = 0\ncurv = \"log\"\n")).unwrap();
        assert!(code.contains("module.toml: control[0].curv: found an unknown key"));
        assert!(!made("").unwrap().contains("deprecated"));
    }

    /// The drawings are checked too, by the app's own rules.
    #[test]
    fn a_bad_drawing_is_an_error() {
        let tmp = tempfile::tempdir().unwrap();
        let write = |name: &str, text: &str| fs::write(tmp.path().join(name), text).unwrap();
        write(
            "module.toml",
            &format!(
                "{HEAD}{}[panel]\nheight = 100\n[[panel.part]]\nkind = \"knob\"\ncontrol = \
                 \"gain\"\nx = 100\ny = 50\nbody = \"parts/a.svg\"\npointer = \"parts/b.svg\"\n",
                control("min = 0\nmax = 1\ndefault = 0\n")
            ),
        );
        let svg = |inside: &str, box_: &str| {
            format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{box_}\">{inside}</svg>")
        };
        write("panel.svg", &svg("<text>A</text>", "0 0 840 100"));
        fs::create_dir(tmp.path().join("parts")).unwrap();
        write("parts/a.svg", &svg("", "0 0 40 40"));
        let errors = expand("T", tmp.path(), "module.toml").unwrap_err();
        assert_eq!(errors.len(), 2, "{errors:?}");
        assert!(errors[0].starts_with("panel.svg: ") && errors[0].contains("text"));
        assert!(errors[1].starts_with("parts/b.svg: cannot be read: "));
        write("panel.svg", &svg("", "0 0 840 100"));
        write("parts/b.svg", &svg("", "0 0 40 40"));
        let code = expand("T", tmp.path(), "module.toml").unwrap();
        // Cargo watches the files that the code includes.
        assert_eq!(code.matches("include_bytes!").count(), 4);
        for file in ["module.toml", "panel.svg", "parts/a.svg", "parts/b.svg"] {
            assert!(code.contains(&format!("{file}\");")), "{file}\n{code}");
        }

        write("parts/a.svg", &" ".repeat(MAX_PART_BYTES as usize + 1));
        write("panel.svg", &" ".repeat(MAX_PANEL_BYTES as usize + 1));
        let errors = expand("T", tmp.path(), "module.toml").unwrap_err();
        let too_long =
            |file, max| format!("{file}: found {} bytes; expected at most {max}", max + 1);
        assert_eq!(
            errors,
            [
                too_long("panel.svg", MAX_PANEL_BYTES),
                too_long("parts/a.svg", MAX_PART_BYTES)
            ]
        );
        write("module.toml", &" ".repeat(MAX_MANIFEST_BYTES as usize + 1));
        let errors = expand("T", tmp.path(), "module.toml").unwrap_err();
        assert_eq!(errors, [too_long("module.toml", MAX_MANIFEST_BYTES)]);
    }
}
