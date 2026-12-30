//! The in-app file browser (task-046): a modal overlay drawn with egui, used instead of any
//! native dialog to open and save songs (`.rbs`), to choose the export target (path and format
//! `.wav`, `.flac` or `.ogg`, the containers `orb render` writes) and to choose an RBM mod.
//!
//! A component for the menu (task-047). The caller makes a [`Browser`] for a [`Mode`], calls
//! [`Browser::show`] every frame while it is open, and acts on the [`Poll`] it returns:
//!
//! ```ignore
//! let mut browser = Browser::new(Mode::OpenSong, &settings);
//! // every frame:
//! match browser.show(ctx, &mut settings) {
//!     Poll::Open => {}
//!     Poll::Chosen(path) => { /* load, save or export `path` */ }
//!     Poll::Cancelled => { /* drop the browser */ }
//! }
//! ```
//!
//! What it does: lists a folder in a table of name, date and size (folders first, then the files
//! of the mode's extensions, or every file with "All files"), sorted by the heading clicked,
//! narrowed by the search box and the date filter (task-273), and in the reading modes also over
//! the folders below ("Include subfolders"). For songs it marks those with a `NAME.rbr`, filters
//! by that, and says of the selected one what File > Info reads and what its rack holds. It
//! navigates by mouse (click, double click, the Up button, the places, recent files and recent
//! folders on the left) and by keyboard (Up/Down/PageUp/PageDown/Home/End select, Enter opens a
//! folder or accepts a file, Backspace and Alt+Up go to the parent, Ctrl/Cmd+L edits the path,
//! Ctrl/Cmd+F goes to the search, typing a letter jumps to the next name that starts with it,
//! Esc empties the search, then cancels). The save and export modes have a name field and ask
//! before replacing a file; every problem (a folder that cannot be read, a bad name, a missing
//! folder, a mod orb cannot load) is shown in the dialog. A mod that is not recrypted is listed
//! and marked "needs orb mod recrypt" (docs/rbm.md section 12.4); it cannot be chosen. The
//! folders, the order and the dialog's size are kept in [`Settings`].

mod facts;
mod query;
mod scan;
mod view;
#[cfg(test)]
mod wood_tests;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Weak;
use std::time::{Duration, SystemTime};

use chrono::NaiveDate;
use eframe::egui::{
    self, Align, Color32, Context, Event, Frame, Id, Key, Layout, Margin, Modal, Modifiers, Rect,
    RichText, Stroke, TextEdit, Ui,
};
use orb_modules::{DirSource, ModulesDir};

pub use facts::{Facts, RackLine, SongLine};
pub use query::{DateFilter, RackFilter, SortKey};
pub use scan::{Entry, MAX_FOUND, SearchState};

use crate::modules;
use crate::palette::{AMBER, BG, INK, INK_DIM, SLATE_DARK, SLATE_LINE};
use crate::settings::{self, Settings};
use crate::shortcuts;
use crate::wood;

// The art's palette (crates/orb-ui-art/src/svg.rs `pal`); the colors the windows share are in
// `crate::palette`.
const SLATE: Color32 = Color32::from_rgb(0x3b, 0x46, 0x56);
const RED: Color32 = Color32::from_rgb(0xe2, 0x41, 0x3b);
const ORANGE: Color32 = Color32::from_rgb(0xf0, 0x8a, 0x24);
const GOLD: Color32 = Color32::from_rgb(0xcd, 0xb5, 0x4a);

const ROW_H: f32 = 20.0;
/// The dialog's width and the list's height until the user drags the grip.
const WIDTH: f32 = 640.0;
const LIST_H: f32 = 270.0;
/// The dialog's margin around its content, and its outline.
const PAD: f32 = 10.0;
const LINE: f32 = 1.0;
/// The narrowest a side gets (margin, cheek and gap together) in a small window.
const MIN_SIDE: f32 = 10.0;
/// How often the dialog is drawn again while something is being read.
const READING_REPAINT: Duration = Duration::from_millis(50);
/// How soon an idle window with a date filter looks whether the day has changed.
const DATE_REPAINT: Duration = Duration::from_secs(60);

/// The dialog's two sides: the margin, the wooden cheek and the room to the content.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Sides {
    margin: f32,
    wood: f32,
    gap: f32,
}

impl Sides {
    /// The sides of a content `width` wide on a screen `screen` wide: the content keeps its
    /// width, the cheeks take what is left, as wide as the other windows' where there is room.
    fn beside(width: f32, screen: f32) -> Self {
        let full = PAD + wood::WOOD_W + wood::GAP;
        // one point is left free at each edge of the screen
        let free = (screen - width) / 2.0 - LINE - 1.0;
        let side = free.floor().clamp(MIN_SIDE, full);
        // the margin goes first, then the cheek and the gap get narrower
        let margin = (side - wood::WOOD_W - wood::GAP).max(0.0);
        let cheek = (side - margin - 2.0).min(wood::WOOD_W);
        Self {
            margin,
            wood: cheek,
            gap: side - margin - cheek,
        }
    }
}

/// What the browser is asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// An existing `.rbs` song.
    OpenSong,
    /// A `.rbs` song to write (an existing file is replaced after a confirmation).
    SaveSong,
    /// The audio file to write: `.wav`, `.flac` or `.ogg`.
    Export,
    /// An existing `.rbm` mod.
    ChooseMod,
    /// An existing `.rbr` Master Rack preset.
    OpenRack,
    /// A `.rbr` Master Rack preset to write.
    SaveRack,
    /// The AI's answer, a `.json` or `.txt` file (File > AI Song..., task-232).
    OpenAnswer,
    /// The prompt of File > AI Song... as a `.txt` file to write.
    SavePrompt,
}

