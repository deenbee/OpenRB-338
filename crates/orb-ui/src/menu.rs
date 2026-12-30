//! The menu (task-047): load, save and export the song, choose its mod, the Vintage sound flag
//! and the keyboard mode, with the unsaved-changes prompt. Nothing else of the original's menu.
//!
//! What each item does (docs/ui_spec.md section 18):
//! - **File**: New (Ctrl/Cmd+N: the state of the app's start), Open (Ctrl/Cmd+O), Save (Ctrl/Cmd+S;
//!   the texts come from [`crate::shortcuts`]; a song that was never saved goes to Save As), Save
//!   As, Info ([`crate::info`]), Export loop as audio file. The browser (task-046) returns paths
//!   only; the writes happen here and their errors are shown in the message box
//!   ([`crate::error_box`]).
//! - **Mods**: "Standard ReBirth", the mods of the Mods folder (one entry per INFO menu name, as
//!   the original's Mods menu: `sub_40C163`, docs/rbm.md section 14), and a file picked in the
//!   browser. A choice is the original's `sub_42D80D` -> `sub_426FB3`: the song is marked modified,
//!   the new kit goes to the player as song msg 19 ([`crate::link::Link::set_mod`]) and a save
//!   writes the new name. With the preference "Play Mod Startup Sound" on
//!   ([`crate::settings::Settings::startup_sound`]) the new mod's startup sound plays, as it does
//!   when a song is opened and at the start ([`App::start`]), but only when the kit changes
//!   (task-099). "Demo Song" opens the `Demo.rbs` of the current mod as an unsaved song (task-094).
//! - **Options**: the Vintage ReBirth Synth Sound flag (GLOB byte 482; Edit menu item 323 of the
//!   original) and the keyboard mode (Ctrl/Cmd+F, Ctrl/Cmd+G; docs/ui_spec.md section 10).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError};

use eframe::egui::{
    self, Align, Color32, Context, Frame, Id, Key, Layout, Margin, Modal, Modifiers, RichText,
    Stroke, Ui,
};
use orb_cli::encode::Format;
use orb_cli::info::SongFacts;
use orb_cli::mods::{self, Kit, ModOpts, STANDARD};
use orb_cli::render::{DEFAULT_IDLE_BLOCKS, DEFAULT_QUALITY, Renderer, load_mod};
use orb_engine::frame::LoadRefused;
use orb_engine::samples::SampleSet;

use crate::app::App;
use crate::browser::{ExportFormat, Mode};
use crate::document::{self, Document};
use crate::keys::KeyMode;
use crate::masterrack::{FileRequest, RackMark};
use crate::palette::{INK, INK_DIM, SLATE_DARK, SLATE_LINE};
use crate::rack_file;
use crate::session;
use crate::shortcuts;

/// The height of the menu bar in points.
pub const MENU_H: f32 = 22.0;

/// What the unsaved-changes prompt guards: the action that waits for its answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Then {
    /// Open this song (it replaces the one open).
    Open(PathBuf),
    /// Open the demo song of this mod file ([`App::demo_song`]).
    Demo(PathBuf),
    /// Start over with the new song of the app's start ([`App::new_song`]).
    New,
    /// Open the song of the AI Song window's answer ([`App::import_now`], task-232).
    Import,
    /// Close the window.
    Quit,
}

/// Whether the file is an AI song (`NAME.orb.json`, docs/ai_song_format.md), by its name.
pub fn is_ai_song(path: &Path) -> bool {
    path.file_name().is_some_and(|n| {
        n.to_string_lossy()
            .to_ascii_lowercase()
            .ends_with(".orb.json")
    })
}

/// The prompt's answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Save,
    DontSave,
    Cancel,
}

/// A menu command.
#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    New,
    Open,
    /// File > AI Song...: the window to write an idea and import the AI's answer (task-232).
    AiSong,
    Save,
    SaveAs,
    Export,
    /// Opens the output mastering rack prototype.
    MasterRack,
    /// Opens ORB-TKR, the tracker-style editor of the song.
    Tracker,
    /// File > Info: the current song's information window.
    Info,
    /// Help > Keyboard Shortcuts.
    KeyHelp,
    /// Edit > All Automation: opens the scrollable song-automation overview.
    AllAutomation,
    /// Edit > All Patterns: opens the read-only overview of the four pattern sections.
    AllPatterns,
    /// Edit > Edit Notes (TB-303): opens the piano roll editor for TB-303 (0 or 1).
    Tb303PianoRoll(usize),
    /// Edit > Edit Steps: opens the step-grid editor for TR-808 (2) or TR-909 (3).
    DrumStepEditor(usize),
    /// Help > About.
    About,
    /// "Choose file..." of the Mods menu: the browser for a mod.
    ChooseModFile,
    /// A kit from the Mods menu (or a mod file the browser chose).
    UseKit(Kit),
    /// A variant in the submenu of mods that share an INFO name (task-151): plays it, or when
    /// it is the active one, toggles the preference ([`App::choose_variant`]).
    ChooseVariant(PathBuf),
    /// "Demo Song" of the Mods menu: the current mod's `Demo.rbs`.
    DemoSong,
    /// "Refresh List" of the Mods menu: reads the Mods folder again (task-101).
    RefreshMods,
    /// "Info" of the Mods menu: the current mod's splash and details (task-106).
    ModInfo,
    ToggleVintage,
    /// "Play Mod Startup Sound" of the Options menu (the original's Edit > Preferences).
    ToggleStartupSound,
    /// Show or hide the green frames on the automated controls (Options menu).
    ToggleShowAutomation,
    /// Switch between the classic and modern UI variants (Options menu).
    ToggleUiVariant,
    /// Set the classic skin's grainy panel tone (Options menu).
    SetGrainColor(crate::settings::GrainColor),
    /// Set the free hue of the classic skin's grain (Options menu, Custom).
    SetGrainHue(f32),
    /// Set the desk (around the panel) texture pattern (Options menu).
    SetDeskTexture(crate::settings::DeskTexture),
    /// Set the wood border style (Options menu).
    SetWoodBorder(crate::settings::WoodBorder),
    /// Set the audio output host (`None`: the default host; Options menu).
    SetAudioHost(Option<String>),
    /// Set the audio output device (`None`: the default device; Options menu).
    SetAudioDevice(Option<String>),
    /// Set the audio output sample rate (`None`: default; Options menu).
    SetAudioSampleRate(Option<u32>),
    SetKeyMode(KeyMode),
    CopyPatternMode,
    CopySongMode(crate::clipboard::CopyFilter, bool),
    Paste,
}

/// One entry of the Mods menu: a mod of the Mods folder, or the several mods that share an
/// INFO name (ignoring ASCII case; task-151) as one entry with a submenu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModEntry {
    /// The mod's file; of mods that share a name, the file the name resolves to: the preferred
    /// one, else the first by file name bytes ([`ModEntry::resolve`]).
    pub path: PathBuf,
    /// The INFO menu name (a file that is no mod has none and is not listed).
    pub name: String,
    /// Empty for a mod with a name of its own; else every file of the name in byte order.
    pub variants: Vec<ModVariant>,
}

/// One file of the submenu of mods that share a name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModVariant {
    pub path: PathBuf,
    /// The mod's INFO version ("1.2"); empty when it says "the app's version".
    pub version: String,
}

impl ModVariant {
    /// The file name.
    pub fn file_name(&self) -> String {
        self.path
            .file_name()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    /// The submenu text: the file name, then the version when there is one.
    pub fn label(&self) -> String {
        if self.version.is_empty() {
            self.file_name()
        } else {
            format!("{}  {}", self.file_name(), self.version)
        }
    }
}

impl ModEntry {
    /// Sets `path` to the file the entry's name resolves to: the variant named by `preferred`
    /// if there is one, else the first. Nothing for an entry with no variants.
    pub fn resolve(&mut self, preferred: Option<&str>) {
        let pick = self
            .variants
            .iter()
            .find(|v| Some(v.file_name().as_str()) == preferred)
            .or(self.variants.first());
        if let Some(v) = pick {
            self.path = v.path.clone();
        }
    }

    /// Whether `p` is this entry's mod or one of its variants.
    pub fn has(&self, p: &Path) -> bool {
        self.path == p || self.variants.iter().any(|v| v.path == p)
    }

    /// Every file of the entry.
    pub fn paths(&self) -> Vec<PathBuf> {
        if self.variants.is_empty() {
            vec![self.path.clone()]
        } else {
            self.variants.iter().map(|v| v.path.clone()).collect()
        }
    }
}

/// An export that runs on its own thread.
pub struct Job {
    rx: Receiver<Result<(), String>>,
    path: PathBuf,
}

impl App {
    // ---- the Mods folder ----------------------------------------------------------------

    /// The options `mods::resolve` and the Mods menu look for mods with: the settings' Mods
    /// folder first, then `ORB_MOD_DIR` and the default places (`ModOpts::mod_dir`).
    pub fn mod_opts(&self) -> ModOpts {
        ModOpts {
            mod_dir: self.settings.mods_dir.clone().filter(|d| d.is_dir()),
            ..ModOpts::default()
        }
    }

    /// The mods of the Mods folder, one entry per INFO name (ASCII case ignored), ordered by
    /// that name with ASCII case folded, lowercase first on a tie, then by path
    /// (`mod_name_order`, task-167). The files that share a name are the variants of one entry,
    /// in byte order of the file names, and the first of them owns the name (docs/rbm.md 11.3,
    /// task-151).
    pub fn list_mods(&self) -> Result<Vec<ModEntry>, String> {
        let dir = match self.mod_opts().mod_dir() {
            Ok(Some(d)) => d,
            Ok(None) => return Ok(Vec::new()),
            Err(orb_cli::Fail(_, m)) => return Err(m),
        };
        let found = mods::scan(&dir).map_err(|orb_cli::Fail(_, m)| m)?;
        let mut groups: Vec<(String, Vec<PathBuf>)> = Vec::new();
        for (path, name) in found {
            let Some(name) = name else { continue };
            match groups.iter_mut().find(|(n, _)| mods::names_match(n, &name)) {
                Some((_, files)) => files.push(path),
                None => groups.push((name, vec![path])),
            }
        }
        // by name, then by the owner's path as the last tie-break (it never fires, because
        // entries with equal names merged above, but it makes the order total)
        groups.sort_by(|(a, fa), (b, fb)| mod_name_order(a, b).then_with(|| fa[0].cmp(&fb[0])));
        Ok(groups
            .into_iter()
            .map(|(name, files)| {
                let variants = if files.len() < 2 {
                    Vec::new()
                } else {
                    files
                        .iter()
                        .map(|p| ModVariant {
                            path: p.clone(),
                            version: session::mod_info(p)
                                .ok()
                                .and_then(|i| i.version)
                                .map(|v| crate::mod_info::format_version(Some(v)))
                                .unwrap_or_default(),
                        })
                        .collect()
                };
                let mut e = ModEntry {
                    path: files[0].clone(),
                    name,
                    variants,
                };
                e.resolve(self.settings.preferred_mod(&e.name));
                e
            })
            .collect())
    }

