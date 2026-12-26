//! The modules folder: where it is (docs/third_party_modules.md 6.1), what a scan of it finds
//! (6.2, 6.4), and the files of a module that are read later.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::files::{self, FileError};
use crate::manifest::{Manifest, PartKind, is_id, parse_manifest};
use crate::preset::{Preset, parse_preset};
use crate::problem::{Problem, Problems, Severity, clip};
use crate::svg::{MAX_PANEL_BYTES, MAX_PART_BYTES, Viewbox, check_svg};
use crate::{MAX_MANIFEST_BYTES, MAX_PRESET_BYTES, MAX_PRESETS, MAX_WASM_BYTES};

/// The most module folders a scan reads; the rest are reported.
pub const MAX_MODULES_IN_FOLDER: usize = 256;
/// The most entries listed of the modules folder or of a `presets` folder.
const MAX_ENTRIES: usize = 4096;
/// `LICENSE` is not read by a scan; this only keeps an absurd file out.
const MAX_LICENSE_BYTES: u64 = 1024 * 1024;

/// Where the folder's path came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirSource {
    /// `--modules-dir`.
    Option,
    /// `ORB_MODULES_DIR`.
    Env,
    /// `modules` beside the settings file.
    Default,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModulesDir {
    pub path: PathBuf,
    pub source: DirSource,
}

/// The modules folder: `option` (`--modules-dir`), else `ORB_MODULES_DIR`, else `modules` beside
/// the settings file (`$ORB_UI_CONFIG`, else `OpenRB-338/ui.toml` in the configuration folder, as
/// `settings::default_file` of orb-ui). `None` when the system names no such folder.
pub fn modules_dir(option: Option<&Path>) -> Option<ModulesDir> {
    modules_dir_from(option, |name| std::env::var_os(name))
}

/// [`modules_dir`] with the environment as a function.
pub fn modules_dir_from(
    option: Option<&Path>,
    env: impl Fn(&str) -> Option<OsString>,
) -> Option<ModulesDir> {
    let var = |name| env(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let found = |path, source| Some(ModulesDir { path, source });
    if let Some(path) = option {
        return found(path.to_path_buf(), DirSource::Option);
    }
    if let Some(path) = var("ORB_MODULES_DIR") {
        return found(path, DirSource::Env);
    }
    if let Some(file) = var("ORB_UI_CONFIG") {
        return found(file.with_file_name("modules"), DirSource::Default);
    }
    let base = if cfg!(windows) {
        var("APPDATA")
    } else if let Some(x) = var("XDG_CONFIG_HOME") {
        Some(x)
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|h| h.join("Library/Application Support"))
    } else {
        var("HOME").map(|h| h.join(".config"))
    }?;
    found(base.join("OpenRB-338").join("modules"), DirSource::Default)
}

/// The modules folder could not be listed.
#[derive(Debug)]
pub struct ScanError {
    pub path: PathBuf,
    pub error: std::io::Error,
}

impl fmt::Display for ScanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: cannot read the modules folder: {}",
            self.path.display(),
            self.error
        )
    }
}

impl std::error::Error for ScanError {}

/// The modules of a folder, the usable ones and the others, sorted by id.
#[derive(Debug, Default)]
pub struct Registry {
    modules: Vec<ModuleEntry>,
    skipped: Vec<String>,
    truncated: bool,
}

impl Registry {
    /// Every module folder, to list. To use one, [`Registry::get`].
    pub fn modules(&self) -> &[ModuleEntry] {
        &self.modules
    }

    /// The folders past the first [`MAX_MODULES_IN_FOLDER`], not read.
    pub fn skipped(&self) -> &[String] {
        &self.skipped
    }

    /// Whether the folder has more entries than a scan lists.
    pub fn truncated(&self) -> bool {
        self.truncated
    }

    /// The module of this id, checked ([`ModuleEntry::checked`]).
    pub fn get(&self, id: &str) -> Result<Module<'_>, Unavailable> {
        let Some(entry) = self.modules.iter().find(|m| m.id == id) else {
            return Err(Unavailable::NotInstalled);
        };
        entry.checked().map_err(|p| Unavailable::Refused(p.clone()))
    }
}

/// Why [`Registry::get`] gives no module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unavailable {
    NotInstalled,
    /// Its first error, which names the file.
    Refused(Problem),
}

impl fmt::Display for Unavailable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Unavailable::NotInstalled => f.write_str("not installed"),
            Unavailable::Refused(problem) => problem.fmt(f),
        }
    }
}