impl Mode {
    fn title(self) -> &'static str {
        match self {
            Mode::OpenSong => "Open song",
            Mode::SaveSong => "Save song",
            Mode::Export => "Export audio",
            Mode::ChooseMod => "Choose mod",
            Mode::OpenRack => "Load rack preset",
            Mode::SaveRack => "Save rack preset",
            Mode::OpenAnswer => "Open the AI's answer",
            Mode::SavePrompt => "Save the prompt",
        }
    }

    fn button(self) -> &'static str {
        match self {
            Mode::OpenSong | Mode::ChooseMod | Mode::OpenRack | Mode::OpenAnswer => "Open",
            Mode::SaveSong | Mode::SaveRack | Mode::SavePrompt => "Save",
            Mode::Export => "Export",
        }
    }

    fn writes(self) -> bool {
        matches!(
            self,
            Mode::SaveSong | Mode::Export | Mode::SaveRack | Mode::SavePrompt
        )
    }
}

/// The container of an exported file, chosen by the extension as `orb render` does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportFormat {
    Wav,
    Flac,
    Ogg,
}

impl ExportFormat {
    pub const ALL: [ExportFormat; 3] = [ExportFormat::Wav, ExportFormat::Flac, ExportFormat::Ogg];

    pub fn extension(self) -> &'static str {
        match self {
            ExportFormat::Wav => "wav",
            ExportFormat::Flac => "flac",
            ExportFormat::Ogg => "ogg",
        }
    }

    pub fn from_extension(ext: Option<&str>) -> Option<Self> {
        let ext = ext?.to_ascii_lowercase();
        Self::ALL.into_iter().find(|f| f.extension() == ext)
    }

    /// The format a chosen export path asks for.
    pub fn of_path(path: &Path) -> Option<Self> {
        Self::from_extension(path.extension().and_then(|e| e.to_str()))
    }
}

/// The sample format of a WAV export. Only an export through the Master Rack offers the 24-bit
/// ones: without the rack the export is the original's render, 16-bit 44.1 kHz.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum WavQuality {
    /// 16-bit 44.1 kHz, as the original exports.
    Original16,
    /// 24-bit 44.1 kHz: the rack's output without the rounding to 16 bits.
    #[default]
    Hd24k44,
    /// 24-bit 48 kHz: the same, resampled to 48 kHz (video).
    Hd24k48,
}

impl WavQuality {
    pub const ALL: [WavQuality; 3] = [
        WavQuality::Original16,
        WavQuality::Hd24k44,
        WavQuality::Hd24k48,
    ];

    pub fn label(self) -> &'static str {
        match self {
            WavQuality::Original16 => "16-bit 44.1 kHz",
            WavQuality::Hd24k44 => "24-bit 44.1 kHz",
            WavQuality::Hd24k48 => "24-bit 48 kHz",
        }
    }

    /// The sample rate of the file, in Hz.
    pub fn sample_rate(self) -> u32 {
        match self {
            WavQuality::Hd24k48 => 48_000,
            _ => 44_100,
        }
    }
}

/// What a frame of the browser decided.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Poll {
    /// Still open.
    Open,
    /// The user chose this path (for the writing modes: after the overwrite confirmation).
    Chosen(PathBuf),
    /// The user closed it without choosing.
    Cancelled,
}

/// Whether a mod file is usable by orb.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModStatus {
    Ready,
    /// Parses, but is not recrypted (docs/rbm.md section 12.4).
    NeedsRecrypt,
    /// Not an RBM file.
    Invalid(String),
}

impl ModStatus {
    /// Reads the mod at `path` the way `orb` does to decide whether it can load its samples.
    pub fn of(path: &Path) -> Self {
        let data = match std::fs::read(path) {
            Ok(d) => d,
            Err(e) => return ModStatus::Invalid(format!("cannot read: {e}")),
        };
        let rbm = match rbm::Rbm::parse(data) {
            Ok(r) => r,
            Err(e) => return ModStatus::Invalid(e.to_string()),
        };
        match rbm::KeyTable::embedded(&rbm) {
            Some(t) if rbm.slots_covered(&t) => ModStatus::Ready,
            _ => ModStatus::NeedsRecrypt,
        }
    }
}

pub struct Browser {
    mode: Mode,
    dir: PathBuf,
    path_text: String,
    name: String,
    format: ExportFormat,
    /// The WAV sample format, when the export offers a choice (the Master Rack is on).
    wav_quality: Option<WavQuality>,
    show_all: bool,
    /// The folders and files of `dir`.
    listing: Vec<Entry>,
    /// The files a search of `dir` and below has found so far.
    found: Vec<Entry>,
    /// What is shown, in order: indices into `found` while searching below, else `listing`.
    view: Vec<usize>,
    /// The row selected, an index into `view`.
    selected: Option<usize>,
    search: String,
    include_sub: bool,
    date: DateFilter,
    /// The local day the date filter counts from.
    today: NaiveDate,
    rack: RackFilter,
    sort: SortKey,
    descending: bool,
    below: Option<scan::Search>,
    search_limit: usize,
    /// The thread reading the selected song, once one was selected.
    reader: Option<facts::Reader>,
    facts_for: Option<PathBuf>,
    facts: Option<Facts>,
    /// Where the third-party modules are installed.
    modules_dir: Option<ModulesDir>,
    /// The recent songs that are there, for File > Open.
    recent_files: Vec<PathBuf>,
    error: Option<String>,
    /// The errors of the settings writes (the recent-folder note, "Use as ... folder"): they
    /// are not about the dialog's input, the app shows them in its error box
    /// ([`Browser::take_failures`], task-130).
    failures: Vec<String>,
    /// A path that exists and waits for the overwrite confirmation.
    confirm: Option<PathBuf>,
    mods: HashMap<PathBuf, ModStatus>,
    scroll: f32,
    view_h: f32,
    scroll_to_selected: bool,
    first_frame: bool,
    /// The height of the dialog without its table, as the last frame drew it.
    chrome_h: Option<f32>,
    /// Where the widgets were drawn in the last frame, by name (`row:NAME`, `place:LABEL`,
    /// `button:LABEL`): lets tests (and a UI test driver) click them.
    hits: Vec<(String, Rect)>,
}