    /// The variant of `entry` the preference names, when it is set and its file is there.
    pub fn preferred_variant<'a>(&self, entry: &'a ModEntry) -> Option<&'a ModVariant> {
        let f = self.settings.preferred_mod(&entry.name)?;
        entry.variants.iter().find(|v| v.file_name() == f)
    }

    /// Clicking the active variant of a shared name (task-151): it becomes the preferred file
    /// of the INFO name, kept in the settings; if it already is, the preference is cleared.
    /// The result is on the status line.
    fn toggle_preferred(&mut self, path: &Path) {
        let name = match session::mod_info(path) {
            Ok(i) => i.name,
            Err(e) => return self.fail(e),
        };
        let Some(file) = path.file_name().and_then(|f| f.to_str()) else {
            return self.fail("The file name is not valid UTF-8 and cannot be stored.");
        };
        let was = self.settings.preferred_mod(&name) == Some(file);
        self.settings
            .set_preferred_mod(&name, (!was).then_some(file));
        self.status = Some(if was {
            format!("No preferred file for the mod {name} any more")
        } else {
            format!("{file} is now the preferred file for the mod {name}")
        });
        // the Mods menu's entries follow the preference without reading the folder again
        let pref = self.settings.preferred_mod(&name).map(str::to_owned);
        if let Some(Ok(list)) = &mut self.mod_list {
            for e in list
                .iter_mut()
                .filter(|e| mods::names_match(&e.name, &name))
            {
                e.resolve(pref.as_deref());
            }
        }
        if let Err(e) = self.settings.save() {
            self.fail(e);
        }
    }

    /// A click on a variant of the Mods menu: the active one is made (or stops being) the
    /// preferred file; another one is played for the song, like any mod choice.
    pub fn choose_variant(&mut self, path: PathBuf) {
        if self.doc.kit == Kit::Mod(path.clone()) {
            self.action(|s| s.toggle_preferred(&path));
        } else {
            self.use_kit(Kit::Mod(path));
        }
    }

    /// Reads the Mods folder again (task-101): the Mods menu's list is read here and nowhere
    /// else, at the app's start, by Mods > Refresh List and when the Mods folder setting
    /// changes. The caches that depend on the folder's files go with it: the demo answer of
    /// the current mod and the splash picture of the mod window.
    pub fn refresh_mods(&mut self) {
        self.mod_list = Some(self.list_mods());
        self.demo_cache = None;
        self.splash = None;
    }

    /// Mods > Refresh List: [`App::refresh_mods`], then the result on the status line, as the
    /// export reports its end: "Mod list refreshed: N mods in <folder> (+a, -b)" with what
    /// changed against the previous list (by file), or a read error of the folder in the
    /// message box. The scan is synchronous and fast, so there is no "in progress" line.
    pub fn refresh_mods_reported(&mut self) {
        self.action(|s| s.refresh_mods_reported_now());
    }

    fn refresh_mods_reported_now(&mut self) {
        let paths = |l: &Option<Result<Vec<ModEntry>, String>>| -> Vec<PathBuf> {
            match l {
                Some(Ok(l)) => l.iter().flat_map(ModEntry::paths).collect(),
                _ => Vec::new(),
            }
        };
        let before = paths(&self.mod_list);
        self.refresh_mods();
        match &self.mod_list {
            Some(Ok(list)) => {
                let after = paths(&self.mod_list);
                let added = after.iter().filter(|p| !before.contains(p)).count();
                let removed = before.iter().filter(|p| !after.contains(p)).count();
                let folder = match self.mod_opts().mod_dir() {
                    Ok(Some(d)) => format!(" in {}", d.display()),
                    _ => String::new(),
                };
                let n = list.len();
                let s = if n == 1 { "" } else { "s" };
                self.status = Some(format!(
                    "Mod list refreshed: {n} mod{s}{folder} (+{added}, -{removed})"
                ));
            }
            Some(Err(e)) => {
                self.status = None;
                self.fail(e.clone());
            }
            None => {}
        }
    }

    /// The Mods menu's list as last read by [`App::refresh_mods`]; None before the first read.
    pub fn mods(&self) -> Option<&Result<Vec<ModEntry>, String>> {
        self.mod_list.as_ref()
    }

    /// What the Mods menu checks for the current song (task-093): whether "Standard ReBirth" is
    /// checked, and the index in `list` of the checked mod. The song's resolved kit decides: a
    /// mod is the entry of its file, so a mod the song names in another ASCII case is checked,
    /// and a mod chosen
    /// from outside the folder, or a song whose mod is missing (the built-in kit under another
    /// name), checks nothing. The original checks the item whose mod object is the active
    /// song's (`sub_40B977`, 0x40BF0C).
    pub fn mod_checks(&self, list: &[ModEntry]) -> (bool, Option<usize>) {
        match &self.doc.kit {
            Kit::Standard => (self.doc.mod_name == STANDARD, None),
            Kit::Mod(p) => (false, list.iter().position(|e| e.has(p))),
        }
    }

    /// The file of the mod called `mod_name` in the Mods folder: of the files that share the
    /// name, the preferred one if it is there, else the first by file name bytes (task-151).
    /// The one rule of the UI: a song open, and the Mods menu's entries
    /// ([`ModEntry::resolve`]) use it.
    pub fn resolve_mod_file(&self, mod_name: &str) -> Result<Option<PathBuf>, orb_cli::Fail> {
        match self.mod_opts().mod_dir()? {
            Some(dir) => {
                let pref = self.settings.preferred_mod(mod_name);
                mods::find_preferring(&dir, mod_name, pref)
            }
            None => Ok(None),
        }
    }

    /// The kit a song names: the standard kit, or the mod of that name in the Mods folder.
    /// A mod that is not there gives the standard kit and an error.
    fn kit_for(&mut self, mod_name: &str) -> Kit {
        if mod_name == STANDARD {
            return Kit::Standard;
        }
        match self.resolve_mod_file(mod_name) {
            Ok(Some(p)) => Kit::Mod(p),
            Ok(None) => {
                self.fail(format!(
                    "The mod \"{mod_name}\" was not found in the Mods folder; the built-in kit \
                     plays. Choose it in the Mods menu."
                ));
                Kit::Standard
            }
            Err(orb_cli::Fail(_, m)) => {
                self.fail(m);
                Kit::Standard
            }
        }
    }

    /// The drum samples of a kit: the built-in ones, or a mod's on top of them.
    fn kit_samples(&self, kit: &Kit) -> Result<Option<Arc<SampleSet>>, String> {
        match kit {
            Kit::Standard => Ok(self.samples.clone()),
            Kit::Mod(path) => {
                // a mod's missing slots come from the built-in kit
                let builtin = self
                    .samples
                    .clone()
                    .unwrap_or_else(rbm::standard::builtin_samples);
                load_mod(path, &builtin)
                    .map(|s| Some(Arc::new(s)))
                    .map_err(|orb_cli::Fail(_, m)| m)
            }
        }
    }

    // ---- opening ------------------------------------------------------------------------

    /// Opens the song at `path`: with unsaved changes first asks what to do with them.
    pub fn open_song(&mut self, path: &Path) {
        // an AI song (`NAME.orb.json`, task-232): the AI Song window's import, which asks
        // about unsaved changes itself and, on an error, shows the problems
        if is_ai_song(path) {
            self.open_ai_file(path);
            return;
        }
        if self.unsaved() && self.link.is_some() {
            self.prompt = Some(Then::Open(path.to_path_buf()));
        } else {
            self.open_now(path);
        }
    }

    /// Opens the song at `path` in the player, replacing the document; a failure goes to the
    /// message box and leaves the song open as it was.
    pub fn open_now(&mut self, path: &Path) {
        self.action(|s| s.open_now_inner(path));
    }

    fn open_now_inner(&mut self, path: &Path) {
        if self.link.is_none() {
            self.fail("There is no player to open the song in.");
            return;
        }
        match session::open_song(path) {
            Ok(opened) => self.adopt(path, opened),
            Err(e) => self.fail(e),
        }
    }

    /// Makes a song that was read the open document: its mod is looked up, the song is loaded
    /// with that kit.
    pub fn adopt(&mut self, path: &Path, opened: session::Opened) {
        self.action(|s| s.adopt_as(Some(path.to_path_buf()), opened, None));
    }

    /// Makes an imported AI song the open document: Untitled, on the mod it names
    /// ([`App::import_now`]).
    pub(crate) fn adopt_new(&mut self, opened: session::Opened) {
        self.adopt_as(None, opened, None);
    }

    /// [`App::adopt`] for a song that may have no file (`path` is `None`: Untitled) and may be
    /// given its mod (`forced`: the mod's INFO name and kit) instead of the one it names.
    fn adopt_as(
        &mut self,
        path: Option<PathBuf>,
        opened: session::Opened,
        forced: Option<(String, Kit)>,
    ) {
        let (mod_name, kit) = match forced {
            Some(f) => f,
            None => {
                let name = opened.engine.mod_name.clone();
                let kit = self.kit_for(&name);
                (name, kit)
            }
        };
        // a mod that does not load (not recrypted, unreadable) plays the built-in kit
        let (kit, samples) = match self.kit_samples(&kit) {
            Ok(s) => (kit, s),
            Err(e) => {
                self.fail(e);
                (Kit::Standard, self.samples.clone())
            }
        };
        let Some(link) = &mut self.link else {
            return;
        };
        // a song the node pool refuses opens no window (sub_40B575's STOP alert): the current
        // song, the panel and the document stay, and no startup sound plays
        if link.load(&opened.engine, samples, &mut self.panel).is_err() {
            self.fail(LoadRefused::ALERT);
            // the start song refused: the player keeps the built-in kit, which counts as the
            // kit that played, so a later song on it plays nothing (task-099)
            self.settled = true;
            return;
        }
        // the song document's constructor `sub_425C4D` opens the mod, then `sub_426C67`
        // (0x425FAB for a 1.x song, 0x426400 for an RBS song): the old song was closed first
        // (the unsaved prompt is the close's), so this song is its mod's only user
        self.settle(path, opened.source, opened.facts_1x, mod_name, kit);
    }

    /// Whether the current song's mod has a `Demo.rbs` (the Mods menu's "Demo Song"): never for
    /// the built-in kit. The answer for a mod file is kept until another mod is asked.
    pub fn has_demo(&mut self) -> bool {
        let Kit::Mod(p) = &self.doc.kit else {
            return false;
        };
        if let Some((cp, has)) = &self.demo_cache
            && cp == p
        {
            return *has;
        }
        let has = session::mod_has_demo(p);
        self.demo_cache = Some((p.clone(), has));
        has
    }

    /// Mods > Demo Song: opens the demo of the current song's mod, like [`App::open_song`]
    /// opens a file (the unsaved prompt first).
    pub fn demo_song(&mut self) {
        let Kit::Mod(p) = self.doc.kit.clone() else {
            return;
        };
        if self.unsaved() && self.link.is_some() {
            self.prompt = Some(Then::Demo(p));
        } else {
            self.open_demo_now(&p);
        }
    }

    /// Opens the `Demo.rbs` of the mod file `mod_path` as a song that was never saved
    /// (Untitled, so Save goes to Save As and never writes into the mod), on that mod. The
    /// load is [`App::adopt_as`]'s: the player stops the playing song, and a demo the node pool
    /// refuses opens nothing. A failure goes to the message box.
    pub fn open_demo_now(&mut self, mod_path: &Path) {
        self.action(|s| s.open_demo_inner(mod_path));
    }

    fn open_demo_inner(&mut self, mod_path: &Path) {
        if self.link.is_none() {
            self.fail("There is no player to open the song in.");
            return;
        }
        let label = format!("{}: {}", mod_path.display(), session::DEMO);
        let opened = session::mod_demo(mod_path).and_then(|b| session::open_bytes(&b, &label));
        let info = session::mod_info(mod_path);
        match (opened, info) {
            (Ok(mut opened), Ok(info)) => {
                // the song's mod is the mod it came from, whatever its GLOB names
                opened.source.glob.mod_name = info.name.clone();
                opened.source.glob.mod_ftp = info.ftp;
                opened.source.glob.mod_www = info.web;
                opened.engine.mod_name = info.name.clone();
                self.adopt_as(
                    None,
                    opened,
                    Some((info.name, Kit::Mod(mod_path.to_path_buf()))),
                );
            }
            (Err(e), _) | (_, Err(e)) => self.fail(e),
        }
    }

    /// The song is loaded in the player: its mod's startup sound plays when the preference is
    /// on and the kit changed (task-099), and the document is the song, not modified. The tail
    /// of [`App::adopt`] and [`App::fresh`].
    fn settle(
        &mut self,
        path: Option<PathBuf>,
        source: rbs::Song,
        facts_1x: Option<SongFacts>,
        mod_name: String,
        kit: Kit,
    ) {
        // only a changed kit plays its sound (task-099); the first song has no previous kit
        if !self.settled || self.doc.kit != kit {
            self.mod_opened();
        }
        self.settled = true;
        // the rack preset that sits beside the song file (`NAME.rbr`), if any
        let rack_file = path.as_deref().and_then(rack_file::beside);
        if let Some(path) = &path {
            self.note_recent_file(path);
        }
        self.doc = Document {
            source,
            facts_1x,
            path,
            // an imported AI song was never saved: closing asks first (task-232)
            modified: std::mem::take(&mut self.ai.mark_modified),
            mod_name,
            kit,
        };
        // A song without a saved rack gets the rack's default state (bypass, no cables:
        // task-215), not the previous song's; one with a `NAME.rbr` gets that rack.
        self.reset_rack();
        if let Some(file) = rack_file {
            match rack_file::read_rack_colored(&file) {
                Ok(read) => {
                    let (active, report) = (read.settings.active, read.report.clone());
                    self.master_rack.apply_read(read);
                    self.unread_rbr.read(&file);
                    self.status = Some(rack_file::loaded_message(&file, &report, active));
                }
                // a broken preset never blocks the song: it plays in bypass
                Err(e) => {
                    self.unread_rbr.failed(&file);
                    self.status = Some(format!(
                        "Master Rack preset not loaded (saving will first keep a .bak copy of \
                         it): {e}"
                    ));
                }
            }
        }
        self.rack_mark = RackMark::new(&self.master_rack);
        if let Some(link) = &mut self.link {
            let _ = link.player().set_rack(self.master_rack.settings);
        }
        self.events_seen = 0;
    }

    /// The app's start (`sub_480AA0`, docs/ui_spec.md section 18): the song named on the
    /// command line is opened ([`App::adopt`]); without one the new empty song stays, and its
    /// mod's startup sound plays as the original's Untitled song's on "Standard ReBirth"
    /// (`sub_40A50D` -> `sub_40A581` -> `sub_426CA8`, `sub_426C67` at 0x426D48) when the
    /// preference is on.
    pub fn start(&mut self, song: Option<(PathBuf, session::Opened)>) {
        self.refresh_mods();
        match song {
            // an AI song on the command line is a never-saved song, not the file's own
            Some((path, opened)) if is_ai_song(&path) => {
                self.ai.mark_modified = true;
                self.action(|s| s.adopt_new(opened));
                self.ai.mark_modified = false;
            }
            Some((path, opened)) => self.adopt(&path, opened),
            None => self.fresh(),
        }
    }

    /// The state of an app started without a song: the empty song, Untitled, on the standard
    /// mod, not modified, stopped, the panel at its values; its mod's startup sound plays when
    /// the preference is on and the kit changed ([`App::mod_opened`], task-099). The settings
    /// stay. [`App::start`] and File > New
    /// ([`App::new_now`]) both come here. Without a player there is nothing to load: the
    /// panel and the document are made new.
    fn fresh(&mut self) {
        if self.link.is_none() {
            self.panel = crate::model::Panel::new();
            self.settle(
                None,
                rbs::Song::empty(),
                None,
                STANDARD.into(),
                Kit::Standard,
            );
            return;
        }
        let samples = self.samples.clone();
        if let Some(link) = &mut self.link {
            link.load_new(samples, &mut self.panel);
        }
        self.settle(
            None,
            rbs::Song::empty(),
            None,
            STANDARD.into(),
            Kit::Standard,
        );
    }

    /// File > New: with unsaved changes first asks what to do with them.
    pub fn new_song(&mut self) {
        if self.unsaved() && self.link.is_some() {
            self.prompt = Some(Then::New);
        } else {
            self.new_now();
        }
    }

    /// Replaces the open song with the start state (`Link::load_new` stops the playing song).
    pub fn new_now(&mut self) {
        self.fresh();
    }

    /// `sub_426C67` after a song's mod was opened by its only user (word +1088 is 1,
    /// 0x426C6E): top-level msg 58, the mod's startup sound, when "Play Mod Startup Sound" is
    /// on (`sub_4098C3` at 0x426C85).
    fn mod_opened(&mut self) {
        if !self.settings.startup_sound {
            return;
        }
        if let Some(link) = &mut self.link {
            link.startup_sound();
        }
    }

    // ---- saving -------------------------------------------------------------------------

    /// The song as the panel shows it, as an `.rbs` file's bytes.
    pub fn song_bytes(&mut self) -> Result<Vec<u8>, String> {
        self.song_for_save()?
            .write()
            .map_err(|e| format!("cannot write the song: {e}"))
    }

    pub(crate) fn song_for_save(&mut self) -> Result<rbs::Song, String> {
        let Some(link) = &mut self.link else {
            return Err("There is no song to save.".into());
        };
        let before = link.recorded_revision();
        link.refresh_tracks();
        self.doc.modified |= link.recorded_revision() != before;
        Ok(document::compose(
            &self.doc.source,
            &self.panel,
            link,
            &self.doc.mod_name,
        ))
    }

    /// Save: to the song's file, or Save As for a song that has none.
    pub fn save(&mut self) {
        match self.doc.path.clone() {
            Some(p) => self.save_to(&p),
            None => self.open_browser(Mode::SaveSong),
        }
    }

    /// Writes the song to `path`; it becomes the song's file and the song is no longer modified.
    /// An error is shown in the message box and nothing else changes.
    pub fn save_to(&mut self, path: &Path) {
        self.action(|s| s.save_to_inner(path));
    }

    fn save_to_inner(&mut self, path: &Path) {
        let result = self.song_for_save().and_then(|song| {
            let bytes = song
                .write()
                .map_err(|e| format!("cannot write the song: {e}"))?;
            session::write_file(path, &bytes)?;
            Ok(song)
        });
        match result {
            Ok(song) => {
                self.note_recent_file(path);
                self.doc.facts_1x = None;
                self.doc.source = song;
                self.doc.path = Some(path.to_path_buf());
                self.status = Some(format!("Saved {}", path.display()));
                // a rack that could not be written is still to save, and what waited for the
                // save is not done: it would drop that rack
                let rack = self.save_rack_beside(path);
                self.doc.modified = rack.is_err();
                if rack.is_ok() {
                    self.rack_mark = RackMark::new(&self.master_rack);
                }
                match (self.after_save.take(), rack) {
                    (Some(t), Ok(())) => self.proceed(t),
                    (Some(t), Err(e)) => {
                        let not_done = match t {
                            Then::Open(_) | Then::Demo(_) | Then::Import => {
                                "the other song was not opened"
                            }
                            Then::New => "the new song was not started",
                            Then::Quit => "the app was not closed",
                        };
                        self.fail(format!(
                            "Master Rack not saved: {e}\nThe song was saved, but {not_done}."
                        ));
                        self.drop_action(t);
                    }
                    (None, _) => {}
                }
            }
            Err(e) => {
                self.after_save = None;
                self.fail(e);
            }
        }
    }

    /// Puts a song that was opened or saved first in the recent files (File > Open).
    fn note_recent_file(&mut self, path: &Path) {
        // a file named on the command line may be relative to where the app was started
        let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        if self.settings.recent_files.first() == Some(&path) {
            return;
        }
        self.settings.note_recent_file(&path);
        if let Err(e) = self.settings.save() {
            self.fail(e);
        }
    }

    // ---- the Master Rack's files --------------------------------------------------------

    /// Writes the rack's preset beside the song just saved (`NAME.rbr`), on or in bypass
    /// (task-220: the file says which). Nothing is written only for a song that never used the
    /// rack: in bypass, the default rack and no `NAME.rbr`. An existing `NAME.rbr` is always
    /// rewritten, so it never holds an older state than the song. The `.rbs` is the original
    /// format either way. A file that was not read is kept as a copy first (`rbr_keep`). A
    /// failure is reported in the status bar (the song is saved) and returned, with the file's
    /// path.
    fn save_rack_beside(&mut self, song: &Path) -> Result<(), String> {
        let file = rack_file::sibling_path(song);
        let rack = &self.master_rack;
        if !rack.settings.active
            && !file.exists()
            && rack.settings == rack_file::default_rack()
            && *rack.rack_trims() == rack_file::RackCvTrims::default()
            && rack.cable_colors().is_empty()
        {
            return Ok(());
        }
        let text = rack_file::to_text_with(
            &rack.settings,
            rack.rack_trims(),
            rack.cable_colors(),
            rack.third_party(),
        );
        let note = left_out(&rack.settings, rack.third_party());
        let written = self.unread_rbr.write(&file, &text);
        self.status = Some(match &written {
            Ok(copy) => format!(
                "Saved {} and the rack preset {}{note}{}",
                song.display(),
                file.display(),
                kept(copy.as_deref())
            ),
            Err(e) => format!(
                "Saved {}; the rack preset was not saved: {e}",
                song.display()
            ),
        });
        written.map(drop)
    }

    /// The rack window asked for a file: opens the browser for it.
    pub fn rack_request(&mut self, request: FileRequest) {
        self.open_browser(match request {
            FileRequest::Load => Mode::OpenRack,
            FileRequest::Save => Mode::SaveRack,
        });
    }

    /// Loads the `.rbr` preset file at `path` into the rack (it turns the rack on).
    pub fn load_rack_file(&mut self, path: &Path) {
        match rack_file::read_rack_colored(path) {
            Ok(read) => {
                let (active, report) = (read.settings.active, read.report.clone());
                self.master_rack.apply_read(read);
                self.unread_rbr.read(path);
                self.send_rack();
                self.status = Some(rack_file::loaded_message(path, &report, active));
            }
            Err(e) => {
                self.unread_rbr.failed(path);
                self.fail(e);
            }
        }
    }

    /// The rack's default state, for File > New, a song without a saved rack and the app's
    /// start (task-215): bypass, the default patch without copies, every control at its
    /// default (both LFOs on), no CV cable, the trims of every instance at 50 %
    /// ([`rack_file::default_rack`]); a module or a cable in the hand is let go
    /// ([`MasterRack::apply_rack`](crate::masterrack::MasterRack::apply_rack)). The window
    /// preferences (skin, zoom, cable animation, whether the module column is shown) and the
    /// session's presets stay. The caller sends it to the player.
    pub(crate) fn reset_rack(&mut self) {
        self.master_rack.apply_rack(rack_file::default_rack());
    }

    /// Saves the whole rack as the `.rbr` preset file at `path`.
    pub fn save_rack_file(&mut self, path: &Path) {
        let rack = &self.master_rack;
        let text = rack_file::to_text_with(
            &rack.settings,
            rack.rack_trims(),
            rack.cable_colors(),
            rack.third_party(),
        );
        let note = left_out(&rack.settings, rack.third_party());
        match self.unread_rbr.write(path, &text) {
            Ok(copy) => {
                self.status = Some(format!(
                    "Master Rack preset saved: {}{note}{}",
                    path.display(),
                    kept(copy.as_deref())
                ));
            }
            Err(e) => self.fail(e),
        }
    }

    /// Sends the rack's settings to the player.
    pub fn send_rack(&mut self) {
        if let Some(link) = &mut self.link {
            let _ = link.player().set_rack(self.master_rack.settings);
        }
    }

    // ---- exporting ----------------------------------------------------------------------

    /// Starts the export of the loop to `path` (the format is its extension) on its own thread:
    /// the song as saved is rendered by `orb render`'s code (`orb_cli::render`), so the file is
    /// the one `orb render` writes for the saved song.
    pub fn export_to(&mut self, path: &Path) {
        self.action(|s| s.export_to_inner(path));
    }

    fn export_to_inner(&mut self, path: &Path) {
        let Some(format) = ExportFormat::of_path(path).map(|f| match f {
            ExportFormat::Wav => Format::Wav,
            ExportFormat::Flac => Format::Flac,
            ExportFormat::Ogg => Format::Ogg,
        }) else {
            self.fail(format!(
                "{}: the export's extension must be .wav, .flac or .ogg",
                path.display()
            ));
            return;
        };
        if self.export.is_some() {
            self.fail("An export is still running.");
            return;
        }
        let song = self.song_bytes().and_then(|bytes| {
            let parsed = rbs::Song::parse(&bytes).map_err(|e| e.to_string())?;
            let mut song = orb_engine::load::convert(&parsed).map_err(|e| format!("{e:?}"))?;
            // the kit that plays, whatever the name says (a mod that was not found keeps its
            // name in the song)
            if matches!(self.doc.kit, Kit::Standard) {
                song.mod_name = STANDARD.into();
            }
            Ok(song)
        });
        let song = match song {
            Ok(s) => s,
            Err(e) => {
                self.fail(e);
                return;
            }
        };
        let mods = ModOpts {
            mod_file: match &self.doc.kit {
                Kit::Mod(p) => Some(p.clone()),
                Kit::Standard => None,
            },
            ..ModOpts::default()
        };
        let out = path.to_path_buf();
        let label = self.doc.name();
        // A rack that is on processes the export like the live sound; in bypass the export is
        // exactly the original's render.
        let rack = self
            .master_rack
            .settings
            .active
            .then_some(self.master_rack.settings);
        // a WAV through the rack may be 24-bit (44.1 or 48 kHz); without the rack it is the
        // original's 16-bit 44.1 kHz
        let hires_rate = match (rack.is_some(), format) {
            (true, Format::Wav) => match self.export_wav_quality {
                crate::browser::WavQuality::Original16 => None,
                q => Some(q.sample_rate()),
            },
            _ => None,
        };
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut r = Renderer::new(mods);
            let result = match (rack, hires_rate) {
                (Some(rack), Some(rate)) => render_hires(&mut r, &label, &song, &rack, rate, &out),
                (None, _) => r.render_to_file(
                    &label,
                    &song,
                    DEFAULT_IDLE_BLOCKS,
                    format,
                    DEFAULT_QUALITY,
                    &out,
                ),
                (Some(rack), None) => {
                    render_through_rack(&mut r, &label, &song, &rack, format, &out)
                }
            }
            .map_err(|orb_cli::Fail(_, m)| m);
            let _ = tx.send(result);
        });
        self.status = Some(format!("Exporting {} ...", path.display()));
        self.export = Some(Job {
            rx,
            path: path.to_path_buf(),
        });
    }

    /// Takes the result of a running export.
    pub fn poll_export(&mut self, ctx: &Context) {
        let Some(job) = &self.export else {
            return;
        };
        match job.rx.try_recv() {
            Ok(Ok(())) => {
                self.status = Some(format!("Exported {}", job.path.display()));
                self.export = None;
            }
            Ok(Err(e)) => {
                self.status = None;
                self.fail(e);
                self.export = None;
            }
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(50))
            }
            Err(TryRecvError::Disconnected) => {
                self.status = None;
                self.fail("The export stopped unexpectedly.");
                self.export = None;
            }
        }
    }

    /// Whether an export is running.
    pub fn exporting(&self) -> bool {
        self.export.is_some()
    }

    // ---- the mod ------------------------------------------------------------------------

    /// Changes the song's kit (`sub_426FB3`): the same kit again does nothing; otherwise the
    /// song is marked modified, its mod name becomes the kit's, and the player takes the kit's
    /// samples. A failure (a mod that is not recrypted) is shown and changes nothing.
    pub fn use_kit(&mut self, kit: Kit) {
        self.action(|s| s.use_kit_inner(kit));
    }

    fn use_kit_inner(&mut self, kit: Kit) {
        let name = match &kit {
            Kit::Standard => STANDARD.to_string(),
            Kit::Mod(p) => match session::mod_info(p) {
                Ok(info) => info.name,
                Err(e) => {
                    self.fail(e);
                    return;
                }
            },
        };
        if kit == self.doc.kit && name == self.doc.mod_name {
            return;
        }
        let samples = match self.kit_samples(&kit) {
            Ok(s) => s,
            Err(e) => {
                self.fail(e);
                return;
            }
        };
        let Some(link) = &mut self.link else {
            self.fail("There is no player to change the mod of.");
            return;
        };
        if let Some(samples) = samples {
            link.set_mod(samples, &mut self.panel);
            // `sub_426C67` after the change (0x427030): orb has one song, the only user of
            // its mod; a kit that did not change plays nothing (task-099)
            if kit != self.doc.kit {
                self.mod_opened();
            }
        }
        // the save writes the mod's INFO URLs with its name (`sub_4270F7`, docs/rbm.md 14.1)
        let (ftp, web) = match &kit {
            Kit::Mod(p) => session::mod_info(p)
                .map(|i| (i.ftp, i.web))
                .unwrap_or_default(),
            Kit::Standard => Default::default(),
        };
        self.set_song_mod(kit, name, ftp, web);
    }

    /// Records the song's mod: the kit, the INFO name and the two URLs a save writes. The song
    /// is marked modified when what a save writes changes: the name or an URL. Another file of
    /// the same name and URLs (a variant of the Mods menu, task-151) leaves the song as it is;
    /// one with other URLs (dejenerate.rbm and dejenerate(b3).rbm) changes the save.
    pub fn set_song_mod(&mut self, kit: Kit, name: String, ftp: String, web: String) {
        let glob = &mut self.doc.source.glob;
        let changed = self.doc.mod_name != name || glob.mod_ftp != ftp || glob.mod_www != web;
        glob.mod_ftp = ftp;
        glob.mod_www = web.clone();
        if let Some(f) = &mut self.doc.facts_1x {
            f.mod_ftp = self.doc.source.glob.mod_ftp.clone();
            f.mod_www = web;
        }
        self.doc.kit = kit;
        if changed {
            self.doc.modified = true;
        }
        self.doc.mod_name = name;
    }

    // ---- commands -----------------------------------------------------------------------

    /// Runs a menu command.
    pub fn command(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::MasterRack => {
                self.master_rack.open = true;
                if let Some(link) = &mut self.link {
                    let _ = link.player().set_rack(self.master_rack.settings);
                }
            }
            Cmd::Tracker => self.open_tracker(),
            Cmd::New => self.new_song(),
            Cmd::Open => self.open_browser(Mode::OpenSong),
            Cmd::AiSong => self.show_ai_song(),
            Cmd::Save => self.save(),
            Cmd::SaveAs => self.open_browser(Mode::SaveSong),
            Cmd::Export => {
                if self.panel.transport.song_mode {
                    self.open_browser(Mode::Export);
                } else {
                    self.fail(
                        "Export needs song mode: the original's export is disabled in pattern \
                         mode.",
                    );
                }
            }
            Cmd::Info => self.show_info(),
            Cmd::KeyHelp => self.show_key_help(),
            Cmd::AllAutomation => self.open_all_automation(),
            Cmd::AllPatterns => self.open_patterns_overview(),
            Cmd::Tb303PianoRoll(synth) => self.open_tb303_editor(synth),
            Cmd::DrumStepEditor(row) => self.open_drum_editor(row),
            Cmd::About => self.show_about(),
            Cmd::ChooseModFile => self.open_browser(Mode::ChooseMod),
            Cmd::UseKit(kit) => self.use_kit(kit),
            Cmd::ChooseVariant(p) => self.choose_variant(p),
            Cmd::DemoSong => self.demo_song(),
            Cmd::RefreshMods => self.refresh_mods_reported(),
            Cmd::ModInfo => self.show_mod_info(),
            Cmd::ToggleVintage => {
                let on = !self.panel.vintage;
                self.panel.set_vintage(on);
            }
            Cmd::ToggleStartupSound => {
                self.settings.startup_sound = !self.settings.startup_sound;
                if let Err(e) = self.settings.save() {
                    self.fail(e);
                }
            }
            Cmd::ToggleShowAutomation => {
                self.settings.show_automation = !self.settings.show_automation;
                if let Err(e) = self.settings.save() {
                    self.fail(e);
                }
            }
            Cmd::ToggleUiVariant => {
                let next = match self.settings.ui_variant {
                    crate::settings::UiVariant::Classic => crate::settings::UiVariant::Modern,
                    crate::settings::UiVariant::Modern => crate::settings::UiVariant::Classic,
                };
                self.settings.ui_variant = next;
                crate::art::set_ui_variant(next);
                self.ctls = crate::layout::controls_for(next);
                crate::art::set_grain(self.settings.grain_color.transform(self.settings.grain_hue));
                if let Err(e) = self.settings.save() {
                    self.fail(e);
                }
            }
            Cmd::SetGrainColor(color) => {
                self.settings.grain_color = color;
                crate::art::set_grain(color.transform(self.settings.grain_hue));
                if let Err(e) = self.settings.save() {
                    self.fail(e);
                }
            }
            Cmd::SetGrainHue(hue) => {
                self.settings.grain_hue = hue.rem_euclid(360.0);
                crate::art::set_grain(self.settings.grain_color.transform(self.settings.grain_hue));
                if let Err(e) = self.settings.save() {
                    self.fail(e);
                }
            }
            Cmd::SetDeskTexture(texture) => {
                self.settings.desk_texture = texture;
                crate::art::set_desk_texture(texture);
                if let Err(e) = self.settings.save() {
                    self.fail(e);
                }
            }
            Cmd::SetWoodBorder(border) => {
                self.settings.wood_border = border;
                crate::art::set_wood_border(border);
                if let Err(e) = self.settings.save() {
                    self.fail(e);
                }
            }
            Cmd::SetAudioHost(host) => {
                self.settings.audio_host = host;
                self.audio_changed();
                if let Err(e) = self.settings.save() {
                    self.fail(e);
                }
            }
            Cmd::SetAudioDevice(device) => {
                self.settings.audio_device = device;
                self.audio_changed();
                if let Err(e) = self.settings.save() {
                    self.fail(e);
                }
            }
            Cmd::SetAudioSampleRate(rate) => {
                self.settings.audio_sample_rate = rate;
                self.audio_changed();
                if let Err(e) = self.settings.save() {
                    self.fail(e);
                }
            }
            Cmd::SetKeyMode(m) => self.key_mode = m,
            Cmd::CopyPatternMode => self.copy_pattern_mode(),
            Cmd::CopySongMode(filter, loop_range) => self.copy_song_mode(filter, loop_range),
            Cmd::Paste => self.paste(),
        }
    }

    /// Tells the user (on the status line) that an audio output change needs a restart: the
    /// stream is opened once at launch, so the new host, device or rate applies on the next run.
    fn audio_changed(&mut self) {
        self.status = Some("Audio output changed; restart OpenRB-338 to apply it.".to_string());
    }

    /// What a browser chose, by its mode (not an open: `open_song`).
    pub fn chosen(&mut self, mode: Mode, path: PathBuf) {
        match mode {
            Mode::OpenSong => self.open_song(&path),
            Mode::SaveSong => self.save_to(&path),
            Mode::Export => self.export_to(&path),
            Mode::ChooseMod => self.use_kit(Kit::Mod(path)),
            Mode::OpenRack => self.load_rack_file(&path),
            Mode::SaveRack => self.save_rack_file(&path),
            Mode::OpenAnswer => self.ai_load_answer(&path),
            Mode::SavePrompt => self.ai_save_prompt(&path),
        }
    }

    /// Notes the edits the panel made since the last frame: an edit marks the song modified. The
    /// transport's play, stop, locate and record are not edits.
    pub fn note_edits(&mut self) {
        let events = &self.panel.events[self.events_seen.min(self.panel.events.len())..];
        let edited = events.iter().any(|e| {
            use crate::model::Event;
            match e {
                Event::Press { .. } => false,
                Event::Set { id, .. } => !matches!(
                    id.as_str(),
                    "transport.position" | "transport.bar" | "transport.record"
                ),
                _ => true,
            }
        });
        self.doc.modified |= edited;
        // with a player the events are drained at the sync that follows
        self.events_seen = if self.link.is_some() {
            0
        } else {
            self.panel.events.len()
        };
    }

    // ---- the unsaved-changes prompt -----------------------------------------------------

    /// Does what the prompt guarded.
    fn proceed(&mut self, then: Then) {
        match then {
            Then::Open(p) => self.open_now(&p),
            Then::Demo(p) => self.open_demo_now(&p),
            Then::New => self.new_now(),
            Then::Import => self.import_now(),
            Then::Quit => self.allow_close = true,
        }
    }

    /// The prompt's answer: Save saves (through Save As for a song with no file) and then does
    /// the guarded action; Don't Save does it at once; Cancel drops it.
    pub fn answer(&mut self, answer: Answer) {
        let Some(then) = self.prompt.take() else {
            return;
        };
        match answer {
            Answer::Cancel => self.drop_action(then),
            Answer::DontSave => self.proceed(then),
            Answer::Save => {
                self.after_save = Some(then);
                self.save();
            }
        }
    }

    /// Drops the action the prompt guarded: it is not done.
    fn drop_action(&mut self, then: Then) {
        if then == Then::Import {
            self.ai.pending = None;
            self.ai.outcome = crate::ai_song::Outcome::Cancelled;
        }
    }

    /// Whether the unsaved-changes prompt is open.
    pub fn prompting(&self) -> bool {
        self.prompt.is_some()
    }

    /// Draws the prompt and takes its keys: S or Enter saves, D or N does not, Esc cancels.
    pub fn prompt_ui(&mut self, ctx: &Context) {
        let Some(then) = self.prompt.clone() else {
            return;
        };
        let key = |k: Key| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        let mut answer = None;
        if key(Key::S) || key(Key::Y) || key(Key::Enter) {
            answer = Some(Answer::Save);
        } else if key(Key::D) || key(Key::N) {
            answer = Some(Answer::DontSave);
        } else if key(Key::Escape) {
            answer = Some(Answer::Cancel);
        }
        let what = match then {
            Then::Open(_) | Then::Demo(_) | Then::Import => "before opening another song",
            Then::New => "before starting a new song",
            Then::Quit => "before closing",
        };
        let frame = Frame::new()
            .fill(SLATE_DARK)
            .stroke(Stroke::new(1.0, SLATE_LINE))
            .inner_margin(Margin::same(12))
            .corner_radius(3.0);
        Modal::new(Id::unique("orb_unsaved"))
            .frame(frame)
            .backdrop_color(Color32::from_black_alpha(170))
            .show(ctx, |ui| {
                ui.set_width(320.0);
                ui.label(
                    RichText::new(format!("Save changes to {}?", self.doc.name()))
                        .color(INK)
                        .strong()
                        .size(15.0),
                );
                ui.label(
                    RichText::new(format!("The song has unsaved changes {what}.")).color(INK_DIM),
                );
                ui.add_space(8.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Cancel").clicked() {
                        answer = Some(Answer::Cancel);
                    }
                    if ui.button("Don't Save").clicked() {
                        answer = Some(Answer::DontSave);
                    }
                    if ui.button("Save").clicked() {
                        answer = Some(Answer::Save);
                    }
                });
            });
        if let Some(a) = answer {
            self.answer(a);
        }
    }

    /// Marks the song modified when the rack is no longer the one last loaded or saved
    /// (task-274): the one place every edit of the rack goes through.
    pub(crate) fn note_rack_edit(&mut self) {
        if !self.doc.modified {
            self.doc.modified = self.rack_mark.edited(&self.master_rack);
        }
    }

    /// Whether there are changes to ask about, the rack's of this frame included.
    pub(crate) fn unsaved(&mut self) -> bool {
        self.note_rack_edit();
        self.doc.modified
    }

    /// The window's close request: with unsaved changes it asks first.
    pub fn close_check(&mut self, ctx: &Context) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.request_close() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
    }

    /// A request to close the window: true when it may close now; with unsaved changes it
    /// opens the prompt instead and is false until the answer allows it.
    pub fn request_close(&mut self) -> bool {
        if self.allow_close || !self.unsaved() {
            return true;
        }
        if self.prompt.is_none() {
            self.prompt = Some(Then::Quit);
        }
        false
    }

    /// Whether an answer of the prompt has allowed the window to close.
    pub fn close_allowed(&self) -> bool {
        self.allow_close
    }

    /// Closes the window after an answer that allowed it.
    pub fn close_if_allowed(&mut self, ctx: &Context) {
        if self.allow_close {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// The window's title: the song's name, marked when modified.
    pub fn update_title(&mut self, ctx: &Context) {
        let title = format!(
            "OpenRB-F38 - {}{}",
            self.doc.name(),
            if self.doc.modified { " *" } else { "" }
        );
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    // ---- drawing ------------------------------------------------------------------------

    /// Draws the menu bar and runs what it chooses.
    pub fn menu_bar(&mut self, ui: &mut Ui) {
        let mut cmd: Option<Cmd> = None;
        let enabled = !self.browsing() && !self.prompting() && !self.error_open();
        egui::Panel::top("orb_menu")
            .exact_size(MENU_H)
            .show(ui, |ui| {
                ui.add_enabled_ui(enabled, |ui| {
                    egui::MenuBar::new().ui(ui, |ui| {
                        ui.menu_button("File", |ui| {
                            if item(ui, "New", Some(&shortcuts::NEW)) {
                                cmd = Some(Cmd::New);
                            }
                            if item(ui, "Open...", Some(&shortcuts::OPEN)) {
                                cmd = Some(Cmd::Open);
                            }
                            if item(ui, "AI Song...", None) {
                                cmd = Some(Cmd::AiSong);
                            }
                            if item(ui, "Save", Some(&shortcuts::SAVE)) {
                                cmd = Some(Cmd::Save);
                            }
                            if item(ui, "Save As...", None) {
                                cmd = Some(Cmd::SaveAs);
                            }
                            if item(ui, "Info...", None) {
                                cmd = Some(Cmd::Info);
                            }
                            ui.separator();
                            let ok = self.panel.transport.song_mode && !self.exporting();
                            let r = ui
                                .add_enabled(ok, egui::Button::new("Export Loop as Audio File..."));
                            let r = if self.panel.transport.song_mode {
                                r
                            } else {
                                r.on_disabled_hover_text("Export needs song mode.")
                            };
                            if r.clicked() {
                                cmd = Some(Cmd::Export);
                                ui.close();
                            }
                        });
                        ui.menu_button("Edit", |ui| {
                            let song_mode = self.panel.transport.song_mode;
                            let focus = self.panel.focus;
                            let machine_name = crate::link::ROW_DEVICES[focus].name();

                            let sc_copy = self.settings.shortcut("copy", shortcuts::COPY);
                            let sc_paste = self.settings.shortcut("paste", shortcuts::PASTE);
                            let sc_copy_pat = self
                                .settings
                                .shortcut("copy_pattern", shortcuts::COPY_PATTERN_ONLY);
                            let sc_copy_knobs = self
                                .settings
                                .shortcut("copy_knobs", shortcuts::COPY_KNOBS_ONLY);
                            let sc_copy_all = self
                                .settings
                                .shortcut("copy_all_patterns", shortcuts::COPY_ALL_PATTERNS);
                            let sc_copy_fx = self
                                .settings
                                .shortcut("copy_mixer_fx", shortcuts::COPY_MIXER_FX);

                            if !song_mode {
                                let label = format!("Copy Pattern ({machine_name})");
                                if item(ui, &label, Some(&sc_copy)) {
                                    cmd = Some(Cmd::CopyPatternMode);
                                }
                            } else {
                                let label_pat = format!("Copy Machine Pattern ({machine_name})");
                                if item(ui, &label_pat, Some(&sc_copy_pat)) {
                                    cmd = Some(Cmd::CopySongMode(
                                        crate::clipboard::CopyFilter::MachinePattern(focus),
                                        false,
                                    ));
                                }
                                let label_knobs = format!("Copy Machine Knobs ({machine_name})");
                                if item(ui, &label_knobs, Some(&sc_copy_knobs)) {
                                    cmd = Some(Cmd::CopySongMode(
                                        crate::clipboard::CopyFilter::MachineKnobs(focus),
                                        false,
                                    ));
                                }
                                let label_all =
                                    format!("Copy Machine Pattern + Knobs ({machine_name})");
                                if item(ui, &label_all, Some(&sc_copy)) {
                                    cmd = Some(Cmd::CopySongMode(
                                        crate::clipboard::CopyFilter::MachineAll(focus),
                                        false,
                                    ));
                                }
                                if item(ui, "Copy All 4 Machines Patterns", Some(&sc_copy_all)) {
                                    cmd = Some(Cmd::CopySongMode(
                                        crate::clipboard::CopyFilter::AllPatterns,
                                        false,
                                    ));
                                }
                                if item(ui, "Copy Mixer & FX", Some(&sc_copy_fx)) {
                                    cmd = Some(Cmd::CopySongMode(
                                        crate::clipboard::CopyFilter::MixerFx,
                                        false,
                                    ));
                                }

                                ui.separator();

                                let looping = self.panel.transport.looping;
                                ui.add_enabled_ui(looping, |ui| {
                                    let loop_pat = format!("Copy Loop: Pattern ({machine_name})");
                                    if item(ui, &loop_pat, None) {
                                        cmd = Some(Cmd::CopySongMode(
                                            crate::clipboard::CopyFilter::MachinePattern(focus),
                                            true,
                                        ));
                                    }
                                    let loop_knobs = format!("Copy Loop: Knobs ({machine_name})");
                                    if item(ui, &loop_knobs, None) {
                                        cmd = Some(Cmd::CopySongMode(
                                            crate::clipboard::CopyFilter::MachineKnobs(focus),
                                            true,
                                        ));
                                    }
                                    let loop_both =
                                        format!("Copy Loop: Pattern + Knobs ({machine_name})");
                                    if item(ui, &loop_both, None) {
                                        cmd = Some(Cmd::CopySongMode(
                                            crate::clipboard::CopyFilter::MachineAll(focus),
                                            true,
                                        ));
                                    }
                                    if item(ui, "Copy Loop: All 4 Machines Patterns", None) {
                                        cmd = Some(Cmd::CopySongMode(
                                            crate::clipboard::CopyFilter::AllPatterns,
                                            true,
                                        ));
                                    }
                                    if item(ui, "Copy Loop: Mixer & FX", None) {
                                        cmd = Some(Cmd::CopySongMode(
                                            crate::clipboard::CopyFilter::MixerFx,
                                            true,
                                        ));
                                    }
                                });
                            }

                            ui.separator();
                            let has_clip = self.clipboard.is_some();
                            let b = egui::Button::new("Paste")
                                .shortcut_text(shortcuts::text(ui.ctx(), &sc_paste));
                            let r = ui.add_enabled(has_clip, b);
                            if r.clicked() {
                                cmd = Some(Cmd::Paste);
                                ui.close();
                            }
                            ui.separator();
                            let r =
                                ui.add_enabled(song_mode, egui::Button::new("All Automation..."));
                            let r = if song_mode {
                                r
                            } else {
                                r.on_disabled_hover_text("Automation overview needs song mode.")
                            };
                            if r.clicked() {
                                cmd = Some(Cmd::AllAutomation);
                                ui.close();
                            }
                            let r = ui.add_enabled(song_mode, egui::Button::new("All Patterns..."));
                            let r = if song_mode {
                                r
                            } else {
                                r.on_disabled_hover_text("Pattern overview needs song mode.")
                            };
                            if r.clicked() {
                                cmd = Some(Cmd::AllPatterns);
                                ui.close();
                            }
                            ui.separator();
                            let is_303 = focus < 2;
                            let editor_label = if is_303 {
                                format!("Edit Notes ({machine_name})...")
                            } else {
                                format!("Edit Steps ({machine_name})...")
                            };
                            if ui.button(editor_label).clicked() {
                                cmd = Some(if is_303 {
                                    Cmd::Tb303PianoRoll(focus)
                                } else {
                                    Cmd::DrumStepEditor(focus)
                                });
                                ui.close();
                            }
                        });
                        ui.menu_button("Mods", |ui| {
                            let (std_on, checked) = match &self.mod_list {
                                Some(Ok(l)) => self.mod_checks(l),
                                _ => self.mod_checks(&[]),
                            };
                            if ui.selectable_label(std_on, STANDARD).clicked() {
                                cmd = Some(Cmd::UseKit(Kit::Standard));
                                ui.close();
                            }
                            match &self.mod_list {
                                None => {}
                                Some(Ok(list)) => {
                                    egui::ScrollArea::vertical()
                                        .max_height(300.0)
                                        .show(ui, |ui| {
                                            for (i, e) in list.iter().enumerate() {
                                                let on = checked == Some(i);
                                                if !e.variants.is_empty() {
                                                    // mods that share a name: a submenu of files
                                                    let mut b =
                                                        egui::containers::menu::SubMenuButton::new(
                                                            &e.name,
                                                        );
                                                    b.button = b.button.selected(on);
                                                    let active = match &self.doc.kit {
                                                        Kit::Mod(p) => Some(p),
                                                        Kit::Standard => None,
                                                    };
                                                    let pref = self.preferred_variant(e);
                                                    b.ui(ui, |ui| {
                                                        for v in &e.variants {
                                                            let mut t = v.label();
                                                            if pref.is_some_and(|p| p == v) {
                                                                t.push_str("  (preferred)");
                                                            }
                                                            let me = active == Some(&v.path);
                                                            if ui.selectable_label(me, t).clicked()
                                                            {
                                                                cmd = Some(Cmd::ChooseVariant(
                                                                    v.path.clone(),
                                                                ));
                                                                ui.close();
                                                            }
                                                        }
                                                    });
                                                    continue;
                                                }
                                                if ui.selectable_label(on, &e.name).clicked() {
                                                    cmd =
                                                        Some(Cmd::UseKit(Kit::Mod(e.path.clone())));
                                                    ui.close();
                                                }
                                            }
                                        });
                                }
                                Some(Err(e)) => {
                                    ui.label(RichText::new(e).color(INK_DIM));
                                }
                            }
                            ui.separator();
                            if item(ui, "Choose file...", None) {
                                cmd = Some(Cmd::ChooseModFile);
                            }
                            if item(ui, "Refresh List", None) {
                                cmd = Some(Cmd::RefreshMods);
                            }
                            ui.separator();
                            let has_demo = self.has_demo();
                            let r = ui.add_enabled(has_demo, egui::Button::new("Demo Song"));
                            if r.clicked() {
                                cmd = Some(Cmd::DemoSong);
                                ui.close();
                            }
                            if item(ui, "Info...", None) {
                                cmd = Some(Cmd::ModInfo);
                            }
                        });
                        ui.menu_button("Options", |ui| {
                            let mut v = self.panel.vintage;
                            if ui.checkbox(&mut v, "Vintage ReBirth Synth Sound").clicked() {
                                cmd = Some(Cmd::ToggleVintage);
                                ui.close();
                            }
                            let mut st = self.settings.startup_sound;
                            if ui.checkbox(&mut st, "Play Mod Startup Sound").clicked() {
                                cmd = Some(Cmd::ToggleStartupSound);
                                ui.close();
                            }
                            let mut sa = self.settings.show_automation;
                            if ui
                                .checkbox(&mut sa, "Show Automated Controls")
                                .on_hover_text(
                                    "A green frame on each control the song automates somewhere",
                                )
                                .clicked()
                            {
                                cmd = Some(Cmd::ToggleShowAutomation);
                                ui.close();
                            }
                            let variant = self.settings.ui_variant;
                            let label = format!("UI Variant: {}", variant);
                            if ui.selectable_label(false, &label).clicked() {
                                cmd = Some(Cmd::ToggleUiVariant);
                                ui.close();
                            }
                            // The classic skin's grainy panel tone; the modern skin keeps its own.
                            let classic = variant == crate::settings::UiVariant::Classic;
                            ui.add_enabled_ui(classic, |ui| {
                                ui.menu_button("Grain Tone", |ui| {
                                    for tone in crate::settings::GrainColor::ALL {
                                        let selected = self.settings.grain_color == tone;
                                        if ui.selectable_label(selected, tone.to_string()).clicked()
                                        {
                                            cmd = Some(Cmd::SetGrainColor(tone));
                                            ui.close();
                                        }
                                        if tone == crate::settings::GrainColor::Custom && selected {
                                            let mut hue = self.settings.grain_hue;
                                            let slider = ui.add(
                                                egui::Slider::new(&mut hue, 0.0..=360.0)
                                                    .suffix("°")
                                                    .text("Hue"),
                                            );
                                            if slider.changed() {
                                                cmd = Some(Cmd::SetGrainHue(hue));
                                            }
                                        }
                                    }
                                });
                            });
                            // The desk around the panel and the audio output are the same for
                            // both skins, so they stay enabled with the modern variant too.
                            ui.menu_button("Desk Texture", |ui| {
                                for texture in crate::settings::DeskTexture::ALL {
                                    let selected = self.settings.desk_texture == texture;
                                    if ui.selectable_label(selected, texture.to_string()).clicked()
                                    {
                                        cmd = Some(Cmd::SetDeskTexture(texture));
                                        ui.close();
                                    }
                                }
                            });
                            ui.menu_button("Wood Border", |ui| {
                                for border in crate::settings::WoodBorder::ALL {
                                    let selected = self.settings.wood_border == border;
                                    if ui.selectable_label(selected, border.to_string()).clicked() {
                                        cmd = Some(Cmd::SetWoodBorder(border));
                                        ui.close();
                                    }
                                }
                            });
                            let host_label =
                                self.settings.audio_host.as_deref().unwrap_or("Default");
                            let device_label =
                                self.settings.audio_device.as_deref().unwrap_or("Default");
                            let rate_label = self
                                .settings
                                .audio_sample_rate
                                .map_or("Default".to_string(), |r| format!("{r} Hz"));
                            ui.menu_button("Audio Output", |ui| {
                                ui.menu_button(format!("Host: {host_label}"), |ui| {
                                    if ui
                                        .selectable_label(
                                            self.settings.audio_host.is_none(),
                                            "Default",
                                        )
                                        .clicked()
                                    {
                                        cmd = Some(Cmd::SetAudioHost(None));
                                        ui.close();
                                    }
                                    for host in orb_player::output::available_hosts() {
                                        let selected = self.settings.audio_host.as_deref()
                                            == Some(host.id.as_str());
                                        if ui.selectable_label(selected, &host.name).clicked() {
                                            cmd = Some(Cmd::SetAudioHost(Some(host.id)));
                                            ui.close();
                                        }
                                    }
                                });
                                ui.menu_button(format!("Device: {device_label}"), |ui| {
                                    if ui
                                        .selectable_label(
                                            self.settings.audio_device.is_none(),
                                            "Default",
                                        )
                                        .clicked()
                                    {
                                        cmd = Some(Cmd::SetAudioDevice(None));
                                        ui.close();
                                    }
                                    match orb_player::output::output_devices(
                                        self.settings.audio_host.as_deref(),
                                    ) {
                                        Ok(devices) => {
                                            for device in devices {
                                                let selected =
                                                    self.settings.audio_device.as_deref()
                                                        == Some(device.id.as_str());
                                                if ui
                                                    .selectable_label(selected, &device.name)
                                                    .clicked()
                                                {
                                                    cmd =
                                                        Some(Cmd::SetAudioDevice(Some(device.id)));
                                                    ui.close();
                                                }
                                            }
                                        }
                                        Err(_) => {
                                            ui.label(
                                                RichText::new("no output devices").color(INK_DIM),
                                            );
                                        }
                                    }
                                });
                                ui.menu_button(format!("Sample rate: {rate_label}"), |ui| {
                                    if ui
                                        .selectable_label(
                                            self.settings.audio_sample_rate.is_none(),
                                            "Default",
                                        )
                                        .clicked()
                                    {
                                        cmd = Some(Cmd::SetAudioSampleRate(None));
                                        ui.close();
                                    }
                                    for rate in [44_100, 48_000, 88_200, 96_000, 176_400, 192_000] {
                                        let selected =
                                            self.settings.audio_sample_rate == Some(rate);
                                        if ui
                                            .selectable_label(selected, format!("{rate} Hz"))
                                            .clicked()
                                        {
                                            cmd = Some(Cmd::SetAudioSampleRate(Some(rate)));
                                            ui.close();
                                        }
                                    }
                                });
                                ui.separator();
                                ui.label(
                                    RichText::new("Changes apply after restart").color(INK_DIM),
                                );
                            });
                            ui.separator();
                            let ctx = ui.ctx().clone();
                            let synth = format!(
                                "Program Synth ({})",
                                shortcuts::text(&ctx, &shortcuts::KEYS_SYNTH)
                            );
                            let patterns = format!(
                                "Select Patterns ({})",
                                shortcuts::text(&ctx, &shortcuts::KEYS_PATTERNS)
                            );
                            if ui.radio(self.key_mode == KeyMode::Synth, synth).clicked() {
                                cmd = Some(Cmd::SetKeyMode(KeyMode::Synth));
                                ui.close();
                            }
                            if ui
                                .radio(self.key_mode == KeyMode::Patterns, patterns)
                                .clicked()
                            {
                                cmd = Some(Cmd::SetKeyMode(KeyMode::Patterns));
                                ui.close();
                            }
                        });
                        // Master Rack before Help, so Help is the last item in the bar.
                        if ui.button("Master Rack").clicked() {
                            cmd = Some(Cmd::MasterRack);
                        }
                        if ui.button("ORB-TKR").clicked() {
                            cmd = Some(Cmd::Tracker);
                        }
                        // Last in the bar. An item is one line of `HELP_ITEMS`.
                        ui.menu_button("Help", |ui| {
                            for (text, c) in HELP_ITEMS {
                                if item(ui, text, None) {
                                    cmd = Some(c.clone());
                                }
                            }
                        });
                    });
                });
            });
        if let Some(c) = cmd {
            self.command(c);
        }
    }
}

/// The items of the Help menu, in order.
const HELP_ITEMS: &[(&str, Cmd)] = &[
    ("Keyboard Shortcuts...", Cmd::KeyHelp),
    ("About OpenRB-F38...", Cmd::About),
];

/// `Renderer::render_to_file` with the Master Rack in between: the original's render (what `orb
/// render` writes) goes through the rack, then it is encoded and written as before.
fn render_through_rack(
    renderer: &mut Renderer,
    label: &str,
    song: &orb_engine::song::Song,
    rack: &orb_engine::master_rack::RackSettings,
    format: Format,
    output: &Path,
) -> Result<(), orb_cli::Fail> {
    // with the drum machines' channels for ORB-ClassComp's sidechain, and the machines that
    // have a cable of their own
    let (samples, stems) =
        renderer.render_routed(label, song, DEFAULT_IDLE_BLOCKS, rack.direct())?;
    // the song's tempo and loop start, for a synced LFO of ORB-LFO2000
    let transport = orb_engine::master_rack::SongTransport::export(&song.globals);
    let samples = orb_engine::master_rack::process_interleaved_i16_routed(
        rack,
        &samples,
        &stems.keys,
        stems.machines.each_ref().map(|m| &m[..]),
        transport,
    );
    let bytes = orb_cli::encode::encode(format, &samples, DEFAULT_QUALITY)
        .map_err(|e| orb_cli::fail(1, format!("encoding failed: {e}")))?;
    std::fs::write(output, bytes)
        .map_err(|e| orb_cli::fail(1, format!("{}: cannot write: {e}", output.display())))
}

/// `render_through_rack` for a 24-bit WAV: the rack's float output is not rounded to 16 bits,
/// and at `rate` 48000 it is resampled (`hires`).
fn render_hires(
    renderer: &mut Renderer,
    label: &str,
    song: &orb_engine::song::Song,
    rack: &orb_engine::master_rack::RackSettings,
    rate: u32,
    output: &Path,
) -> Result<(), orb_cli::Fail> {
    let (samples, stems) =
        renderer.render_routed(label, song, DEFAULT_IDLE_BLOCKS, rack.direct())?;
    let transport = orb_engine::master_rack::SongTransport::export(&song.globals);
    let samples = orb_engine::master_rack::process_interleaved_f32_routed(
        rack,
        &samples,
        &stems.keys,
        stems.machines.each_ref().map(|m| &m[..]),
        transport,
    );
    let bytes = crate::hires::encode(&samples, rate);
    std::fs::write(output, bytes)
        .map_err(|e| orb_cli::fail(1, format!("{}: cannot write: {e}", output.display())))
}

/// The copy kept of a `.rbr` that was not read, to end the status line.
fn kept(copy: Option<&Path>) -> String {
    copy.map_or_else(String::new, |c| {
        format!("; the old rack preset is kept as {}", c.display())
    })
}

/// What a saved rack preset leaves out ([`rack_file::save_note`]), to end the status line.
fn left_out(
    rack: &orb_engine::master_rack::RackSettings,
    modules: &rack_file::RackModules,
) -> String {
    let note = rack_file::save_note(rack, modules);
    if note.is_empty() {
        note
    } else {
        format!(" ({note})")
    }
}

/// A menu item with its shortcut; true when clicked (the menu closes).
fn item(ui: &mut Ui, text: &str, shortcut: Option<&egui::KeyboardShortcut>) -> bool {
    let mut b = egui::Button::new(text);
    if let Some(sc) = shortcut {
        b = b.shortcut_text(shortcuts::text(ui.ctx(), sc));
    }
    let clicked = ui.add(b).clicked();
    if clicked {
        ui.close();
    }
    clicked
}

/// The order of the Mods menu's top-level entries (task-167): the names with ASCII letters
/// folded to lowercase (no Unicode folding, no locale); names equal folded go lowercase first at
/// the first position where they differ ("abc", "Abc", "ABC"). The caller breaks the rest by the
/// file path.
pub fn mod_name_order(a: &str, b: &str) -> std::cmp::Ordering {
    let fold = |s: &str| {
        s.bytes()
            .map(|c| c.to_ascii_lowercase())
            .collect::<Vec<u8>>()
    };
    // lowercase letters are the larger bytes, so the tie-break compares the other way round
    fold(a)
        .cmp(&fold(b))
        .then_with(|| b.as_bytes().cmp(a.as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::mod_name_order;

    fn sorted(names: &[&str]) -> Vec<String> {
        let mut v: Vec<String> = names.iter().map(|s| s.to_string()).collect();
        v.sort_by(|a, b| mod_name_order(a, b));
        v
    }

    #[test]
    fn fold_first_then_lowercase_first() {
        assert_eq!(sorted(&["ac", "Ab"]), ["Ab", "ac"]);
        assert_eq!(sorted(&["ABC", "Abc", "abc"]), ["abc", "Abc", "ABC"]);
        // the first difference in case decides, not the count of lowercase letters
        assert_eq!(sorted(&["aBc", "Abc", "abC"]), ["abC", "aBc", "Abc"]);
    }

    #[test]
    fn non_letters_keep_their_byte_order() {
        // digits and '[' (0x5B) and '_' (0x5F) are below the folded letters
        assert_eq!(
            sorted(&["beta", "_x", "Zed", "1a", "[b"]),
            ["1a", "[b", "_x", "beta", "Zed"]
        );
        // no Unicode folding: a non-ASCII letter is above every ASCII one
        assert_eq!(sorted(&["\u{e9}a", "za"]), ["za", "\u{e9}a"]);
    }
}

/// The rack through the app's own paths: the song's `NAME.rbr`, Load and Save `.rbr`, the
/// export, and its default state when the song changes (task-215, task-207).
#[cfg(test)]
mod rack_tests {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use eframe::egui;
    use orb_cli::mods::{Kit, ModOpts, STANDARD};
    use orb_cli::render::{DEFAULT_IDLE_BLOCKS, Renderer, load_song};
    use orb_engine::master_rack::params::ParamRef;
    use orb_engine::master_rack::{
        CV_DEFAULT_TRIM, CvSource, MasterRackSettings, ModuleKind, ModuleRef, RackCvCable,
        RackPatch, RackSettings, SongTransport,
    };

    use super::Mode;
    use crate::app::App;
    use crate::link::Link;
    use crate::model::Panel;
    use crate::rack_file::{self, RackCvTrims};
    use crate::settings::Settings;

    fn app() -> App {
        App::with_settings(Panel::new(), None, Settings::default())
    }

    fn key(k: &str) -> ParamRef {
        ParamRef::from_key(k).unwrap()
    }

    /// A busy modular rack: a second ORB-EQ1 and a second ORB-LFO2000 with a CV cable from
    /// LFO #2 to EQ #2, a splitter and a mixer, ORB-Vinyl moved to the top, and trims on
    /// instance #2.
    fn busy() -> (RackSettings, RackCvTrims) {
        let mut s = rack_file::default_rack();
        s.active = true;
        let eq = s.patch.position(ModuleRef::new(ModuleKind::Eq, 0)).unwrap();
        s.insert(ModuleKind::Eq, eq + 1).unwrap();
        s.insert(ModuleKind::Lfo, 0).unwrap();
        let end = s.patch.len();
        s.insert(ModuleKind::Splitter, end).unwrap();
        let end = s.patch.len();
        s.insert(ModuleKind::Mixer, end).unwrap();
        s.move_to(ModuleRef::new(ModuleKind::Vinyl, 0), 0).unwrap();
        s.banks[0].eq.enabled = true;
        s.banks[1].eq.enabled = true;
        s.banks[1].eq.output_db = -3.0;
        s.banks[1].eq.bands[2].enabled = true;
        s.banks[1].eq.bands[2].gain_db = 6.0;
        s.banks[1].lfo.lfo[0].on = true;
        s.banks[1].lfo.lfo[0].rate_hz = 2.5;
        s.banks[0].mixer.ch[0].level_db = -6.0;
        let cable = RackCvCable {
            from: CvSource::from_key("lfo#2.lfo1.out1").unwrap(),
            to: key("eq#2.band3.gain_db").into(),
            trim: 0.75,
        };
        s.cv.plug(cable).unwrap();
        let mut trims = RackCvTrims::default();
        trims.set(key("eq#2.output_db"), -0.6);
        trims.set(key("lfo#2.cross"), 0.3);
        (s, trims.with_cables(&s.cv))
    }

    /// The rack `app` holds is `want`: the same patch, CV cables, settings of every module
    /// in it (its file's text) and trims of every instance.
    fn assert_rack(app: &App, want: &(RackSettings, RackCvTrims)) {
        let r = &app.master_rack;
        assert_eq!(r.settings.patch, want.0.patch);
        assert_eq!(r.settings.cv, want.0.cv);
        assert_eq!(r.settings.active, want.0.active);
        assert_eq!(*r.rack_trims(), want.1);
        let text = |s, t| rack_file::to_text_rack(s, t);
        assert_eq!(text(&r.settings, r.rack_trims()), text(&want.0, &want.1));
        assert_eq!(r.bypass, !want.0.active);
    }

    /// Makes the rack busy, takes a module and a cable in the hand, shows the module column,
    /// and changes the window's preferences and the session's presets.
    fn dirty(app: &mut App) {
        let (s, t) = busy();
        app.master_rack.apply_rack(s);
        app.master_rack.set_rack_trims(t);
        app.master_rack.zoom = 1.25;
        if app.master_rack.user_presets.is_empty() {
            app.master_rack.store("mine".into());
        }
        app.master_rack.show_column(true);
        app.master_rack
            .take_in_hand(ModuleRef::new(ModuleKind::Eq, 1));
        assert!(app.master_rack.holding());
    }

    /// The default rack (task-215), with the window's preferences and the session's presets
    /// left as they were.
    fn assert_default(app: &App, fresh: &App) {
        let (r, f) = (&app.master_rack, &fresh.master_rack);
        assert_eq!(r.settings, f.settings);
        assert_eq!(r.settings, rack_file::default_rack());
        // the expected values, not only "the same as a fresh app": the default patch without
        // copies, no CV cable, bypass, the controls at their defaults (both LFOs on), the
        // trims of every instance at 50 %
        assert_eq!(r.settings.patch, RackPatch::default());
        assert!(r.settings.cv.is_empty() && !r.settings.active && r.bypass);
        assert_eq!(r.settings.banks[0].lfo, MasterRackSettings::default().lfo);
        assert_eq!(r.settings.banks[0].eq, MasterRackSettings::default().eq);
        assert_eq!(r.settings.banks[1], MasterRackSettings::default());
        assert_eq!(r.rack_trims().get(key("eq#2.output_db")), CV_DEFAULT_TRIM);
        assert_eq!(*r.rack_trims(), RackCvTrims::default());
        assert_eq!(r.rack_trims(), f.rack_trims());
        assert_eq!((r.bypass, r.selected_preset), (f.bypass, f.selected_preset));
        assert!(!r.holding(), "what was in the hand is let go");
        // the window preferences and the session's presets stay
        assert_eq!(r.zoom, 1.25);
        assert_eq!(r.user_presets.len(), 1);
        assert!(r.column_shown());
    }

    fn song(app: &mut App, path: Option<&Path>) {
        let (path, kit) = (path.map(Path::to_path_buf), Kit::Standard);
        app.settle(path, rbs::Song::empty(), None, STANDARD.into(), kit);
    }

    /// File > New, a song without a `NAME.rbr` and one with a broken one give the default
    /// rack; a song with a `NAME.rbr` gets the whole rack of it.
    #[test]
    fn the_rack_returns_to_its_default_state_when_the_song_changes() {
        let dir = tempfile::tempdir().unwrap();
        let fresh = app();
        let mut app = app();
        // File > New
        dirty(&mut app);
        assert_ne!(app.master_rack.settings, fresh.master_rack.settings);
        app.new_now();
        assert_default(&app, &fresh);
        // a song without a NAME.rbr
        dirty(&mut app);
        song(&mut app, Some(&dir.path().join("plain.rbs")));
        assert_default(&app, &fresh);
        // a song with a broken NAME.rbr
        dirty(&mut app);
        let broken = dir.path().join("broken.rbs");
        std::fs::write(rack_file::sibling_path(&broken), "this is [ not toml").unwrap();
        song(&mut app, Some(&broken));
        assert_default(&app, &fresh);
        assert!(app.status.as_deref().unwrap().contains("not loaded"));
        // a song with a NAME.rbr gets that rack, copies, cables and trims
        let kept = dir.path().join("kept.rbs");
        let want = busy();
        rack_file::write_rack(&rack_file::sibling_path(&kept), &want.0, &want.1).unwrap();
        app.new_now();
        song(&mut app, Some(&kept));
        assert_rack(&app, &want);
        // and the next song without one is back to the default
        dirty(&mut app);
        song(&mut app, Some(&dir.path().join("plain.rbs")));
        assert_default(&app, &fresh);
    }

    /// An old `.rbr` (version 2) beside a song loads as the default patch with its settings in
    /// bank #1, its LFO and its CV cable.
    #[test]
    fn an_old_version_2_rbr_loads_as_the_default_patch() {
        let dir = tempfile::tempdir().unwrap();
        let tune = dir.path().join("old.rbs");
        let text = "format = \"OpenRB-F38 Master Rack\"\nversion = 2\n\
                    [eq]\nenabled = true\noutput_db = 2.5\n\
                    [lfo.lfo1]\non = true\nrate_hz = 3\n\
                    [[cv]]\nfrom = \"lfo1.out1\"\nto = \"eq.output_db\"\ntrim = -0.5\n";
        std::fs::write(rack_file::sibling_path(&tune), text).unwrap();
        let mut app = app();
        dirty(&mut app);
        song(&mut app, Some(&tune));
        let r = &app.master_rack;
        assert_eq!(r.settings.patch, RackPatch::default());
        assert!(r.settings.active && !r.bypass && !r.holding());
        assert_eq!(r.settings.banks[0].eq.output_db, 2.5);
        assert!(r.settings.banks[0].lfo.lfo[0].on);
        let cable = r.settings.cv.cable_into(key("eq.output_db")).unwrap();
        assert_eq!(cable.trim, -0.5);
        assert_eq!(r.settings.cv.cables().count(), 1);
        assert_eq!(r.rack_trims().get(key("eq#2.output_db")), CV_DEFAULT_TRIM);
    }

    /// The app with a player, as `tests/menu.rs`'s harness: its window drawn headless, the
    /// audio callback run by hand.
    struct Live {
        app: App,
        audio: orb_player::Audio,
        ctx: egui::Context,
    }

    impl Live {
        fn new() -> Self {
            let samples = rbm::standard::builtin_samples();
            let tables = Arc::new(orb_engine::tables::Tables::new());
            let (link, audio) = Link::new(tables, Some(samples.clone()));
            let mut app = App::with_link(Panel::new(), link, None);
            app.samples = Some(samples);
            let ctx = egui::Context::default();
            egui_extras::install_image_loaders(&ctx);
            let mut l = Self { app, audio, ctx };
            l.calls(1);
            l
        }

        /// `n` engine calls, then a frame of the window.
        fn calls(&mut self, n: usize) {
            let mut out = vec![0i16; 2 * orb_player::CALL_FRAMES * n];
            for c in out.chunks_mut(2 * orb_player::CALL_FRAMES) {
                self.audio.render_i16(c);
            }
            let size = egui::vec2(crate::layout::PANEL_W, crate::layout::PANEL_H);
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..Default::default()
            };
            let app = &mut self.app;
            let mut out = self.ctx.run_ui(input, |ui| app.show(ui));
            out.textures_delta.clear();
        }

        fn open(&mut self, path: &Path) {
            self.app.open_song(path);
            assert!(self.app.errors.is_empty(), "{:?}", self.app.errors);
            self.calls(2);
        }

        fn export(&mut self, path: PathBuf) {
            self.app.chosen(Mode::Export, path);
            for _ in 0..6000 {
                if !self.app.exporting() {
                    assert!(self.app.errors.is_empty(), "{:?}", self.app.errors);
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
                self.app.poll_export(&self.ctx);
            }
            panic!("the export did not finish");
        }
    }

    fn diag_song() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/songs/diag/songs/303_saw_lowcut.rbs")
    }

    impl Live {
        /// A frame on a screen with room for the rack's window, with `events`, then an engine
        /// call, which takes what the frame sent.
        fn rack_frame(&mut self, events: Vec<egui::Event>) {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1600.0, 1200.0),
                )),
                events,
                ..Default::default()
            };
            let app = &mut self.app;
            let mut out = self.ctx.run_ui(input, |ui| app.show(ui));
            out.textures_delta.clear();
            let mut audio = vec![0i16; 2 * orb_player::CALL_FRAMES];
            self.audio.render_i16(&mut audio);
        }

        /// Presses at `from`, moves to `to` and lets go; a click when they are the same.
        fn pointer(&mut self, from: egui::Pos2, to: egui::Pos2) {
            let through = if from == to {
                from
            } else {
                from + egui::vec2(0.0, 12.0)
            };
            let button = |pos, pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            for events in [
                vec![egui::Event::PointerMoved(from)],
                vec![button(from, true)],
                vec![egui::Event::PointerMoved(through)],
                vec![egui::Event::PointerMoved(to)],
                vec![button(to, false)],
                vec![],
                vec![],
            ] {
                self.rack_frame(events);
            }
        }
    }

    /// A click on a back arrow reaches the player as the front's drag does, and leaves the
    /// song's modified mark as that does (task-258).
    #[test]
    fn an_arrow_reaches_the_player_as_a_drag_does() {
        let eq = ModuleRef::new(ModuleKind::Eq, 0);
        let mut marks = vec![];
        for arrow in [false, true] {
            let mut l = Live::new();
            l.open(&diag_song());
            l.app.master_rack.open = true;
            if arrow {
                l.app.master_rack.flip();
            }
            for _ in 0..40 {
                l.rack_frame(vec![]);
            }
            let before = l.audio.master_rack().settings.patch;
            assert_eq!(before, l.app.master_rack.settings.patch);
            assert!(!l.app.doc.modified);
            let at = |l: &Live, m, a| crate::masterrack::MasterRack::module_widget(&l.ctx, m, a);
            if arrow {
                let p = at(&l, eq, Some(true));
                l.pointer(p, p);
            } else {
                // by its title, above ORB-LFO2000
                let lfo = ModuleRef::new(ModuleKind::Lfo, 0);
                let (from, to) = (at(&l, eq, None), at(&l, lfo, None));
                l.pointer(from, to);
            }
            let patch = l.app.master_rack.settings.patch;
            assert_eq!(patch.position(eq), Some(0), "arrow {arrow}");
            assert_eq!(l.audio.master_rack().settings.patch, patch, "arrow {arrow}");
            // Custom: no preset's number
            assert_eq!(l.app.master_rack.selected_preset, usize::MAX);
            marks.push(l.app.doc.modified);
        }
        assert_eq!(marks, [true, true], "a drag and an arrow are edits");
    }

    /// Task-274: every kind of rack edit that `NAME.rbr` keeps makes closing, another song and
    /// File > New ask.
    #[test]
    fn every_kind_of_rack_edit_asks_to_save() {
        use crate::masterrack::{MasterRack, eq_presets, factory_presets, vinyl_presets};
        use crate::rack_file::{Cable, CableColor, FixedCable};
        let dir = tempfile::tempdir().unwrap();
        let tune = dir.path().join("tune.rbs");
        let other = dir.path().join("other.rbr");
        let mut l = Live::new();
        l.open(&diag_song());
        let (s, t) = busy();
        l.app.master_rack.apply_rack(s);
        l.app.master_rack.set_rack_trims(t);
        l.app.save_to(&tune);
        assert!(l.app.errors.is_empty(), "{:?}", l.app.errors);
        rack_file::write_rack(&other, &rack_file::default_rack(), &RackCvTrims::default()).unwrap();

        fn eq(n: u8) -> ModuleRef {
            ModuleRef::new(ModuleKind::Eq, n)
        }
        fn trim(r: &mut MasterRack, k: &str, v: f32) {
            let mut t = r.rack_trims().clone();
            t.set(key(k), v);
            r.set_rack_trims(t);
        }
        type Edit = fn(&mut MasterRack);
        let edits: [(&str, Edit); 17] = [
            ("knob", |r| r.settings.banks[1].eq.output_db = 1.5),
            ("switch", |r| r.settings.banks[0].eq.enabled = false),
            ("POWER", |r| r.settings.active = false),
            ("input trim", |r| r.settings.banks[0].input_trim_db = -5.0),
            ("rack preset", |r| r.apply(factory_presets()[1].settings)),
            ("EQ preset", |r| r.settings.banks[0].eq = eq_presets()[1].eq),
            ("vinyl preset", |r| {
                r.settings.banks[0].vinyl = vinyl_presets()[1].vinyl
            }),
            ("module added", |r| {
                r.settings.insert(ModuleKind::Stereo, 0).unwrap();
            }),
            ("module moved", |r| {
                r.settings.move_to(eq(1), 0).unwrap();
            }),
            ("module removed", |r| r.settings.remove(eq(1)).unwrap()),
            ("audio cable", |r| {
                let (_, to) = r.settings.patch.cables().next().unwrap();
                r.settings.patch.disconnect(to).unwrap();
            }),
            ("CV cable", |r| {
                r.settings.cv.unplug_input(key("eq#2.band3.gain_db"));
            }),
            ("cable trim", |r| {
                assert!(r.settings.cv.set_trim(key("eq#2.band3.gain_db"), 0.1));
                trim(r, "eq#2.band3.gain_db", 0.1);
            }),
            ("unplugged trim", |r| trim(r, "eq#2.output_db", 0.2)),
            ("cable color", |r| {
                let mut c = r.cable_colors().clone();
                c.set(Cable::Fixed(FixedCable::Meters), Some(CableColor::Pink));
                r.set_cable_colors(c);
            }),
            ("LFO control", |r| {
                r.settings.banks[1].lfo.lfo[0].rate_hz = 4.0
            }),
            ("mixer", |r| r.settings.banks[0].mixer.ch[1].pan = 0.5),
        ];
        for (name, edit) in edits {
            l.app.open_now(&tune);
            l.calls(1);
            assert!(l.app.request_close(), "{name}: modified as opened");
            edit(&mut l.app.master_rack);
            assert!(!l.app.request_close(), "{name} does not ask");
            l.app.prompt = None;
        }
        // Load .rbr
        l.app.open_now(&tune);
        l.app.chosen(Mode::OpenRack, other);
        assert!(!l.app.request_close(), "Load .rbr");
        l.app.prompt = None;
        // the song's own rack again: nothing to save
        l.app.open_now(&tune);
        l.app.chosen(Mode::OpenRack, rack_file::sibling_path(&tune));
        assert!(l.app.request_close(), "the same rack");
        // another song and File > New ask too, in the frame of the edit
        l.app.master_rack.settings.banks[0].eq.output_db = 2.0;
        l.app.open_song(&diag_song());
        assert!(l.app.prompt.is_some(), "open");
        l.app.prompt = None;
        l.app.open_now(&tune);
        l.app.master_rack.settings.banks[0].eq.output_db = 2.0;
        l.app.new_song();
        assert!(l.app.prompt.is_some(), "New");
    }

    /// Save at the prompt with a `NAME.rbr` that cannot be written: the guarded action is not
    /// done and the rack stays; Don't Save then does it.
    #[test]
    fn save_at_the_prompt_keeps_the_rack_when_the_rbr_cannot_be_written() {
        use super::{Answer, Then};
        let dir = tempfile::tempdir().unwrap();
        let tune = dir.path().join("tune.rbs");
        let other = dir.path().join("other.rbs");
        std::fs::copy(diag_song(), &tune).unwrap();
        std::fs::copy(diag_song(), &other).unwrap();
        let rbr = rack_file::sibling_path(&tune);
        for then in [Then::Open(other.clone()), Then::New, Then::Quit] {
            let _ = std::fs::remove_dir(&rbr);
            let mut l = Live::new();
            l.open(&tune);
            // a folder where the file goes: it cannot be written
            std::fs::create_dir(&rbr).unwrap();
            l.app.master_rack.settings.banks[0].eq.output_db = 1.5;
            let ask = |app: &mut App| match &then {
                Then::Open(p) => app.open_song(p),
                Then::New => app.new_song(),
                _ => assert!(!app.request_close()),
            };
            ask(&mut l.app);
            assert_eq!(l.app.prompt, Some(then.clone()));
            l.app.answer(Answer::Save);
            l.calls(2);
            let app = &mut l.app;
            assert!(!app.prompting() && !app.close_allowed(), "{then:?}");
            assert_eq!(app.doc.path.as_deref(), Some(tune.as_path()), "{then:?}");
            assert_eq!(app.master_rack.settings.banks[0].eq.output_db, 1.5);
            assert!(app.doc.modified, "{then:?}");
            let errors: Vec<&String> = app.errors.iter().collect();
            assert_eq!(errors.len(), 1, "{errors:?}");
            assert!(errors[0].contains("tune.rbr"), "{errors:?}");
            assert!(errors[0].contains(" was not "), "{errors:?}");
            app.errors.clear();
            // the way out
            ask(app);
            app.answer(Answer::DontSave);
            match &then {
                Then::Open(p) => assert_eq!(app.doc.path.as_ref(), Some(p)),
                Then::New => assert!(app.doc.path.is_none()),
                _ => assert!(app.close_allowed()),
            }
            if then != Then::Quit {
                assert!(!app.doc.modified);
                assert_eq!(app.master_rack.settings, rack_file::default_rack());
            }
        }
    }

    /// What is only a view or a setting of the rack window does not ask.
    #[test]
    fn a_view_of_the_rack_does_not_ask_to_save() {
        use crate::masterrack::MeterView;
        let mut l = Live::new();
        l.open(&diag_song());
        let r = &mut l.app.master_rack;
        r.open = true;
        r.zoom = 1.25;
        r.texture = Default::default();
        r.cable_anim = false;
        r.meter_view = MeterView::In;
        r.new_preset_name = "mine".into();
        r.store("mine".into());
        r.show_column(true);
        r.take_in_hand(ModuleRef::new(ModuleKind::Eq, 0));
        for _ in 0..10 {
            l.rack_frame(vec![]);
        }
        l.app.master_rack.flip();
        for _ in 0..10 {
            l.rack_frame(vec![]);
        }
        assert!(l.app.request_close());
        assert!(!l.app.doc.modified);
    }

    /// Task-274: opening a song (with no `.rbr`, a broken one or one of any version), File >
    /// New, Save and playing with an LFO patched leave the song unmodified; a `.rbr` that
    /// cannot be written leaves it modified.
    #[test]
    fn opening_saving_and_playing_leave_the_rack_unmodified() {
        let dir = tempfile::tempdir().unwrap();
        let tune = dir.path().join("tune.rbs");
        std::fs::copy(diag_song(), &tune).unwrap();
        let rbr = rack_file::sibling_path(&tune);
        let mut l = Live::new();
        let unmodified = |l: &mut Live, what: &str| {
            l.calls(2);
            assert!(l.app.request_close(), "{what}");
        };
        l.open(&tune);
        unmodified(&mut l, "no .rbr");
        l.app.save_to(&tune);
        assert!(!rbr.exists());
        unmodified(&mut l, "Save of an unused rack");
        std::fs::write(&rbr, "this is [ not toml").unwrap();
        l.open(&tune);
        unmodified(&mut l, "broken .rbr");
        for version in 1..=4 {
            let head = "format = \"OpenRB-F38 Master Rack\"\n";
            let mut text = format!("{head}version = {version}\n[eq]\noutput_db = 2.5\n");
            if version >= 2 {
                text += "[[cv]]\nfrom = \"lfo1.out1\"\nto = \"eq.output_db\"\ntrim = 0.5\n";
            }
            std::fs::write(&rbr, text).unwrap();
            l.app.open_now(&tune);
            assert_eq!(l.app.master_rack.settings.banks[0].eq.output_db, 2.5);
            unmodified(&mut l, &format!("version {version}"));
        }
        l.app.new_now();
        unmodified(&mut l, "File > New");

        // playing, the rack shown from both sides, LFO #2 moving a control of EQ #2
        let (s, t) = busy();
        l.app.open_now(&tune);
        l.app.master_rack.apply_rack(s);
        l.app.master_rack.set_rack_trims(t);
        l.app.send_rack();
        l.app.save_to(&tune);
        unmodified(&mut l, "Save");
        l.open(&tune);
        l.app.master_rack.open = true;
        l.app.panel.press("transport.play", 0.0);
        for side in 0..2 {
            for _ in 0..60 {
                l.rack_frame(vec![]);
            }
            assert!(l.app.panel.transport.playing, "side {side}");
            l.app.master_rack.flip();
        }
        unmodified(&mut l, "playing");

        // the rack cannot be written: it is still to save
        std::fs::remove_file(&rbr).unwrap();
        std::fs::create_dir(&rbr).unwrap();
        l.app.master_rack.settings.banks[0].eq.output_db = 1.0;
        l.app.save_to(&tune);
        assert!(!l.app.request_close(), "{:?}", l.app.status);
    }

    /// Task-284: a `.rbr` that was not read is copied before Save, Save As onto another
    /// song's name and Save `.rbr` write over it, and the messages say so.
    #[test]
    fn a_rbr_that_was_not_read_is_kept_before_it_is_written_over() {
        const NEWER: &[u8] = b"format = \"OpenRB-F38 Master Rack\"\nversion = 99\n# mine\n";
        let dir = tempfile::tempdir().unwrap();
        let file = |name: &str| dir.path().join(name);
        let (tune, other) = (file("tune.rbs"), file("other.rbs"));
        std::fs::copy(diag_song(), &tune).unwrap();
        std::fs::copy(diag_song(), &other).unwrap();
        let read = |name: &str| std::fs::read(file(name)).unwrap();
        let status = |app: &App| app.status.clone().unwrap();
        std::fs::write(file("tune.rbr"), NEWER).unwrap();
        let mut l = Live::new();
        l.open(&tune);
        let s = status(&l.app);
        assert!(
            s.starts_with("Master Rack preset not loaded (saving will first"),
            "{s}"
        );
        assert!(s.contains("version 99"), "{s}");
        // Save
        l.app.save_to(&tune);
        assert_eq!(read("tune.rbr.bak"), NEWER);
        let s = status(&l.app);
        assert!(s.contains("the old rack preset is kept as "), "{s}");
        assert!(s.ends_with("tune.rbr.bak"), "{s}");
        // the file is the app's now: no second copy
        l.app.save_to(&tune);
        assert!(!status(&l.app).contains("kept"), "{:?}", l.app.status);
        assert!(!file("tune.rbr.bak2").exists());
        // replaced since it was read: Save looks at the file
        std::fs::write(file("tune.rbr"), "typo [").unwrap();
        l.app.save_to(&tune);
        assert_eq!(read("tune.rbr.bak2"), b"typo [");
        // Save As onto a song whose .rbr was never opened, with a rack never used
        l.app.new_now();
        std::fs::write(file("other.rbr"), NEWER).unwrap();
        l.app.chosen(Mode::SaveSong, other.clone());
        assert_eq!(read("other.rbr.bak"), NEWER);
        assert!(
            status(&l.app).ends_with("other.rbr.bak"),
            "{:?}",
            l.app.status
        );
        // Save .rbr by hand
        std::fs::write(file("hand.rbr"), NEWER).unwrap();
        l.app.chosen(Mode::SaveRack, file("hand.rbr"));
        assert_eq!(read("hand.rbr.bak"), NEWER);
        assert!(
            status(&l.app).ends_with("hand.rbr.bak"),
            "{:?}",
            l.app.status
        );
        // a file read with a warning is written as before
        let warned = "format = \"OpenRB-F38 Master Rack\"\nversion = 4\nsurprise = 1\n";
        std::fs::write(file("tune.rbr"), warned).unwrap();
        l.app.open_now(&tune);
        assert!(status(&l.app).contains("unknown key"), "{:?}", l.app.status);
        l.app.save_to(&tune);
        assert!(!status(&l.app).contains("kept"), "{:?}", l.app.status);
        assert!(!file("tune.rbr.bak3").exists());
        assert!(l.app.errors.is_empty(), "{:?}", l.app.errors);

        // no copy can be made (every name is taken): the song is saved, the .rbr is not
        std::fs::write(file("tune.rbr"), NEWER).unwrap();
        for n in 3..=99 {
            std::fs::write(file(&format!("tune.rbr.bak{n}")), n.to_string()).unwrap();
        }
        std::fs::write(file("tune.rbr.bak"), "a").unwrap();
        std::fs::remove_file(&tune).unwrap();
        l.app.save_to(&tune);
        assert!(tune.is_file() && l.app.doc.modified);
        assert_eq!(read("tune.rbr"), NEWER);
        let s = status(&l.app);
        assert!(s.contains("; the rack preset was not saved: "), "{s}");
        assert!(
            s.contains("not overwritten, a copy of it could not be made"),
            "{s}"
        );
        l.app.chosen(Mode::SaveRack, file("tune.rbr"));
        assert_eq!(read("tune.rbr"), NEWER);
        let errors: Vec<&String> = l.app.errors.iter().collect();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert!(errors[0].contains("not overwritten"), "{errors:?}");
    }

    /// AC #4 of task-260: a cable's color is saved with the song and comes back with it, also
    /// for a rack that is otherwise the default one; File > New and a song without a `.rbr`
    /// have none.
    #[test]
    fn a_cable_color_is_saved_with_the_song() {
        use crate::rack_file::{Cable, CableColor, CableColors, FixedCable};
        let dir = tempfile::tempdir().unwrap();
        let tune = dir.path().join("tune.rbs");
        let mut l = Live::new();
        l.open(&diag_song());
        let app = &mut l.app;
        let mut colors = CableColors::default();
        colors.set(Cable::Fixed(FixedCable::Output), Some(CableColor::Pink));
        app.master_rack.set_cable_colors(colors.clone());
        app.save_to(&tune);
        assert!(app.errors.is_empty(), "{:?}", app.errors);
        assert!(rack_file::sibling_path(&tune).is_file());
        app.new_now();
        assert!(app.master_rack.cable_colors().is_empty());
        l.open(&tune);
        let app = &mut l.app;
        assert_eq!(*app.master_rack.cable_colors(), colors);
        song(app, Some(&dir.path().join("plain.rbs")));
        assert!(app.master_rack.cable_colors().is_empty());
    }

    /// A busy modular rack saved with the song comes back when the song is opened again; the
    /// same through Save and Load `.rbr`; File > New and a song without a `.rbr` after it give
    /// the default rack; the export renders the modular patch, as the engine does.
    #[test]
    fn the_whole_rack_is_saved_with_the_song_and_exported() {
        let dir = tempfile::tempdir().unwrap();
        let mut l = Live::new();
        l.open(&diag_song());
        let want = busy();
        l.app.master_rack.apply_rack(want.0);
        l.app.master_rack.set_rack_trims(want.1.clone());
        l.app.send_rack();
        // the song saved with the rack on: NAME.rbr beside it
        let tune = dir.path().join("tune.rbs");
        l.app.save_to(&tune);
        assert!(l.app.errors.is_empty(), "{:?}", l.app.errors);
        assert!(rack_file::sibling_path(&tune).is_file());
        let fresh = app();
        // File > New: the default rack
        l.app.new_now();
        l.calls(1);
        let r = &l.app.master_rack;
        assert_eq!(r.settings, rack_file::default_rack());
        assert_eq!(*r.rack_trims(), RackCvTrims::default());
        // the song again: the whole rack
        l.open(&tune);
        assert_rack(&l.app, &want);
        // Save .rbr and Load .rbr by hand
        let hand = dir.path().join("hand.rbr");
        l.app.chosen(Mode::SaveRack, hand.clone());
        assert!(l.app.errors.is_empty(), "{:?}", l.app.errors);
        l.app.new_now();
        l.calls(1);
        assert_eq!(l.app.master_rack.settings, fresh.master_rack.settings);
        l.app.chosen(Mode::OpenRack, hand);
        assert_rack(&l.app, &want);
        // a song without a .rbr after it: the default rack
        let plain = dir.path().join("plain.rbs");
        std::fs::copy(diag_song(), &plain).unwrap();
        // the loaded rack is an edit of this song: opening asks (task-274)
        l.open(&plain);
        l.app.answer(super::Answer::DontSave);
        l.calls(2);
        assert_eq!(l.app.master_rack.settings, rack_file::default_rack());
        // the export of the song with the busy rack is the engine's render through it
        l.open(&tune);
        assert_rack(&l.app, &want);
        let song = load_song(&tune).unwrap_or_else(|_| panic!("the saved song"));
        let (samples, keys) = Renderer::new(ModOpts::default())
            .render_keyed("x", &song, DEFAULT_IDLE_BLOCKS)
            .unwrap_or_else(|orb_cli::Fail(_, m)| panic!("{m}"));
        let transport = SongTransport::export(&song.globals);
        let rack = |s: &RackSettings| {
            orb_engine::master_rack::process_interleaved_i16_keyed(s, &samples, &keys, transport)
        };
        let through = rack(&want.0);
        // the copies are heard: only the first instances would sound otherwise
        let mut first = want.0;
        first.patch = RackPatch::default();
        first.cv = Default::default();
        assert_ne!(through, rack(&first));
        let flac = dir.path().join("tune.flac");
        l.export(flac.clone());
        let encoded = orb_cli::encode::encode(
            orb_cli::encode::Format::Flac,
            &through,
            orb_cli::render::DEFAULT_QUALITY,
        )
        .unwrap();
        assert!(std::fs::read(&flac).unwrap() == encoded, "the FLAC export");
        // and the 24-bit WAV (the rack's float output)
        let wav = dir.path().join("tune.wav");
        l.export(wav.clone());
        let f32s = orb_engine::master_rack::process_interleaved_f32_keyed(
            &want.0, &samples, &keys, transport,
        );
        let want_wav = crate::hires::encode(&f32s, 44_100);
        assert!(
            std::fs::read(&wav).unwrap() == want_wav,
            "the 24-bit WAV export"
        );
    }

    /// A song saved with the rack in bypass reopens in bypass with the same rack (task-220);
    /// a song that never used the rack gets no `NAME.rbr`; an existing `NAME.rbr` is always
    /// rewritten; Load `.rbr` by hand turns the rack on unless the file says bypass.
    #[test]
    fn a_song_saved_in_bypass_reopens_in_bypass_with_its_rack() {
        let dir = tempfile::tempdir().unwrap();
        let mut l = Live::new();
        l.open(&diag_song());
        // a song that never used the rack: bypass, the default rack, no NAME.rbr
        let plain = dir.path().join("plain.rbs");
        l.app.save_to(&plain);
        assert!(l.app.errors.is_empty(), "{:?}", l.app.errors);
        assert!(plain.is_file() && !rack_file::sibling_path(&plain).exists());
        // the busy rack, in bypass: the file is written and says so
        let mut want = busy();
        want.0.active = false;
        l.app.master_rack.apply_rack(want.0);
        l.app.master_rack.set_rack_trims(want.1.clone());
        l.app.send_rack();
        assert!(l.app.master_rack.bypass);
        let tune = dir.path().join("tune.rbs");
        l.app.save_to(&tune);
        let rbr = rack_file::sibling_path(&tune);
        assert!(
            std::fs::read_to_string(&rbr)
                .unwrap()
                .contains("active = false")
        );
        // File > New, then the song again: the same modules, cables, trims and settings,
        // in bypass
        l.app.new_now();
        l.calls(1);
        assert_eq!(l.app.master_rack.settings, rack_file::default_rack());
        l.open(&tune);
        assert_rack(&l.app, &want);
        assert!(l.app.master_rack.bypass && !l.app.master_rack.settings.active);
        assert!(l.app.status.as_deref().unwrap().contains("in bypass"));
        // the same rack turned on: it reopens on
        let mut on = want.clone();
        on.0.active = true;
        l.app.master_rack.apply_rack(on.0);
        l.app.master_rack.set_rack_trims(on.1.clone());
        l.app.save_to(&tune);
        l.app.new_now();
        l.open(&tune);
        assert_rack(&l.app, &on);
        // an existing NAME.rbr is rewritten even when the rack went back to the default in
        // bypass: it never holds an older state than the song
        l.app.new_now();
        l.app.save_to(&tune);
        assert!(rbr.is_file());
        l.open(&tune);
        assert_eq!(l.app.master_rack.settings, rack_file::default_rack());
        assert!(l.app.master_rack.bypass);
        // Load .rbr by hand: a file in bypass loads in bypass, one without the key loads on
        let hand = dir.path().join("hand.rbr");
        rack_file::write_rack(&hand, &want.0, &want.1).unwrap();
        l.app.new_now();
        l.app.chosen(Mode::OpenRack, hand.clone());
        assert_rack(&l.app, &want);
        assert!(l.app.status.as_deref().unwrap().contains("in bypass"));
        let old = dir.path().join("old.rbr");
        let text = std::fs::read_to_string(&hand).unwrap();
        assert!(text.contains("active = false\n"));
        std::fs::write(&old, text.replace("active = false\n", "")).unwrap();
        l.app.new_now();
        l.app.chosen(Mode::OpenRack, old);
        assert_rack(&l.app, &on);
        // Save .rbr by hand stores the state too
        l.app.new_now();
        l.app.master_rack.apply_rack(want.0);
        l.app.chosen(Mode::SaveRack, dir.path().join("saved.rbr"));
        let saved = std::fs::read_to_string(dir.path().join("saved.rbr")).unwrap();
        assert!(saved.contains("active = false"));
    }

    /// An imported AI song (task-232) is a new song: its rack is the default one (bypass, no
    /// cable) even when the song before had a busy rack on, and nothing is written beside that
    /// song (no `NAME.rbr`).
    #[test]
    fn an_imported_ai_song_resets_the_rack_and_writes_no_rbr_beside_the_old_song() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("old.rbs");
        std::fs::copy(diag_song(), &old).unwrap();
        let mut l = Live::new();
        l.open(&old);
        let mut want = busy();
        want.0.active = true;
        l.app.master_rack.apply_rack(want.0);
        l.app.master_rack.set_rack_trims(want.1.clone());
        l.app.send_rack();
        assert!(!l.app.master_rack.bypass);
        assert_ne!(l.app.master_rack.settings, rack_file::default_rack());
        let answer =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/ai_song/acid_loop.orb.json");
        l.app.ai.answer = std::fs::read_to_string(answer).unwrap();
        l.app.ai_import();
        // the busy rack is not saved: the import asks first (task-274)
        l.app.answer(super::Answer::DontSave);
        l.calls(2);
        assert!(l.app.errors.is_empty(), "{:?}", l.app.errors);
        assert_eq!(l.app.ai.outcome, crate::ai_song::Outcome::Opened);
        assert!(l.app.doc.path.is_none());
        assert_eq!(l.app.master_rack.settings, rack_file::default_rack());
        assert!(l.app.master_rack.bypass);
        let mut names: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, ["old.rbs"]);
    }
}