/// One folder of the modules folder, as a list shows it. Its manifest and drawings are given only
/// by [`ModuleEntry::checked`].
#[derive(Debug)]
pub struct ModuleEntry {
    id: String,
    dir: PathBuf,
    /// There when `module.toml` has no error, also when another file has one.
    manifest: Option<Manifest>,
    has_panel_svg: bool,
    /// What the scan found.
    problems: Vec<Problem>,
    /// The drawings once they were needed: checked, or what is wrong with them.
    art: OnceLock<Result<Art, Vec<Problem>>>,
}

/// What is known of a module.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State<'a> {
    /// The scan found no error; the drawings have not been read.
    NotChecked,
    /// Its drawings were read and checked too.
    Good,
    /// Its first error, which names the file.
    Bad(&'a Problem),
}

/// A module that is fit to run: its manifest is valid and its drawings were checked.
#[derive(Clone, Copy, Debug)]
pub struct Module<'a> {
    entry: &'a ModuleEntry,
    manifest: &'a Manifest,
    art: &'a Art,
}

impl<'a> Module<'a> {
    pub fn manifest(&self) -> &'a Manifest {
        self.manifest
    }

    pub fn art(&self) -> &'a Art {
        self.art
    }

    /// The module's folder.
    pub fn dir(&self) -> &'a Path {
        &self.entry.dir
    }

    /// Reads `presets/*.toml` (4.5), in the byte order of the file names. A preset with an error
    /// is left out and reported.
    pub fn load_presets(&self) -> (Vec<Preset>, Vec<Problem>) {
        self.entry.read_presets(self.manifest)
    }
}

/// The checked drawings of a module, as texts ready for a renderer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Art {
    pub panel: Option<String>,
    /// By the path the manifest names, `parts/<name>.svg`.
    pub parts: BTreeMap<String, String>,
}

impl ModuleEntry {
    /// The folder's name, which is the module's id when the module is valid.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The manifest's name; like the next three, `None` when `module.toml` has an error.
    pub fn name(&self) -> Option<&str> {
        self.manifest.as_ref().map(|m| m.name.as_str())
    }

    pub fn author(&self) -> Option<&str> {
        self.manifest.as_ref().map(|m| m.author.as_str())
    }

    pub fn version(&self) -> Option<(u32, u32, u32)> {
        self.manifest.as_ref().map(|m| m.version)
    }

    pub fn license(&self) -> Option<&str> {
        self.manifest.as_ref().map(|m| m.license.as_str())
    }

    /// What the scan found, and what the drawings' check found once they were read.
    pub fn problems(&self) -> impl Iterator<Item = &Problem> {
        let art = match self.art.get() {
            Some(Err(found)) => found.as_slice(),
            _ => &[],
        };
        // A missing drawing is in the scan's list already.
        let new = art
            .iter()
            .filter(|p| !self.problems.iter().any(|q| q.file == p.file));
        self.problems.iter().chain(new)
    }