impl Browser {
    /// A browser for `mode`, starting in the folder of the last file chosen in its kind (songs
    /// and export share one, mods have their own) while it exists, else the songs folder
    /// (songs, export) or the mods folder (mods) of `settings`, else the documents folder.
    /// Offers the WAV sample formats, `current` chosen (an export through the Master Rack).
    pub fn offer_wav_quality(&mut self, current: WavQuality) {
        self.wav_quality = Some(current);
    }

    /// The WAV sample format chosen, when it was offered.
    pub fn wav_quality(&self) -> Option<WavQuality> {
        self.wav_quality
    }

    pub fn new(mode: Mode, settings: &Settings) -> Self {
        let (last, configured) = match mode {
            Mode::ChooseMod => (&settings.last_mod_dir, &settings.mods_dir),
            _ => (&settings.last_song_dir, &settings.songs_dir),
        };
        let dir = [last, configured]
            .into_iter()
            .flatten()
            .find(|d| d.is_dir())
            .cloned()
            .unwrap_or_else(settings::documents_dir);
        let recent_files = if mode == Mode::OpenSong {
            // one that is gone is left out
            settings
                .recent_files
                .iter()
                .filter(|p| p.is_file())
                .cloned()
                .collect()
        } else {
            Vec::new()
        };
        let mut b = Self {
            mode,
            dir: dir.clone(),
            path_text: String::new(),
            name: String::new(),
            format: ExportFormat::Wav,
            wav_quality: None,
            show_all: false,
            listing: Vec::new(),
            found: Vec::new(),
            view: Vec::new(),
            selected: None,
            search: String::new(),
            include_sub: false,
            date: DateFilter::Any,
            today: query::local_day(SystemTime::now()).0,
            rack: RackFilter::All,
            sort: settings.browser_sort,
            descending: settings.browser_sort_desc,
            below: None,
            search_limit: MAX_FOUND,
            reader: None,
            facts_for: None,
            facts: None,
            modules_dir: modules::folder(settings.file.as_deref()),
            recent_files,
            error: None,
            failures: Vec::new(),
            confirm: None,
            mods: HashMap::new(),
            scroll: 0.0,
            view_h: 0.0,
            scroll_to_selected: false,
            first_frame: true,
            chrome_h: None,
            hits: Vec::new(),
        };
        b.go(dir);
        b
    }

    /// An explicit start-folder override: starts in `dir` when it is a folder, whatever the
    /// settings remember. The app does not use it; tests do.
    pub fn with_dir(mut self, dir: &Path) -> Self {
        if dir.is_dir() {
            self.go(dir.to_path_buf());
        }
        self
    }

    /// The suggested file name of a writing mode ("song.rbs"); an export takes the format from
    /// its extension.
    pub fn with_name(mut self, name: &str) -> Self {
        self.name = name.to_string();
        if let Some(f) =
            ExportFormat::from_extension(Path::new(name).extension().and_then(|e| e.to_str()))
        {
            self.format = f;
        }
        self
    }

    /// Takes `dir` as the modules folder, whatever the environment says. Tests use it.
    pub fn with_modules_dir(mut self, dir: &Path) -> Self {
        self.modules_dir = Some(ModulesDir {
            path: dir.to_path_buf(),
            source: DirSource::Option,
        });
        self.reader = None;
        self.facts_for = None;
        self
    }