/// The recent songs of File > Open (task-273): those opened or saved.
#[cfg(test)]
mod recent_files_tests {
    use std::path::Path;

    use crate::app::App;
    use crate::link::Link;
    use crate::model::Panel;
    use crate::settings::Settings;

    #[test]
    fn songs_opened_or_saved_are_the_recent_files() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("ui.toml");
        let song = |name: &str| dir.path().join(name);
        let diag = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/songs/diag/songs/303_saw_lowcut.rbs");
        std::fs::copy(&diag, song("a.rbs")).unwrap();
        std::fs::copy(&diag, song("b.rbs")).unwrap();
        let samples = rbm::standard::builtin_samples();
        let tables = std::sync::Arc::new(orb_engine::tables::Tables::new());
        let (link, _audio) = Link::new(tables, Some(samples.clone()));
        let mut app = App::with_link(Panel::new(), link, None);
        app.samples = Some(samples);
        app.settings = Settings::load_from(&file);
        app.open_now(&song("a.rbs"));
        app.open_now(&song("b.rbs"));
        // a song that does not open is not recent
        app.open_now(&song("missing.rbs"));
        app.errors.clear();
        app.save_to(&song("c.rbs"));
        assert!(app.errors.is_empty(), "{:?}", app.errors);
        app.open_now(&song("a.rbs"));
        let want = [song("a.rbs"), song("c.rbs"), song("b.rbs")];
        assert_eq!(app.settings.recent_files, want);
        assert_eq!(Settings::load_from(&file).recent_files, want);
    }
}