    /// What is known so far; reads nothing.
    pub fn state(&self) -> State<'_> {
        match self.problems().find(|p| p.is_error()) {
            Some(problem) => State::Bad(problem),
            None if self.art.get().is_some() => State::Good,
            None => State::NotChecked,
        }
    }

    /// The module for a rack or for drawing its front: the only way to its manifest and art. On
    /// the first need it reads and checks the drawings (6.2 step 2), so it reads files: call it
    /// off the UI's thread. The answer stays until a new scan. A module with an error is refused,
    /// with its first one, and nothing falls back to the rack's art (7.1).
    pub fn checked(&self) -> Result<Module<'_>, &Problem> {
        // The drawings are read only of a module the scan took.
        if let State::Bad(problem) = self.state() {
            return Err(problem);
        }
        // Without a manifest the scan has an error, so there is one here.
        if let Some(manifest) = &self.manifest
            && let Ok(art) = self.art.get_or_init(|| self.read_art(manifest))
        {
            return Ok(Module {
                entry: self,
                manifest,
                art,
            });
        }
        // The check just failed, and its problems are listed.
        Err(self.problems().find(|p| p.is_error()).unwrap_or(&NO_REASON))
    }

    fn read_art(&self, manifest: &Manifest) -> Result<Art, Vec<Problem>> {
        let mut art = Art::default();
        let mut problems = Vec::new();
        if self.has_panel_svg {
            // Without a height the manifest has an error, so there is one.
            let height = manifest.panel.height.unwrap_or_default();
            art.panel = self.drawing(
                "panel.svg",
                MAX_PANEL_BYTES,
                Viewbox::Panel { height },
                &mut problems,
            );
        }
        for path in part_paths(manifest) {
            if let Some(text) = self.drawing(path, MAX_PART_BYTES, Viewbox::Knob, &mut problems) {
                art.parts.insert(path.to_string(), text);
            }
        }
        if problems.is_empty() {
            Ok(art)
        } else {
            Err(problems)
        }
    }

    fn drawing(
        &self,
        path: &str,
        max: u64,
        viewbox: Viewbox,
        problems: &mut Vec<Problem>,
    ) -> Option<String> {
        let bytes = match files::read(&self.dir, path, max) {
            Ok(bytes) => bytes,
            Err(e) => {
                let mut p = Problems::new(path);
                file_problem(&mut p, e);
                problems.extend(p.into_vec());
                return None;
            }
        };
        let found = check_svg(path, &bytes, viewbox);
        if !found.is_empty() {
            problems.extend(found);
            return None;
        }
        let text = String::from_utf8(bytes).ok()?;
        Some(text.strip_prefix('\u{feff}').unwrap_or(&text).to_string())
    }

    fn read_presets(&self, manifest: &Manifest) -> (Vec<Preset>, Vec<Problem>) {
        let mut presets: Vec<Preset> = Vec::new();
        let mut problems = Vec::new();
        let dir = self.dir.join("presets");
        let mut folder = Problems::new("presets");
        let names = match fs::symlink_metadata(&dir) {
            Ok(meta) if meta.is_dir() => {
                let is_toml = |n: &OsStr| Path::new(n).extension().is_some_and(|x| x == "toml");
                match files::list(&dir, MAX_ENTRIES, is_toml) {
                    Ok((names, _)) => names,
                    Err(e) => {
                        folder.error("$", e.to_string(), "a folder that can be read");
                        Vec::new()
                    }
                }
            }
            // The scan reports what else is there.
            _ => Vec::new(),
        };
        let mut toml = names;
        if toml.len() > MAX_PRESETS {
            folder.error(
                "$",
                format!("{} presets", toml.len()),
                "at most 64; the others are left out",
            );
            toml.truncate(MAX_PRESETS);
        }
        problems.extend(folder.into_vec());
        for name in toml {
            let file = format!("presets/{}", name.to_string_lossy());
            let mut p = Problems::new(&file);
            let text = match name.to_str() {
                Some(name) => files::read(&dir, name, MAX_PRESET_BYTES),
                None => Err(FileError::Bad(
                    "a name that is not Unicode".to_string(),
                    "a Unicode name".to_string(),
                )),
            };
            match text.map(String::from_utf8) {
                Ok(Ok(text)) => {
                    let (preset, found) = parse_preset(&file, &text, manifest);
                    problems.extend(found);
                    match preset {
                        Some(a) if presets.iter().any(|b| b.name == a.name) => p.error(
                            "name",
                            format!("{:?} again", a.name),
                            "a name no other preset has",
                        ),
                        preset => presets.extend(preset),
                    }
                }
                Ok(Err(_)) => p.error("$", "bytes that are not UTF-8", "TOML in UTF-8"),
                Err(e) => file_problem(&mut p, e),
            }
            problems.extend(p.into_vec());
        }
        (presets, problems)
    }

    /// Every problem of the module's files: the scan's, the drawings' and the presets'
    /// (for `orb module check`).
    pub fn all_problems(&self) -> Vec<Problem> {
        // The drawings are checked here also when the scan found an error.
        if let Some(manifest) = &self.manifest {
            self.art.get_or_init(|| self.read_art(manifest));
        }
        let mut all: Vec<Problem> = self.problems().cloned().collect();
        if let Some(manifest) = &self.manifest {
            all.extend(self.read_presets(manifest).1);
        }
        all
    }
}

/// For a refusal without a listed error, which the checks do not produce.
static NO_REASON: Problem = Problem {
    severity: Severity::Error,
    file: String::new(),
    key: String::new(),
    found: String::new(),
    expected: String::new(),
};

/// Each drawing the knobs name, once.
fn part_paths(manifest: &Manifest) -> Vec<&str> {
    let mut paths: Vec<&str> = manifest
        .panel
        .parts
        .iter()
        .filter_map(|p| match &p.kind {
            PartKind::Knob { art: Some(art), .. } => Some([&art.body, &art.pointer]),
            _ => None,
        })
        .flatten()
        .map(String::as_str)
        .collect();
    paths.sort_unstable();
    paths.dedup();
    paths
}

fn file_problem(p: &mut Problems, error: FileError) {
    match error {
        FileError::Missing => p.error("$", "no file", "the file"),
        FileError::Bad(found, expected) => p.error("$", found, &expected),
    }
}