    /// The rectangle a widget had in the last frame (`row:NAME`, `place:LABEL`,
    /// `recent:LABEL`, `recent_file:NAME`, `button:LABEL`, `sort:name`, `search`, `dialog`).
    pub fn hit(&self, name: &str) -> Option<Rect> {
        self.hits.iter().find(|(n, _)| n == name).map(|(_, r)| *r)
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The text of the dialog's error line, if any.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// The path waiting for the overwrite confirmation, if any.
    pub fn pending_overwrite(&self) -> Option<&Path> {
        self.confirm.as_deref()
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn set_name(&mut self, name: &str) {
        self.name = name.to_string();
    }

    pub fn format(&self) -> ExportFormat {
        self.format
    }

    /// The row `i` of the list.
    fn entry(&self, i: usize) -> &Entry {
        let from = if self.searching_below() {
            &self.found
        } else {
            &self.listing
        };
        &from[self.view[i]]
    }

    /// The rows of the list, in order.
    pub fn entries(&self) -> Vec<&Entry> {
        (0..self.view.len()).map(|i| self.entry(i)).collect()
    }

    /// The listed entries' names, in order (folders first).
    pub fn names(&self) -> Vec<&str> {
        self.entries().iter().map(|e| e.name.as_str()).collect()
    }

    pub fn selected_name(&self) -> Option<&str> {
        self.selected.map(|i| self.entry(i).name.as_str())
    }

    fn selected_path(&self) -> Option<&Path> {
        self.selected.map(|i| self.entry(i).path.as_path())
    }

    /// The text of the search box.
    pub fn search(&self) -> &str {
        &self.search
    }

    pub fn set_search(&mut self, text: &str) {
        self.search = text.to_string();
        self.refresh();
    }

    pub fn set_include_subfolders(&mut self, on: bool) {
        self.include_sub = on;
        self.refresh();
    }

    pub fn set_date_filter(&mut self, date: DateFilter) {
        self.date = date;
        self.refresh();
    }

    /// Takes `day` as today: a window left open over midnight narrows by the new day.
    pub fn follow_date(&mut self, day: NaiveDate) {
        if day != self.today {
            self.today = day;
            if self.date != DateFilter::Any {
                self.refresh();
            }
        }
    }

    pub fn set_rack_filter(&mut self, rack: RackFilter) {
        self.rack = rack;
        self.refresh();
    }

    /// How many files a search of the subfolders finds at most ([`MAX_FOUND`]; tests use less).
    pub fn set_search_limit(&mut self, limit: usize) {
        self.search_limit = limit;
        self.below = None;
        self.refresh();
    }

    /// The order of the list, and whether it is downward.
    pub fn sort(&self) -> (SortKey, bool) {
        (self.sort, self.descending)
    }

    /// A click on a heading: sorts by it, a second one the other way; kept in the settings.
    pub fn click_heading(&mut self, key: SortKey, settings: &mut Settings) {
        self.descending = if self.sort == key {
            !self.descending
        } else {
            key.starts_descending()
        };
        self.sort = key;
        settings.browser_sort = self.sort;
        settings.browser_sort_desc = self.descending;
        self.save_settings(settings);
        self.refresh();
    }

    /// Whether the list shows the search of the folder and those below it: asked for, with
    /// something to narrow by. A writing mode writes into the folder shown, so it has none.
    pub fn searching_below(&self) -> bool {
        self.include_sub && !self.mode.writes() && !self.query().is_empty()
    }

    /// How the search below stands.
    pub fn search_state(&self) -> SearchState {
        self.below
            .as_ref()
            .map(scan::Search::state)
            .unwrap_or_default()
    }

    /// The facts of the selected song, once read.
    pub fn facts(&self) -> Option<&Facts> {
        self.facts.as_ref()
    }

    /// One token for each thread the browser has running: gone when the thread is (tests).
    pub fn workers(&self) -> Vec<Weak<()>> {
        let search = self.below.as_ref().map(scan::Search::alive);
        let reader = self.reader.as_ref().map(facts::Reader::alive);
        search.into_iter().chain(reader).collect()
    }

    pub fn set_show_all(&mut self, all: bool) {
        self.show_all = all;
        self.reload();
    }

    /// The extensions the mode lists (lowercase).
    fn extensions(&self) -> Vec<&'static str> {
        match self.mode {
            Mode::OpenSong | Mode::SaveSong => vec!["rbs"],
            Mode::Export => vec![self.format.extension()],
            Mode::ChooseMod => vec!["rbm"],
            Mode::OpenRack | Mode::SaveRack => vec![crate::rack_file::EXTENSION],
            Mode::OpenAnswer => vec!["json", "txt"],
            Mode::SavePrompt => vec!["txt"],
        }
    }

    fn file_filter(&self) -> scan::FileFilter {
        scan::FileFilter {
            extensions: self.extensions(),
            show_all: self.show_all,
            ai_songs: self.mode == Mode::OpenSong,
        }
    }

    fn query(&self) -> query::Query {
        let rack = if self.song_mode() {
            self.rack
        } else {
            RackFilter::All
        };
        query::Query::new(&self.search, self.date, rack)
    }

    /// Starts or stops the search below as the choices ask, and makes the list anew; the
    /// selection stays on its file while that is listed.
    fn refresh(&mut self) {
        let keep = self.selected_path().map(Path::to_path_buf);
        self.refresh_keeping(keep);
    }

    fn refresh_keeping(&mut self, keep: Option<PathBuf>) {
        // `selected` and `view` belong to the old list: forget them before it changes
        self.selected = None;
        self.view.clear();
        if self.searching_below() {
            if self.below.is_none() {
                self.found.clear();
                self.below = Some(scan::Search::start(
                    self.dir.clone(),
                    self.file_filter(),
                    self.search_limit,
                ));
            }
        } else {
            self.below = None;
            self.found = Vec::new();
        }
        let from = if self.searching_below() {
            &self.found
        } else {
            &self.listing
        };
        self.view = query::view(from, &self.query(), self.sort, self.descending, self.today);
        self.selected = keep.and_then(|p| self.position(&p));
    }

    fn position(&self, path: &Path) -> Option<usize> {
        (0..self.view.len()).find(|&i| self.entry(i).path == path)
    }

    /// Lists `dir` and makes it the current folder; on an error the folder stays and the error
    /// is shown. The search text is emptied; the filters stay.
    pub fn go(&mut self, dir: PathBuf) {
        let dir = clean(dir);
        match self.read_entries(&dir) {
            Ok(entries) => {
                self.selected = None;
                self.view.clear();
                self.below = None;
                self.dir = dir;
                self.path_text = self.dir.display().to_string();
                self.listing = entries;
                self.search.clear();
                self.scroll = 0.0;
                self.error = None;
                self.confirm = None;
                self.refresh();
            }
            Err(e) => self.error = Some(e),
        }
    }

    /// Reads the folder again, for another set of extensions.
    fn reload(&mut self) {
        let keep = self.selected_path().map(Path::to_path_buf);
        self.selected = None;
        self.view.clear();
        self.below = None;
        match self.read_entries(&self.dir) {
            Ok(entries) => {
                self.listing = entries;
                self.error = None;
                self.confirm = None;
            }
            Err(e) => self.error = Some(e),
        }
        self.refresh_keeping(keep);
    }

    fn read_entries(&self, dir: &Path) -> Result<Vec<Entry>, String> {
        scan::list(dir, &self.file_filter())
            .map_err(|e| format!("{}: cannot open: {e}", dir.display()))
    }

    /// Goes to the folder of `path` and selects it.
    fn show_file(&mut self, path: &Path) {
        if let Some(dir) = path.parent() {
            self.go(dir.to_path_buf());
        }
        // the date and rack filters may hide it
        if self.position(path).is_none() {
            self.date = DateFilter::Any;
            self.rack = RackFilter::All;
            self.refresh();
        }
        if let Some(i) = self.position(path) {
            self.select(i);
        }
    }

    /// Goes to the parent folder, selecting the folder that was left.
    pub fn up(&mut self) {
        let Some(parent) = self.dir.parent().map(Path::to_path_buf) else {
            return;
        };
        let left = self
            .dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned());
        self.go(parent);
        self.selected = left.and_then(|n| self.names().iter().position(|e| *e == n));
        self.scroll_to_selected = true;
    }

    /// Moves the selection by `delta` rows (clamped); `None` selects the first or last.
    pub fn move_selection(&mut self, delta: isize) {
        if self.view.is_empty() {
            return;
        }
        let last = self.view.len() as isize - 1;
        let from = self
            .selected
            .map_or(if delta > 0 { -1 } else { last + 1 }, |i| i as isize);
        self.select((from + delta).clamp(0, last) as usize);
    }

    pub fn select(&mut self, i: usize) {
        self.selected = Some(i);
        self.scroll_to_selected = true;
        self.confirm = None;
        self.error = None;
        let e = self.entry(i).clone();
        if !e.dir && self.mode.writes() {
            self.name = e.name;
            if let Some(f) = ExportFormat::of_path(&e.path) {
                self.format = f;
            }
        }
    }

    /// Selects the first entry after the selection whose name starts with `prefix`
    /// (ignoring case and accents, as the search does).
    pub fn type_ahead(&mut self, prefix: &str) {
        let p = query::fold(prefix);
        let n = self.view.len();
        let start = self.selected.map_or(0, |i| i + 1);
        if let Some(i) = (0..n)
            .map(|k| (start + k) % n)
            .find(|&i| self.entry(i).folded.starts_with(&p))
        {
            self.select(i);
        }
    }

    /// Replaces the extension of the name with the one of `format` (the export format buttons).
    pub fn set_format(&mut self, format: ExportFormat) {
        self.format = format;
        if !self.name.is_empty() {
            let stem = Path::new(&self.name)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            self.name = format!("{stem}.{}", format.extension());
        }
        self.reload();
    }

    /// Enter on the path bar: a folder is entered, a file is chosen.
    pub fn go_to_text(&mut self, settings: &mut Settings) -> Poll {
        let text = self.path_text.trim();
        let p = expand_home(text);
        let p = if p.is_relative() { self.dir.join(p) } else { p };
        if p.is_dir() {
            self.go(p);
            Poll::Open
        } else if p.is_file() && !self.mode.writes() {
            self.finish(p, settings)
        } else if p.is_file() {
            self.error = Some(format!(
                "{text} is a file; type its name in the Name field, or enter a folder here."
            ));
            Poll::Open
        } else {
            self.error = Some(format!("{}: no such folder", text));
            Poll::Open
        }
    }

    /// Enter (or a double click) on the list: enters the selected folder, accepts the selected
    /// file or the typed name.
    pub fn activate(&mut self, settings: &mut Settings) -> Poll {
        if let Some(i) = self.selected
            && self.entry(i).dir
        {
            let p = self.entry(i).path.clone();
            self.go(p);
            return Poll::Open;
        }
        self.accept(settings)
    }

    /// Enter in the search box: enters the selected folder; a reading mode opens the selected
    /// file, or first selects the first one found. It never saves.
    fn enter_in_search(&mut self, settings: &mut Settings) -> Poll {
        match self.selected {
            Some(i) if self.entry(i).dir || !self.mode.writes() => self.activate(settings),
            None if !self.mode.writes() && !self.view.is_empty() => {
                self.select(0);
                Poll::Open
            }
            _ => Poll::Open,
        }
    }

    /// The path the dialog would choose now, or why it cannot.
    pub fn target(&self) -> Result<PathBuf, String> {
        if !self.mode.writes() {
            return match self.selected.map(|i| self.entry(i)) {
                Some(e) if !e.dir => Ok(e.path.clone()),
                _ => Err("Select a file first.".into()),
            };
        }
        let name = self.name.trim();
        if name.is_empty() {
            return Err("Type a file name.".into());
        }
        if let Some(c) = name
            .chars()
            .find(|c| c.is_control() || "/\\:*?\"<>|".contains(*c))
        {
            return Err(format!("The name cannot contain {c:?}."));
        }
        let ext = Path::new(name).extension().and_then(|e| e.to_str());
        let name = match self.mode {
            Mode::SaveSong => {
                if ext.is_some_and(|e| e.eq_ignore_ascii_case("rbs")) {
                    name.to_string()
                } else {
                    format!("{name}.rbs")
                }
            }
            Mode::SavePrompt => {
                if ext.is_some() {
                    name.to_string()
                } else {
                    format!("{name}.txt")
                }
            }
            Mode::SaveRack => {
                if ext.is_some_and(|e| e.eq_ignore_ascii_case(crate::rack_file::EXTENSION)) {
                    name.to_string()
                } else {
                    format!("{name}.{}", crate::rack_file::EXTENSION)
                }
            }
            _ => match (ext, ExportFormat::from_extension(ext)) {
                (_, Some(_)) => name.to_string(),
                (None, _) => format!("{name}.{}", self.format.extension()),
                (Some(_), None) => {
                    return Err("The extension must be .wav, .flac or .ogg.".into());
                }
            },
        };
        Ok(self.dir.join(name))
    }