/// Looks at one module's folder, as a scan does: `module.toml` is read and checked, of the other
/// files the presence and the size.
pub fn read_module(dir: &Path) -> ModuleEntry {
    let name = dir.file_name().map(|n| n.to_string_lossy().into_owned());
    let id = name.unwrap_or_default();
    let mut entry = ModuleEntry {
        id: id.clone(),
        dir: dir.to_path_buf(),
        manifest: None,
        has_panel_svg: false,
        problems: Vec::new(),
        art: OnceLock::new(),
    };
    let mut folder = Problems::new("");
    if !is_id(&id) {
        folder.error(
            "folder name",
            format!("{id:?}"),
            "the module's id, vendor.name in lower case",
        );
    }
    entry.problems = folder.into_vec();

    let mut check = |file: &str, max: u64| -> bool {
        let mut p = Problems::new(file);
        let found = files::find(dir, file, max);
        let there = !matches!(found, Err(FileError::Missing));
        if let Err(e) = found {
            file_problem(&mut p, e);
        }
        entry.problems.extend(p.into_vec());
        there
    };
    check("dsp.wasm", MAX_WASM_BYTES);
    check("LICENSE", MAX_LICENSE_BYTES);
    // panel.svg is optional.
    let mut panel = Problems::new("panel.svg");
    entry.has_panel_svg = match files::find(dir, "panel.svg", MAX_PANEL_BYTES) {
        Ok(_) => true,
        Err(FileError::Missing) => false,
        Err(e) => {
            file_problem(&mut panel, e);
            true
        }
    };
    entry.problems.extend(panel.into_vec());

    let mut p = Problems::new("presets");
    if let Ok(meta) = fs::symlink_metadata(dir.join("presets"))
        && !meta.is_dir()
    {
        p.error("$", "a link or a file", "a folder");
    }
    entry.problems.extend(p.into_vec());

    let mut p = Problems::new("module.toml");
    match files::read(dir, "module.toml", MAX_MANIFEST_BYTES).map(String::from_utf8) {
        Ok(Ok(text)) => {
            let (manifest, found) = parse_manifest(&text, &id, entry.has_panel_svg);
            entry.problems.extend(found);
            entry.manifest = manifest;
        }
        Ok(Err(_)) => p.error("$", "bytes that are not UTF-8", "TOML in UTF-8"),
        Err(e) => file_problem(&mut p, e),
    }
    entry.problems.extend(p.into_vec());

    if let Some(manifest) = &entry.manifest {
        for path in part_paths(manifest) {
            if let Err(e) = files::find(dir, path, MAX_PART_BYTES) {
                let mut p = Problems::new(path);
                file_problem(&mut p, e);
                entry.problems.extend(p.into_vec());
            }
        }
    }
    entry
}

/// The entry of a link in the modules folder: it is not followed.
fn link_entry(name: String, dir: PathBuf) -> ModuleEntry {
    let mut p = Problems::new("");
    p.error("$", "a link", "a folder: links are not followed");
    ModuleEntry {
        id: name,
        dir,
        manifest: None,
        has_panel_svg: false,
        problems: p.into_vec(),
        art: OnceLock::new(),
    }
}

/// Scans the modules folder. Its own path may be a link; nothing inside it is followed. Files in
/// it, and names that begin with a dot, are passed over. A default folder that is not there is an
/// empty one.
pub fn scan(dir: &ModulesDir) -> Result<Registry, ScanError> {
    let fail = |error| ScanError {
        path: dir.path.clone(),
        error,
    };
    let shown = |n: &OsStr| !n.as_encoded_bytes().starts_with(b".");
    let (names, truncated) = match files::list(&dir.path, MAX_ENTRIES, shown) {
        Ok(listed) => listed,
        Err(e) if e.kind() == ErrorKind::NotFound && dir.source == DirSource::Default => {
            return Ok(Registry::default());
        }
        Err(e) => return Err(fail(e)),
    };
    let mut registry = Registry {
        truncated,
        ..Registry::default()
    };
    for name in names {
        let path = dir.path.join(&name);
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        let link = meta.file_type().is_symlink();
        if !link && !meta.is_dir() {
            continue;
        }
        let shown = clip(&name.to_string_lossy());
        if registry.modules.len() == MAX_MODULES_IN_FOLDER {
            registry.skipped.push(shown);
        } else if link {
            registry.modules.push(link_entry(shown, path));
        } else {
            registry.modules.push(read_module(&path));
        }
    }
    Ok(registry)
}