    /// Validates the target and chooses it; an existing file of a writing mode first asks
    /// (see [`Browser::pending_overwrite`]).
    pub fn accept(&mut self, settings: &mut Settings) -> Poll {
        let path = match self.target() {
            Ok(p) => p,
            Err(e) => {
                self.error = Some(e);
                return Poll::Open;
            }
        };
        if self.mode.writes() {
            if path.is_dir() {
                self.error = Some(format!("{} is a folder.", path.display()));
                return Poll::Open;
            }
            if !self.dir.is_dir() {
                self.error = Some(format!(
                    "{}: the folder does not exist.",
                    self.dir.display()
                ));
                return Poll::Open;
            }
            if std::fs::metadata(&self.dir).is_ok_and(|m| m.permissions().readonly()) {
                self.error = Some(format!("{}: the folder is read-only.", self.dir.display()));
                return Poll::Open;
            }
            if path.exists() {
                self.error = None;
                self.confirm = Some(path);
                return Poll::Open;
            }
        }
        self.finish(path, settings)
    }

    /// Yes to the overwrite question.
    pub fn confirm_overwrite(&mut self, settings: &mut Settings) -> Poll {
        match self.confirm.take() {
            Some(p) => self.finish(p, settings),
            None => Poll::Open,
        }
    }

    /// No to the overwrite question.
    pub fn decline_overwrite(&mut self) {
        self.confirm = None;
    }

    fn finish(&mut self, path: PathBuf, settings: &mut Settings) -> Poll {
        if self.mode == Mode::ChooseMod {
            match ModStatus::of(&path) {
                ModStatus::Ready => {}
                ModStatus::NeedsRecrypt => {
                    self.error = Some(format!(
                        "{}: not recrypted. Run `orb mod recrypt --rb20ful RB20FUL.DAT FILE \
                         -o OUT.rbm` once and choose OUT.rbm.",
                        path.display()
                    ));
                    return Poll::Open;
                }
                ModStatus::Invalid(e) => {
                    self.error = Some(format!("{}: {e}", path.display()));
                    return Poll::Open;
                }
            }
        } else if !self.mode.writes() && !path.is_file() {
            self.error = Some(format!("{}: no such file.", path.display()));
            return Poll::Open;
        }
        if let Some(dir) = path.parent() {
            settings.note_recent(dir);
            let last = match self.mode {
                Mode::ChooseMod => &mut settings.last_mod_dir,
                _ => &mut settings.last_song_dir,
            };
            *last = Some(dir.to_path_buf());
            if let Err(e) = settings.save() {
                // The choice stands; the failed note does not block it, the app shows it.
                self.failures.push(e);
            }
        }
        Poll::Chosen(path)
    }

    fn mod_status(&mut self, path: &Path) -> ModStatus {
        self.mods
            .entry(path.to_path_buf())
            .or_insert_with(|| ModStatus::of(path))
            .clone()
    }

    /// Takes what the search below has found since the last frame.
    fn receive_found(&mut self) {
        let keep = self.selected_path().map(Path::to_path_buf);
        if let Some(search) = &mut self.below
            && search.take(&mut self.found)
        {
            self.refresh_keeping(keep);
        }
    }

    /// Asks for the facts of the selected song when the selection changed, and takes them once
    /// they are read.
    fn read_facts(&mut self) {
        let wanted = self
            .selected
            .filter(|_| self.song_mode())
            .map(|i| self.entry(i))
            .filter(|e| {
                !e.dir
                    && (crate::menu::is_ai_song(&e.path)
                        || e.path
                            .extension()
                            .is_some_and(|x| x.eq_ignore_ascii_case("rbs")))
            })
            .map(|e| e.path.clone());
        if wanted != self.facts_for {
            self.facts = None;
            if let Some(path) = &wanted {
                if self.reader.is_none() {
                    self.reader = facts::Reader::start(self.modules_dir.clone());
                }
                if let Some(r) = &mut self.reader {
                    r.request(path.clone());
                }
            }
            self.facts_for = wanted;
        }
        if let Some(f) = self.reader.as_mut().and_then(facts::Reader::take)
            && self.facts_for.is_some()
        {
            self.facts = Some(f);
        }
    }

    /// Draws the dialog over the app and handles its input for one frame.
    pub fn show(&mut self, ctx: &Context, settings: &mut Settings) -> Poll {
        let name_id = Id::unique("orb_browser_name");
        let path_id = Id::unique("orb_browser_path");
        let search_id = Id::unique("orb_browser_search");
        let mut poll = Poll::Open;
        let screen = ctx.content_rect();
        let max_w = (screen.width() - 24.0).max(288.0);
        // the content's width: the wooden sides are outside it
        let width = settings.browser_width.unwrap_or(WIDTH).clamp(288.0, max_w);
        let sides = Sides::beside(width, screen.width());
        // a margin around the dialog, given up where the window is small
        let max_h = if screen.height() >= 400.0 {
            screen.height() - 42.0
        } else {
            screen.height() - 4.0
        };
        let wanted_h = settings.browser_height.unwrap_or(LIST_H);
        let fact_rows: usize = match screen.height() {
            h if h >= 500.0 => 4,
            h if h >= 420.0 => 3,
            h if h >= 330.0 => 2,
            _ => 1,
        };
        // until a frame has measured it: a close guess, so the first frames do not jump
        let chrome_h = self.chrome_h.unwrap_or_else(|| {
            let facts = if self.song_mode() {
                fact_rows as f32 * 15.0 + 3.0
            } else {
                0.0
            };
            let name = if self.mode.writes() { 23.0 } else { 0.0 };
            111.0 + facts + name
        });
        let list_h = wanted_h.min(max_h - chrome_h - view::HEAD_H).max(40.0);

        self.hits.clear();
        self.follow_date(query::local_day(SystemTime::now()).0);
        if self.date != DateFilter::Any {
            ctx.request_repaint_after(DATE_REPAINT);
        }
        self.receive_found();
        // Keys first, so the widgets do not take them.
        let path_focus = ctx.memory(|m| m.has_focus(path_id));
        let name_focus = ctx.memory(|m| m.has_focus(name_id));
        let search_focus = ctx.memory(|m| m.has_focus(search_id));
        let typing = path_focus || name_focus || search_focus;
        let key = |k: Key, m: Modifiers| ctx.input_mut(|i| i.consume_key(m, k));
        if self.confirm.is_some() {
            // The safe answer is the default: Enter, Esc and N go back, only Y replaces. The
            // typed letters must not reach the Name field behind the question.
            let yes = key(Key::Y, Modifiers::NONE);
            let no = key(Key::Enter, Modifiers::NONE)
                || key(Key::Escape, Modifiers::NONE)
                || key(Key::N, Modifiers::NONE);
            ctx.input_mut(|i| i.events.retain(|e| !matches!(e, Event::Text(_))));
            if yes {
                poll = self.confirm_overwrite(settings);
            } else if no {
                self.decline_overwrite();
            }
        } else {
            // with a filter's list open, Esc closes that list
            if !egui::Popup::is_any_open(ctx) && key(Key::Escape, Modifiers::NONE) {
                if self.search.is_empty() {
                    return Poll::Cancelled;
                }
                self.set_search("");
            }
            if key(Key::ArrowDown, Modifiers::NONE) {
                self.move_selection(1);
            }
            if key(Key::ArrowUp, Modifiers::NONE) {
                self.move_selection(-1);
            }
            let page = (self.view_h / ROW_H).max(2.0) as isize - 1;
            if key(Key::PageDown, Modifiers::NONE) {
                self.move_selection(page);
            }
            if key(Key::PageUp, Modifiers::NONE) {
                self.move_selection(-page);
            }
            if !typing && key(Key::Home, Modifiers::NONE) && !self.view.is_empty() {
                self.select(0);
            }
            if !typing && key(Key::End, Modifiers::NONE) && !self.view.is_empty() {
                self.select(self.view.len() - 1);
            }
            if key(Key::ArrowUp, Modifiers::ALT)
                || (!typing && key(Key::Backspace, Modifiers::NONE))
            {
                self.up();
            }
            if ctx.input_mut(|i| i.consume_shortcut(&shortcuts::EDIT_PATH)) {
                ctx.memory_mut(|m| m.request_focus(path_id));
            }
            if ctx.input_mut(|i| i.consume_shortcut(&shortcuts::FIND)) {
                ctx.memory_mut(|m| m.request_focus(search_id));
            }
            for (sc, by) in [
                (shortcuts::SORT_NAME, SortKey::Name),
                (shortcuts::SORT_DATE, SortKey::Date),
                (shortcuts::SORT_SIZE, SortKey::Size),
            ] {
                if ctx.input_mut(|i| i.consume_shortcut(&sc)) {
                    self.click_heading(by, settings);
                }
            }
            if key(Key::Enter, Modifiers::NONE) {
                poll = if path_focus {
                    self.go_to_text(settings)
                } else if name_focus {
                    self.accept(settings)
                } else if search_focus {
                    self.enter_in_search(settings)
                } else {
                    self.activate(settings)
                };
            }
            if !typing {
                let typed: String = ctx.input(|i| {
                    i.events
                        .iter()
                        .filter_map(|e| match e {
                            Event::Text(t) => Some(t.as_str()),
                            _ => None,
                        })
                        .collect()
                });
                if !typed.trim().is_empty() {
                    self.type_ahead(typed.trim());
                }
            }
        }
        if poll != Poll::Open {
            return poll;
        }

        let frame = Frame::new()
            .fill(SLATE_DARK)
            .stroke(Stroke::new(LINE, SLATE_LINE))
            .inner_margin(Margin {
                left: sides.margin as i8,
                right: sides.margin as i8,
                top: PAD as i8,
                bottom: PAD as i8,
            })
            .corner_radius(3.0);
        let modal = Modal::new(Id::unique("orb_browser"))
            .frame(frame)
            .backdrop_color(Color32::from_black_alpha(170));
        let first = std::mem::take(&mut self.first_frame);
        let resp = modal.show(ctx, |ui| {
            let ((), cheeks) = wood::cheeks_sized(ui, sides.wood, sides.gap, |ui| {
                ui.set_width(width);
                style(ui);
                ui.label(
                    RichText::new(self.mode.title())
                        .color(INK)
                        .strong()
                        .size(15.0),
                );
                self.path_row(ui, path_id);
                self.filter_row(ui, search_id, width);
                ui.horizontal_top(|ui| {
                    let table_h = view::HEAD_H + list_h;
                    if width >= view::SIDE_FROM && self.sidebar(ui, settings, table_h) {
                        poll = self.activate(settings);
                    }
                    ui.vertical(|ui| {
                        if self.table(ui, list_h, settings) {
                            poll = self.activate(settings);
                        }
                    });
                });
                self.search_line(ui);
                // after the input of this frame, so a new selection is asked for at once
                self.read_facts();
                if self.song_mode() {
                    self.facts_lines(ui, fact_rows);
                }
                if self.mode.writes() {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Name").color(INK_DIM));
                        let w = ui.available_width()
                            - if self.mode == Mode::Export {
                                150.0
                            } else {
                                0.0
                            };
                        ui.add(
                            TextEdit::singleline(&mut self.name)
                                .id(name_id)
                                .desired_width(w.max(60.0)),
                        );
                        if self.mode == Mode::Export {
                            for f in ExportFormat::ALL {
                                let on = self.format == f;
                                if ui.selectable_label(on, f.extension()).clicked() && !on {
                                    self.set_format(f);
                                }
                            }
                        }
                    });
                    if first {
                        ui.memory_mut(|m| m.request_focus(name_id));
                    }
                    if self.format == ExportFormat::Wav
                        && let Some(current) = self.wav_quality
                    {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new("WAV (Master Rack)").color(INK_DIM));
                            for q in WavQuality::ALL {
                                if ui.selectable_label(current == q, q.label()).clicked() {
                                    self.wav_quality = Some(q);
                                }
                            }
                        });
                    }
                }
                self.status_and_buttons(ui, settings, &mut poll, (width, list_h));
            });
            let [left, right] = cheeks;
            self.hits.push(("wood:left".into(), left));
            self.hits.push(("wood:right".into(), right));
        });
        let dialog = resp.response.rect;
        self.hits.push(("dialog".into(), dialog));
        // what the next frame has left for the list
        let chrome = dialog.height() - list_h - view::HEAD_H;
        if (chrome - chrome_h).abs() > 0.5 {
            ctx.request_repaint();
        }
        self.chrome_h = Some(chrome);
        let reading = (self.searching_below() && !self.search_state().done)
            || (self.facts_for.is_some() && self.facts.is_none() && self.reader.is_some());
        if reading {
            ctx.request_repaint_after(READING_REPAINT);
        }
        if resp.should_close() && self.confirm.is_none() && poll == Poll::Open {
            return Poll::Cancelled;
        }
        poll
    }

    fn path_row(&mut self, ui: &mut Ui, path_id: Id) {
        ui.horizontal(|ui| {
            if ui
                .add_enabled(self.dir.parent().is_some(), egui::Button::new("Up"))
                .on_hover_text("Parent folder (Backspace, Alt+Up)")
                .clicked()
            {
                self.up();
            }
            let r = ui.add(
                TextEdit::singleline(&mut self.path_text)
                    .id(path_id)
                    .desired_width(f32::INFINITY),
            );
            let tip = format!(
                "{} edits the path; Enter goes there",
                shortcuts::text(ui.ctx(), &shortcuts::EDIT_PATH)
            );
            r.on_hover_text(tip);
        });
    }

    fn save_settings(&mut self, settings: &Settings) {
        if let Err(e) = settings.save() {
            self.failures.push(e);
        }
    }

    /// The errors of the settings writes since the last call. The inline error line stays for
    /// what is wrong with the dialog's input ("not a folder", "no such file", read-only).
    pub fn take_failures(&mut self) -> Vec<String> {
        std::mem::take(&mut self.failures)
    }

    fn status_and_buttons(
        &mut self,
        ui: &mut Ui,
        settings: &mut Settings,
        poll: &mut Poll,
        size: (f32, f32),
    ) {
        if let Some(path) = self.confirm.clone() {
            ui.add_space(2.0);
            ui.colored_label(
                AMBER,
                format!(
                    "{} already exists. Replace it?",
                    path.file_name()
                        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
                ),
            );
            ui.horizontal(|ui| {
                let replace = ui.button("Replace  (Y)");
                self.hits.push(("button:Replace".into(), replace.rect));
                if replace.clicked() {
                    *poll = self.confirm_overwrite(settings);
                }
                let back = ui.button("Back  (Enter, Esc, N)");
                self.hits.push(("button:Back".into(), back.rect));
                if back.clicked() {
                    self.decline_overwrite();
                }
            });
            return;
        }
        if let Some(e) = &self.error {
            ui.add_space(2.0);
            ui.colored_label(RED, e.as_str());
        }
        ui.horizontal(|ui| {
            let mut all = self.show_all;
            if ui.checkbox(&mut all, "All files").changed() {
                self.set_show_all(all);
            }
            let exts = self
                .extensions()
                .iter()
                .map(|e| format!("*.{e}"))
                .collect::<Vec<_>>();
            ui.label(RichText::new(exts.join(" ")).color(INK_DIM).small());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.grip(ui, settings, size);
                let b = ui.button(self.mode.button());
                self.hits.push(("button:accept".into(), b.rect));
                if b.clicked() {
                    *poll = self.activate(settings);
                }
                let b = ui.button("Cancel");
                self.hits.push(("button:Cancel".into(), b.rect));
                if b.clicked() {
                    *poll = Poll::Cancelled;
                }
            });
        });
    }
}

fn style(ui: &mut Ui) {
    let v = ui.visuals_mut();
    v.override_text_color = Some(INK);
    v.selection.bg_fill = SLATE_LINE;
    v.extreme_bg_color = BG;
    v.widgets.inactive.weak_bg_fill = SLATE;
    v.widgets.hovered.weak_bg_fill = SLATE_LINE;
    v.widgets.active.weak_bg_fill = ORANGE;
}

/// `/a/b/../c` without the dots, so the path bar stays short (no link resolution).
fn clean(p: PathBuf) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            std::path::Component::ParentDir => {
                if !out.pop() {
                    out.push(c);
                }
            }
            std::path::Component::CurDir => {}
            _ => out.push(c),
        }
    }
    if out.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        out
    }
}

fn expand_home(s: &str) -> PathBuf {
    if let (Some(rest), Some(h)) = (s.strip_prefix('~'), settings::home_dir())
        && (rest.is_empty() || rest.starts_with(['/', '\\']))
    {
        return h.join(rest.trim_start_matches(['/', '\\']));
    }
    PathBuf::from(s)
}

fn human_size(n: u64) -> String {
    if n < 10_000 {
        format!("{n} B")
    } else if n < 10_000_000 {
        format!("{:.0} kB", n as f64 / 1000.0)
    } else {
        format!("{:.1} MB", n as f64 / 1e6)
    }
}
