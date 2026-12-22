//! ORB-TKR: a tracker-style editor of the open song, in its own window with the wood cheeks.
//!
//! The song stays an RBS song: the tracker shows and edits the same data the panel and the other
//! editors do, and Save writes it through [`crate::document::compose`] as always. Its rows are
//! sixteenth steps (48 ticks), its columns:
//!
//! - per pattern section (the two TB-303s, the TR-808 and the TR-909) a `PAT` column with the
//!   pattern that plays (song view: the controller 1 events of the device's track, the pattern
//!   automation; pattern view: the section's selected pattern);
//! - a TB-303's `NOTE` column (note, accent, slide), a drum machine's one channel per instrument
//!   (the accent row first, as the pattern stores it);
//! - in song view, one track per controller of each device's RBS track (the automation): an event
//!   shows on the row it falls in.
//!
//! A drum channel without a hit in the patterns the view plays and an automation track without
//! an event after tick 0 (one at tick 0 is the song's starting value) are narrowed to a strip with
//! their name only (Compact); the cursor on one, or a click on its name, opens it.
//!
//! An edit of a step changes the pattern that row plays, wherever the song plays it, as in the
//! original; an automation value replaces the events of its controller in that row's 48 ticks.
//!
//! The position strip reuses the panel's own controls through the app ([`StripPart`], task-224):
//! the song position, the loop start and the loop length displays with their arrows, and the
//! Loop lever with its LED (no caption), so a change in either window is the same change.
//!
//! The toolbar's ZOOM (task-223; Ctrl + mouse wheel too; the setting `tracker_zoom`) sizes the
//! position strip and the grid from 0.75x to 1.5x in the Master Rack's steps
//! ([`crate::zoom`]): each is laid out at 1x in a layer egui scales, with its text laid out
//! again at the size on the screen; the toolbar stays at 1x, as the rack's top bar does.

use std::collections::{HashMap, HashSet};
use std::f32::consts::FRAC_PI_2;

use eframe::egui::{
    self, Align, Align2, Color32, Context, FontId, Id, Key, Rect, RichText, Sense, Stroke,
    StrokeKind, Ui, pos2, vec2,
};
use orb_engine::seq::Event as TrackEvent;
use orb_engine::song::Device;

use crate::app::App;
use crate::behavior::{self, Mods};
use crate::link::ROW_DEVICES;
use crate::model::{BAR, Event, Step303};
use crate::palette::{AMBER, INK, INK_DIM};
use crate::tb303_editor::{pitch_name, step_to_pitch};
use crate::tracker_vu::{self, VuMode, VuState};
use crate::zoom::{ZOOM_MAX, ZOOM_MIN, clamp_zoom, zoom_step};

/// The ticks of a row: a sixteenth.
pub const STEP_TICKS: i32 = BAR / 16;
/// The last bar a song can have.
const MAX_BARS: i32 = 999;
/// The bars shown after the last event of a song (room to write on).
const EXTRA_BARS: i32 = 8;

const ROW_H: f32 = 16.0;
const GROUP_H: f32 = 18.0;
const HEAD_H: f32 = 104.0;
const ROWNUM_W: f32 = 62.0;
const COLLAPSED_W: f32 = 14.0;
const DRUM_W: f32 = 22.0;
const GROUP_GAP: f32 = 6.0;
const FONT: f32 = 12.0;
/// The size of the transport buttons, times the panel's (32 x 25 each).
const TRANSPORT_SCALE: f32 = 1.2;

const BG: Color32 = Color32::from_rgb(0x10, 0x12, 0x16);
const BG_BEAT: Color32 = Color32::from_rgb(0x17, 0x1a, 0x20);
const BG_BAR: Color32 = Color32::from_rgb(0x21, 0x25, 0x2d);
const HEAD_BG: Color32 = Color32::from_rgb(0x1a, 0x1d, 0x23);
const LINE: Color32 = Color32::from_rgb(0x2c, 0x35, 0x42);
const DIM: Color32 = Color32::from_rgb(0x44, 0x4c, 0x58);
const CURSOR: Color32 = Color32::from_rgb(0x35, 0x5c, 0x96);
const CURSOR_ROW: Color32 = Color32::from_rgba_premultiplied(0x20, 0x30, 0x48, 0x60);
const PLAY_ROW: Color32 = Color32::from_rgba_premultiplied(0x50, 0x38, 0x00, 0x50);
const ACCENT: Color32 = Color32::from_rgb(0xe8, 0x43, 0x4b);
/// A group head's pattern LED, lit (the section is on) and dark.
const LED_ON: Color32 = Color32::from_rgb(0x3c, 0xe8, 0x4a);
const LED_OFF: Color32 = Color32::from_rgb(0x1b, 0x36, 0x1f);
const SLIDE: Color32 = Color32::from_rgb(0x4c, 0xa8, 0xe8);
const HIT: Color32 = Color32::from_rgb(0xd8, 0x72, 0x35);
const FLAM: Color32 = Color32::from_rgb(0x42, 0xb5, 0x78);
const VALUE: Color32 = Color32::from_rgb(0x6c, 0xd8, 0xc8);
const VU_GREEN: Color32 = Color32::from_rgb(0x3c, 0xd8, 0x4a);
const VU_YELLOW: Color32 = Color32::from_rgb(0xf0, 0xe0, 0x30);
const VU_ORANGE: Color32 = Color32::from_rgb(0xf5, 0x8c, 0x1e);
const VU_RED: Color32 = Color32::from_rgb(0xf0, 0x30, 0x2a);
const VU_OFF: Color32 = Color32::from_rgb(0x22, 0x26, 0x2c);
/// The panel's seven-segment display: its face, a lit and an unlit segment (orb-ui-art).
const LCD_FACE: Color32 = Color32::from_rgb(0x1c, 0x05, 0x05);
const LCD_LIT: Color32 = Color32::from_rgb(0xff, 0x55, 0x45);
const LCD_UNLIT: Color32 = Color32::from_rgb(0x4a, 0x0f, 0x0c);

const NAMES_808: [&str; 12] = [
    "AC", "BD", "SD", "LT", "MT", "HT", "RS", "CP", "CB", "CY", "OH", "CH",
];
const NAMES_909: [&str; 12] = [
    "AC", "BD", "SD", "LT", "MT", "HT", "RS", "CP", "CH", "OH", "CR", "RD",
];

/// What the rows are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TrackerView {
    /// The whole song: a row is a sixteenth of the song, each section shows the pattern that
    /// plays in its bar, and the automation tracks are shown.
    #[default]
    Song,
    /// The selected pattern of each section: 16 rows.
    Pattern,
}

impl TrackerView {
    /// The view of the transport's mode: the tracker's Song and Pattern buttons are the panel's
    /// MODE switch.
    pub fn of_mode(song_mode: bool) -> Self {
        if song_mode {
            TrackerView::Song
        } else {
            TrackerView::Pattern
        }
    }
}

/// A column of the tracker.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ColKey {
    /// The pattern of section `r` (0..=3).
    Pat(usize),
    /// The notes of TB-303 `s` (0 or 1).
    Synth(usize),
    /// Instrument `i` (0..=11) of the drum section `r` (2 or 3).
    Drum(usize, usize),
    /// Controller `ctrl` of the RBS track `track` (0..=8).
    Auto(usize, u8),
}

impl ColKey {
    /// The fields the cursor steps through in the column.
    fn subs(self) -> u8 {
        match self {
            ColKey::Synth(_) => 3,
            _ => 1,
        }
    }

    fn collapsible(self) -> bool {
        matches!(self, ColKey::Drum(..) | ColKey::Auto(..))
    }
}

/// The state of the ORB-TKR window.
#[derive(Clone, Debug)]
pub struct Tracker {
    pub open: bool,
    pub view: TrackerView,
    /// The cursor: the row, the column and the field in it.
    pub row: i32,
    pub col: ColKey,
    pub sub: u8,
    /// The octave of the lower keyboard row (0..=2): its Z is C1, C2 or C3.
    pub octave: u8,
    /// The rows the cursor moves down after an entry.
    pub edit_step: u8,
    /// Song view: keep the playing row in sight.
    pub follow: bool,
    /// Song view: the bars of a page (4, 8 or 16); `None` shows the whole song (All). The page
    /// shown is the one of the cursor, or of the song position while it plays and is followed.
    pub page_bars: Option<i32>,
    /// Play the note or the drum that is entered.
    pub audition: bool,
    /// Narrow the drum channels and automation tracks that hold nothing.
    pub compact: bool,
    /// Leave out the drum channels and automation tracks that hold nothing (the cursor's column
    /// stays), and a device left with no column.
    pub hide_unused: bool,
    /// VU meters in the heads, as in the classic trackers: a segmented bar for the TB-303s'
    /// notes, the drum machines' PAT and the automation tracks, one LED for a drum channel.
    pub vu: bool,
    /// The meters' ballistics, PEAK or AVG (the toolbar's switch; the setting
    /// `tracker_vu_mode`).
    pub vu_mode: VuMode,
    /// What the meters show now: the levels and the holds ([`VuState`]).
    vu_state: VuState,
    /// The window fills the app's window (under the menu bar).
    pub maximized: bool,
    /// As maximized, with the app's window in full screen; Esc leaves it.
    pub fullscreen: bool,
    /// Columns opened by a click on their name although they hold nothing.
    pub pinned: HashSet<ColKey>,
    /// The grid has the keyboard: the panel's keys are off.
    pub has_keys: bool,
    /// The zoom of the position strip and the grid, [`ZOOM_MIN`] to [`ZOOM_MAX`] (the toolbar's
    /// ZOOM; the setting `tracker_zoom`).
    pub zoom: f32,
    /// Ctrl + mouse wheel over the window: the log of the zoom asked for and not yet stepped.
    wheel: f32,
    /// The grid's zoom and scroll offset as last drawn: a new zoom scales the offset, so the
    /// same rows stay in sight.
    scrolled: Option<(f32, egui::Vec2)>,
    /// The digits typed into an automation cell: (column, row, value).
    typed: Option<(ColKey, i32, u16)>,
    /// The pattern letter typed in a PAT column: (row, bank 0..=3).
    letter: Option<(i32, u8)>,
    scroll_to_cursor: bool,
    followed_row: Option<i32>,
    serial: u32,
}

impl Default for Tracker {
    fn default() -> Self {
        Self {
            open: false,
            view: TrackerView::Song,
            row: 0,
            col: ColKey::Synth(0),
            sub: 0,
            octave: 1,
            edit_step: 1,
            follow: true,
            page_bars: None,
            audition: true,
            compact: true,
            hide_unused: false,
            vu: false,
            vu_mode: VuMode::Peak,
            vu_state: VuState::default(),
            maximized: false,
            fullscreen: false,
            pinned: HashSet::new(),
            has_keys: false,
            zoom: 1.0,
            wheel: 0.0,
            scrolled: None,
            typed: None,
            letter: None,
            scroll_to_cursor: false,
            followed_row: None,
            serial: 0,
        }
    }
}

impl Tracker {
    /// Whether the panel's keyboard must stay quiet: the grid takes the keys.
    pub fn wants_keys(&self) -> bool {
        self.open && self.has_keys
    }

    fn grid_id(&self) -> Id {
        Id::unique(("orb_tkr_grid", self.serial))
    }

    /// Shows `view`; a change starts at the top, and the pattern view has no automation column.
    fn set_view(&mut self, view: TrackerView) {
        if self.view == view {
            return;
        }
        self.view = view;
        self.row = 0;
        self.typed = None;
        if view == TrackerView::Pattern && matches!(self.col, ColKey::Auto(..)) {
            self.col = ColKey::Synth(0);
            self.sub = 0;
        }
    }

    /// Song view with pages: the rows of a page.
    fn page_rows(&self, sheet: &Sheet) -> Option<i32> {
        self.page_bars.filter(|_| sheet.song).map(|bars| bars * 16)
    }
}

/// The rows `lo..hi` the grid shows: every row without pages, else the page of the song
/// position while it plays and is followed, or the page of the cursor.
fn page_range(t: &Tracker, sheet: &Sheet) -> (i32, i32) {
    let Some(n) = t.page_rows(sheet) else {
        return (0, sheet.rows);
    };
    let at = sheet
        .play_row
        .filter(|_| t.follow && sheet.playing)
        .unwrap_or(t.row)
        .clamp(0, sheet.rows - 1);
    let lo = at / n * n;
    (lo, (lo + n).min(sheet.rows))
}

/// An edit the grid asks for, applied by the app after the window is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Edit {
    SynthNote {
        synth: usize,
        pattern: usize,
        step: usize,
        pitch: u8,
    },
    SynthFlag {
        synth: usize,
        pattern: usize,
        step: usize,
        flag: Flag,
        on: bool,
    },
    Drum {
        row: usize,
        pattern: u8,
        step: usize,
        inst: usize,
        value: u8,
    },
    Auto {
        track: usize,
        ctrl: u8,
        tick: i32,
        value: Option<u8>,
    },
    /// Song view: the pattern of `bar` (1-based) of section `row` (1..=32, `None`: clear).
    PatBar {
        row: usize,
        bar: i32,
        pattern: Option<u8>,
    },
    /// Pattern view: select pattern `pattern` (0..=31) of section `row`.
    PatView { row: usize, pattern: u8 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Flag {
    Accent,
    Slide,
    Rest,
}

/// What the grid shows, taken from the panel and the link once a frame.
struct Sheet {
    song: bool,
    rows: i32,
    playing: bool,
    /// Song view: the row of the song position.
    play_row: Option<i32>,
    /// Pattern view: the playing step of each section.
    play_steps: [Option<usize>; 4],
    /// The VU meters (any view, while playing): the playing step of each section, the mixer
    /// channel meters (the engine's bytes 0..=127, 0 for a channel that is [`Sheet::silent`])
    /// and the song position.
    vu_steps: [Option<usize>; 4],
    meters: [u8; 4],
    /// The machines that make no sound: switched off, or their mixer channel muted or at
    /// level 0. Nothing of them lights (task-225).
    silent: [bool; 4],
    /// The lit segments (0..=10) of each channel and the segment of its hold mark (0: none),
    /// from [`VuState`] ([`Sheet::apply_vu`]).
    levels: [u8; 4],
    holds: [u8; 4],
    play_tick: Option<i32>,
    view_pats: [u8; 4],
    init_pat: [u8; 4],
    pat_changes: [Vec<(i32, u8)>; 4],
    init_on: [bool; 4],
    on_changes: [Vec<(i32, bool)>; 4],
    /// Whether each pattern section is on now (the panel's switch, which follows the song's
    /// automation while it plays): the green LED of its head.
    live_on: [bool; 4],
    synth: [Vec<[Step303; 16]>; 2],
    lens: [[u8; 32]; 4],
    /// The pattern arrays of the 808 and the 909, 194 bytes a pattern.
    drums: [Vec<u8>; 2],
    /// The automation events by (track, controller), sorted by tick.
    auto: HashMap<(usize, u8), Vec<TrackEvent>>,
}

impl Sheet {
    fn tick(row: i32) -> i32 {
        row * STEP_TICKS
    }

    fn step(&self, row: i32) -> usize {
        row.rem_euclid(16) as usize
    }

    /// The pattern (0..=31) section `r` plays at `row`.
    fn pattern(&self, r: usize, row: i32) -> u8 {
        if !self.song {
            return self.view_pats[r];
        }
        value_at(&self.pat_changes[r], Self::tick(row)).unwrap_or(self.init_pat[r])
    }

    /// Whether section `r` is on at `row`.
    fn on(&self, r: usize, row: i32) -> bool {
        if !self.song {
            return true;
        }
        value_at(&self.on_changes[r], Self::tick(row)).unwrap_or(self.init_on[r])
    }

    /// Whether `bar` (0-based) of section `r` has a pattern event.
    fn pat_event_in_bar(&self, r: usize, bar: i32) -> bool {
        let (a, b) = (bar * BAR, (bar + 1) * BAR);
        self.pat_changes[r]
            .iter()
            .any(|&(t, _)| (a..b).contains(&t))
    }

    fn drum(&self, r: usize, pattern: u8, step: usize, inst: usize) -> u8 {
        let at = pattern as usize * 194 + 2 + 12 * step + inst;
        self.drums[r - 2].get(at).copied().unwrap_or(0)
    }

    /// The patterns the view plays of section `r`.
    fn patterns_in_view(&self, r: usize) -> Vec<u8> {
        if !self.song {
            return vec![self.view_pats[r]];
        }
        let mut v: Vec<u8> = self.pat_changes[r].iter().map(|&(_, p)| p).collect();
        v.push(self.init_pat[r]);
        v.sort_unstable();
        v.dedup();
        v
    }

    fn drum_used(&self, r: usize, inst: usize) -> bool {
        self.patterns_in_view(r)
            .into_iter()
            .any(|p| (0..16).any(|s| self.drum(r, p, s, inst) != 0))
    }

    /// The level 0..=10 of a column's VU bar: the mixer channel's meter for the TB-303s' notes
    /// and the drum machines' PAT, the controller's value at the song position for an
    /// automation track; `None`: no bar (the TB-303s' PAT and the drum channels, which have LEDs).
    fn vu_level(&self, key: ColKey) -> Option<u8> {
        match key {
            ColKey::Synth(r) => Some(self.levels[r]),
            ColKey::Pat(r) if r >= 2 => Some(self.levels[r]),
            ColKey::Pat(_) | ColKey::Drum(..) => None,
            ColKey::Auto(track, ctrl) => {
                let Some(tick) = self.play_tick else {
                    return Some(0);
                };
                let value = self.auto.get(&(track, ctrl)).and_then(|events| {
                    events
                        .iter()
                        .take_while(|e| e.tick <= tick)
                        .last()
                        .map(|e| e.value)
                });
                let max = value_max(track, ctrl).max(1) as u32;
                Some(value.map_or(0, |v| ((v as u32 * 10).div_ceil(max)).min(10) as u8))
            }
        }
    }

    /// The hold mark's segment (1..=10) of a column's bar, 0 for none (an automation track and
    /// the drum LEDs have no hold).
    fn vu_hold(&self, key: ColKey) -> u8 {
        match key {
            ColKey::Synth(r) => self.holds[r],
            ColKey::Pat(r) if r >= 2 => self.holds[r],
            _ => 0,
        }
    }

    /// Advances the channels' meters to `now` ([`VuState::update`]) and takes the levels and
    /// the holds. A silent machine's bytes count as 0 and its state is cleared.
    fn apply_vu(&mut self, state: &mut VuState, mode: VuMode, now: f64) {
        let bytes = std::array::from_fn(|r| if self.silent[r] { 0 } else { self.meters[r] });
        state.update(now, mode, bytes, self.silent, self.playing);
        self.levels = state.levels();
        self.holds = state.holds();
    }

    /// The level 0..=10 of a drum channel's LED: the machine's meter (at least the first green)
    /// while the playing step of the playing pattern hits the instrument, else 0. A machine
    /// that is off or silent never lights (the step still runs while it is off).
    fn drum_led(&self, r: usize, inst: usize) -> u8 {
        if self.silent[r] {
            return 0;
        }
        let Some(step) = self.vu_steps[r] else {
            return 0;
        };
        let pattern = self
            .play_row
            .filter(|_| self.song)
            .map_or(self.view_pats[r], |row| self.pattern(r, row));
        if self.drum(r, pattern, step, inst) == 0 {
            return 0;
        }
        self.levels[r].max(1)
    }

    /// The first event of an automation track in `row` and how many there are.
    fn auto_at(&self, track: usize, ctrl: u8, row: i32) -> (Option<u8>, usize) {
        let Some(events) = self.auto.get(&(track, ctrl)) else {
            return (None, 0);
        };
        let (a, b) = (Self::tick(row), Self::tick(row) + STEP_TICKS);
        let i = events.partition_point(|e| e.tick < a);
        let n = events[i..].iter().take_while(|e| e.tick < b).count();
        (events.get(i).filter(|_| n > 0).map(|e| e.value), n)
    }
}

/// The value of the last change at or before `tick`.
fn value_at<T: Copy>(changes: &[(i32, T)], tick: i32) -> Option<T> {
    let i = changes.partition_point(|&(t, _)| t <= tick);
    i.checked_sub(1).map(|i| changes[i].1)
}

/// A column as drawn.
struct Col {
    key: ColKey,
    group: usize,
    x: f32,
    w: f32,
    collapsed: bool,
}

/// A group of columns: a device.
struct Group {
    name: &'static str,
    /// The pattern section (0..4) of a TB-303, TR-808 or TR-909 group: its head has the LED.
    row: Option<usize>,
    color: Color32,
    x0: f32,
    x1: f32,
    first: usize,
}

/// The TB-303 note of the lower keyboard rows, as in the classic trackers: Z S X D C V G B H N J M
/// (and the comma, the next C) from the octave's C, Q 2 W 3 E R 5 T 6 Y 7 U I an octave up.
pub fn piano_key(k: Key) -> Option<u8> {
    Some(match k {
        Key::Z => 0,
        Key::S => 1,
        Key::X => 2,
        Key::D => 3,
        Key::C => 4,
        Key::V => 5,
        Key::G => 6,
        Key::B => 7,
        Key::H => 8,
        Key::N => 9,
        Key::J => 10,
        Key::M => 11,
        Key::Comma | Key::Q => 12,
        Key::Num2 => 13,
        Key::W => 14,
        Key::Num3 => 15,
        Key::E => 16,
        Key::R => 17,
        Key::Num5 => 18,
        Key::T => 19,
        Key::Num6 => 20,
        Key::Y => 21,
        Key::Num7 => 22,
        Key::U => 23,
        Key::I => 24,
        _ => return None,
    })
}

/// A pitch (0..=36) as a tracker writes it: three characters, `C-2`, `C#2`.
pub fn note_text(pitch: u8) -> String {
    let name = pitch_name(pitch);
    if name.len() == 2 {
        format!("{}-{}", &name[..1], &name[1..])
    } else {
        name.to_string()
    }
}

/// The short name of controller `ctrl` of track `track`, for a column's head.
pub fn short_name(track: usize, ctrl: u8) -> String {
    let raw = rbs::controller_name(track, ctrl).unwrap_or_else(|| format!("cc{ctrl}"));
    let raw = raw
        .replace("tb303_1", "303I")
        .replace("tb303_2", "303II")
        .replace("tr808", "808")
        .replace("tr909", "909")
        .replace("_id", "");
    raw.split('_')
        .map(|w| match w {
            "enabled" => "ON".to_string(),
            "level" => "LVL".into(),
            "decay" => "DEC".into(),
            "resonance" => "RES".into(),
            "frequency" => "FREQ".into(),
            "threshold" => "THR".into(),
            "tuning" | "tune" => "TUNE".into(),
            "selector" => "SEL".into(),
            "closed" => "CL".into(),
            "open" => "OP".into(),
            "hihat" => "HH".into(),
            "cymbal" => "CYM".into(),
            "accent" => "ACC".into(),
            "delay" => "DLY".into(),
            "send" => "SND".into(),
            "waveform" => "WAVE".into(),
            "feedback" => "FDBK".into(),
            "amount" => "AMT".into(),
            "attack" => "ATK".into(),
            "snappy" => "SNAP".into(),
            "interval" => "INT".into(),
            "cutoff" => "CUT".into(),
            other => other.to_uppercase(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The largest value of controller `ctrl` of track `track`.
pub fn value_max(track: usize, ctrl: u8) -> u8 {
    let name = rbs::controller_name(track, ctrl).unwrap_or_default();
    if name == "enabled"
        || name == "waveform"
        || name == "mode"
        || name.ends_with("_selector")
        || name.ends_with("_dist")
    {
        1
    } else if name == "comp_id" {
        5
    } else if name == "pcf_id" {
        4
    } else if track == Device::Delay.id() as usize && name == "steps" {
        32
    } else if track == Device::Pcf.id() as usize && name == "wave" {
        54
    } else {
        127
    }
}

/// The controllers of a track the tracker lists: those RBS names, then any other with events.
/// The pattern sections' controller 1 (the pattern) is their PAT column.
fn track_ctrls(track: usize, auto: &HashMap<(usize, u8), Vec<TrackEvent>>) -> Vec<u8> {
    let mut v: Vec<u8> = (0..64u8)
        .filter(|&c| rbs::controller_name(track, c).is_some())
        .chain(auto.keys().filter(|&&(t, _)| t == track).map(|&(_, c)| c))
        .filter(|&c| !(is_row_track(track) && c == 1))
        .collect();
    v.sort_unstable();
    v.dedup();
    v
}

fn is_row_track(track: usize) -> bool {
    (1..=4).contains(&track)
}

fn group_color(track: usize) -> Color32 {
    match track {
        1 => Color32::from_rgb(0x5c, 0x7c, 0xa8),
        2 => Color32::from_rgb(0x84, 0x64, 0xb0),
        3 => Color32::from_rgb(0xc8, 0x6a, 0x2c),
        4 => Color32::from_rgb(0x4c, 0x90, 0x7c),
        0 => Color32::from_rgb(0x70, 0x74, 0x7a),
        _ => Color32::from_rgb(0x9a, 0x84, 0x4a),
    }
}

/// Lays the columns out from the left, after the row numbers.
fn layout(sheet: &Sheet, t: &Tracker, cw: f32) -> (Vec<Col>, Vec<Group>, f32) {
    let mut cols = Vec::new();
    let mut groups = Vec::new();
    let mut x = ROWNUM_W + 4.0;
    let mut tracks: Vec<usize> = vec![1, 2, 3, 4];
    if sheet.song {
        tracks.extend([0, 5, 6, 7, 8]);
    }
    for track in tracks {
        let mut keys = Vec::new();
        if is_row_track(track) {
            let r = track - 1;
            keys.push(ColKey::Pat(r));
            if r < 2 {
                keys.push(ColKey::Synth(r));
            } else {
                keys.extend((0..12).map(|i| ColKey::Drum(r, i)));
            }
        }
        if sheet.song {
            keys.extend(
                track_ctrls(track, &sheet.auto)
                    .into_iter()
                    .map(|c| ColKey::Auto(track, c)),
            );
        }
        let first = cols.len();
        let x0 = x;
        for key in keys {
            let used = match key {
                ColKey::Drum(r, i) => sheet.drum_used(r, i),
                // an event at tick 0 is the song's starting value, not automation
                ColKey::Auto(tr, c) => sheet
                    .auto
                    .get(&(tr, c))
                    .is_some_and(|events| events.iter().any(|e| e.tick > 0)),
                _ => true,
            };
            if t.hide_unused && key.collapsible() && !used && t.col != key {
                continue;
            }
            let collapsed =
                t.compact && key.collapsible() && !used && !t.pinned.contains(&key) && t.col != key;
            let w = if collapsed {
                COLLAPSED_W
            } else {
                match key {
                    ColKey::Pat(_) => cw * 3.0 + 10.0,
                    ColKey::Synth(_) => cw * 6.0 + 12.0,
                    ColKey::Drum(..) => DRUM_W,
                    ColKey::Auto(..) => cw * 3.0 + 12.0,
                }
            };
            cols.push(Col {
                key,
                group: groups.len(),
                x,
                w,
                collapsed,
            });
            x += w;
        }
        if cols.len() == first {
            continue;
        }
        groups.push(Group {
            name: Device::from_id(track as u8).map_or("?", |d| d.name()),
            row: is_row_track(track).then(|| track - 1),
            color: group_color(track),
            x0,
            x1: x,
            first,
        });
        x += GROUP_GAP;
    }
    (cols, groups, x)
}

/// The id of ORB-TKR's window: the maximized and full-screen one is another window to egui.
pub(crate) fn window_id(serial: u32, max: bool) -> Id {
    Id::unique(("orb_tkr", serial, max))
}

impl App {
    /// Opens ORB-TKR (the View follows the transport: song mode shows the song).
    pub(crate) fn open_tracker(&mut self) {
        if !self.tracker.open {
            self.tracker.serial += 1;
            self.tracker.view = TrackerView::of_mode(self.panel.transport.song_mode);
        }
        self.tracker.open = true;
    }

    /// What the grid shows.
    fn tracker_sheet(&self, view: TrackerView) -> Option<Sheet> {
        let link = self.link.as_ref()?;
        let song = view == TrackerView::Song;
        let tracks = link.loaded_tracks();
        let saved = link.song_mode_blocks();
        let mut auto: HashMap<(usize, u8), Vec<TrackEvent>> = HashMap::new();
        let mut last_tick = 0;
        for (track, events) in tracks.iter().enumerate() {
            for e in events {
                last_tick = last_tick.max(e.tick);
                if is_row_track(track) && e.ctrl == 1 {
                    continue;
                }
                auto.entry((track, e.ctrl)).or_default().push(*e);
            }
        }
        for events in auto.values_mut() {
            events.sort_by_key(|e| e.tick);
        }
        let t = &self.panel.transport;
        let bars = (last_tick / BAR + 1)
            .max(t.loop_end / BAR)
            .max(t.position / BAR + 1)
            .max(self.tracker.row / 16 + 2)
            + EXTRA_BARS;
        let bars = bars.clamp(1, MAX_BARS);
        let changes = |r: usize, ctrl: u8| -> Vec<(i32, u8)> {
            let mut v: Vec<(i32, u8)> = tracks[ROW_DEVICES[r].id() as usize]
                .iter()
                .filter(|e| e.ctrl == ctrl && e.tick >= 0)
                .map(|e| (e.tick, e.value))
                .collect();
            v.sort_by_key(|&(tick, _)| tick);
            v
        };
        let pats = link.patterns();
        let playing = t.playing;
        let vu_steps = [
            self.panel.playing_step303[0],
            self.panel.playing_step303[1],
            self.panel.playing_step808,
            self.panel.playing_step909,
        ];
        Some(Sheet {
            song,
            rows: if song { bars * 16 } else { 16 },
            playing,
            play_row: (song && t.song_mode).then_some(t.position / STEP_TICKS),
            play_steps: if playing && !song {
                vu_steps
            } else {
                [None; 4]
            },
            vu_steps: if playing { vu_steps } else { [None; 4] },
            meters: self.panel.channel_bytes,
            silent: std::array::from_fn(|r| {
                !self.panel.rows[r].enabled || !self.panel.channel_audible[r]
            }),
            levels: [0; 4],
            holds: [0; 4],
            play_tick: playing.then_some(t.position),
            view_pats: std::array::from_fn(|r| self.panel.rows[r].pattern.min(31)),
            init_pat: std::array::from_fn(|r| {
                saved
                    .and_then(|b| b.param(ROW_DEVICES[r], 1))
                    .unwrap_or(self.panel.rows[r].pattern)
                    .min(31)
            }),
            pat_changes: std::array::from_fn(|r| {
                changes(r, 1)
                    .into_iter()
                    .map(|(tick, v)| (tick, v.min(31)))
                    .collect()
            }),
            init_on: std::array::from_fn(|r| {
                saved
                    .and_then(|b| b.param(ROW_DEVICES[r], 0))
                    .map_or(self.panel.rows[r].enabled, |v| v != 0)
            }),
            on_changes: std::array::from_fn(|r| {
                changes(r, 0)
                    .into_iter()
                    .map(|(tick, v)| (tick, v != 0))
                    .collect()
            }),
            live_on: std::array::from_fn(|r| self.panel.rows[r].enabled),
            synth: [
                self.panel.synth[0].patterns.clone(),
                self.panel.synth[1].patterns.clone(),
            ],
            lens: std::array::from_fn(|r| self.panel.rows[r].len),
            drums: [pats[2].clone(), pats[3].clone()],
            auto,
        })
    }

    /// Draws the ORB-TKR window and applies its edits.
    pub(crate) fn tracker_ui(&mut self, ctx: &Context) {
        if !self.tracker.open {
            self.tracker.has_keys = false;
            return;
        }
        let mut t = std::mem::take(&mut self.tracker);
        // the view is the transport's mode (the panel's MODE switch, the keys, the menu)
        t.set_view(TrackerView::of_mode(self.panel.transport.song_mode));
        let Some(mut sheet) = self.tracker_sheet(t.view) else {
            self.tracker = t;
            return;
        };
        sheet.apply_vu(&mut t.vu_state, t.vu_mode, ctx.input(|i| i.time));
        let mut edits = Vec::new();
        let mut open = true;
        let serial = t.serial;
        let was_fullscreen = t.fullscreen;
        if t.fullscreen && crate::escape::take(ctx, window_id(t.serial, true)) {
            t.fullscreen = false;
        }
        let max = t.maximized || t.fullscreen;
        // the maximized window is another window to egui, so the normal one keeps its place
        let window = egui::Window::new("ORB-TKR")
            .id(window_id(t.serial, max))
            .open(&mut open)
            .collapsible(!max);
        let window = if max {
            let mut area = ctx.content_rect();
            area.min.y += crate::menu::MENU_H;
            window.fixed_rect(area)
        } else {
            window
                .default_pos(ctx.content_rect().center() - vec2(560.0, 330.0))
                .default_size(vec2(1120.0, 660.0))
                .min_size(vec2(640.0, 360.0))
                .resizable(true)
        };
        t.zoom = clamp_zoom(t.zoom);
        let shown = window.show(ctx, |ui| {
            crate::wood::cheeks(ui, |ui| {
                toolbar(ui, &mut t, &sheet);
                let readout = Readout::of(&self.panel.transport);
                // both draw through the app, one after the other
                let app = std::cell::RefCell::new(&mut *self);
                // the strip and the grid at the zoom (task-223); the toolbar stays at 1x
                zoomed_strip(ui, t.zoom, serial, |ui| {
                    position_strip(
                        ui,
                        &mut t,
                        readout,
                        |ui, part| strip_part(&mut app.borrow_mut(), ui, ("orb_tkr", serial), part),
                        |ui| {
                            app.borrow_mut().transport_buttons(
                                ui,
                                ("orb_tkr", serial),
                                TRANSPORT_SCALE,
                            )
                        },
                    );
                });
                grid(ui, &mut t, &sheet, &mut edits);
            })
        });
        if let Some(shown) = shown {
            let r = shown.response.rect;
            // a press outside the window takes the keyboard back to the panel
            let outside = ctx.input(|i| {
                i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !r.contains(p))
            });
            if outside {
                ctx.memory_mut(|m| m.surrender_focus(t.grid_id()));
                t.has_keys = false;
            }
            // Ctrl + mouse wheel over the window steps the zoom
            let over = ctx.input(|i| i.pointer.hover_pos()).is_some_and(|p| {
                r.contains(p) && ctx.layer_id_at(p) == Some(shown.response.layer_id)
            });
            if over {
                wheel_zoom(&mut t, ctx.input(|i| i.zoom_delta()));
            } else {
                t.wheel = 0.0;
            }
        }
        if !open {
            t.open = false;
            t.has_keys = false;
            t.fullscreen = false;
        }
        if t.fullscreen != was_fullscreen {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(t.fullscreen));
        }
        // a Song or Pattern button pressed: the transport's mode follows, as the panel's MODE
        let song_mode = t.view == TrackerView::Song;
        if song_mode != self.panel.transport.song_mode {
            self.panel.set_switch("transport.mode", u8::from(song_mode));
        }
        let audition = t.audition;
        self.tracker = t;
        for e in edits {
            self.tracker_edit(e, audition);
        }
    }

    fn tracker_edit(&mut self, e: Edit, audition: bool) {
        match e {
            Edit::SynthNote {
                synth,
                pattern,
                step,
                pitch,
            } => {
                let s = self.panel.synth[synth].patterns[pattern][step];
                self.set_tb303_step(synth, pattern, step, pitch, s.slide, s.accent, false);
                if audition {
                    let s = self.panel.synth[synth].patterns[pattern][step];
                    self.preview_tb303_note(synth, s);
                }
            }
            Edit::SynthFlag {
                synth,
                pattern,
                step,
                flag,
                on,
            } => match flag {
                Flag::Accent => self.set_tb303_step_accent(synth, pattern, step, on),
                Flag::Slide => self.set_tb303_step_slide(synth, pattern, step, on),
                Flag::Rest => {
                    self.set_tb303_step_rest(synth, pattern, step, on);
                    if on {
                        self.set_tb303_step_accent(synth, pattern, step, false);
                        self.set_tb303_step_slide(synth, pattern, step, false);
                    }
                }
            },
            Edit::Drum {
                row,
                pattern,
                step,
                inst,
                value,
            } => {
                let Some(link) = &mut self.link else {
                    return;
                };
                let Some(mut bytes) = link.pattern_bytes(row, pattern) else {
                    return;
                };
                let at = |i: usize| 2 + 12 * step + i;
                if bytes[at(inst)] == value {
                    return;
                }
                bytes[at(inst)] = value;
                // the 909's hi-hats share a voice: one closes the other (as the step strips do)
                if row == 3 && value != 0 && matches!(inst, 8 | 9) {
                    bytes[at(17 - inst)] = 0;
                }
                link.set_pattern(row, pattern, &bytes);
                if audition && value != 0 && inst != 0 {
                    link.preview_drum(&self.panel, row, inst);
                }
                self.doc.modified = true;
            }
            Edit::Auto {
                track,
                ctrl,
                tick,
                value,
            } => {
                let Some(link) = &mut self.link else {
                    return;
                };
                link.delete_track_events(track, tick, tick + STEP_TICKS, Some(ctrl));
                if let Some(value) = value {
                    link.insert_track_events(track, vec![TrackEvent { tick, ctrl, value }]);
                }
                self.doc.modified = true;
            }
            Edit::PatBar { row, bar, pattern } => {
                if !self.panel.transport.song_mode {
                    self.status =
                        Some("ORB-TKR: the song's patterns are edited in song mode".into());
                    return;
                }
                self.set_pattern_automation_bar(row, bar, pattern);
            }
            Edit::PatView { row, pattern } => {
                if self.panel.transport.song_mode {
                    self.status = Some(
                        "ORB-TKR: in song mode the song chooses the patterns (Song view)".into(),
                    );
                    return;
                }
                self.panel.rows[row].pattern = pattern;
                self.panel.emit(Event::Pattern { row, pattern });
            }
        }
    }
}

// ---- the zoom (task-223) ----------------------------------------------------------------------

/// How much Ctrl + mouse wheel steps the zoom by one step: the log of egui's zoom delta (one
/// notch of a wheel is 0.2: 40 points at its 1/200 per point), so a notch is a step.
const WHEEL_STEP: f32 = 0.15;

/// Ctrl + mouse wheel over the window: egui's `zoom_delta` of the frame, gathered until it makes
/// a step of the ZOOM.
fn wheel_zoom(t: &mut Tracker, delta: f32) {
    if !(delta.is_finite() && delta > 0.0) || delta == 1.0 {
        return;
    }
    t.wheel += delta.ln();
    if t.wheel.abs() >= WHEEL_STEP {
        t.zoom = zoom_step(t.zoom, t.wheel.signum());
        t.wheel = 0.0;
    }
}

/// A child of `ui` laid out at its 1x size `size` in the layer `id`, above `ui`'s, that egui
/// scales by `zoom` with its corner at `at` (on a physical pixel): its graphics and the
/// pointer alike, as the Master Rack zooms (task-209). The parts' textures in it are rasterized
/// at their size on the screen (`app::layer_pixels_per_point`); [`sharp_text`] lays its text
/// out again at that size. Gives the child and the layer's transform to the window.
fn zoomed_child(
    ui: &mut Ui,
    id: Id,
    at: egui::Pos2,
    size: egui::Vec2,
    zoom: f32,
) -> (Ui, egui::emath::TSTransform) {
    let layer = egui::LayerId::new(ui.layer_id().order, id);
    ui.ctx().set_sublayer(ui.layer_id(), layer);
    let origin = egui::emath::GuiRounding::round_to_pixels(at, ui.pixels_per_point());
    let to_window = egui::emath::TSTransform::new(origin.to_vec2(), zoom);
    ui.ctx().set_transform_layer(layer, to_window);
    let mut inner = ui.new_child(
        egui::UiBuilder::new()
            .layer_id(layer)
            .max_rect(Rect::from_min_size(pos2(0.0, 0.0), size)),
    );
    inner.set_clip_rect(to_window.inverse() * ui.clip_rect());
    (inner, to_window)
}

/// The text of the zoomed layer `ui` laid out again at its size on the screen (glyphs one atlas
/// texel per physical pixel); nothing to do at 1x.
fn sharp_text(ui: &Ui, zoom: f32) {
    if (zoom - 1.0).abs() > 1e-3 {
        crate::zoom::sharp_text(ui.ctx(), ui.layer_id(), zoom);
    }
}

/// The position strip at `zoom`: `add` lays it out at its 1x size, in the width `ui` has
/// divided by the zoom, in a zoomed layer ([`zoomed_child`]); `ui` gives it its height at the
/// zoom (as last drawn: a change of it draws the frame again).
fn zoomed_strip(ui: &mut Ui, zoom: f32, serial: u32, add: impl FnOnce(&mut Ui)) {
    let id = Id::unique(("orb_tkr_strip_zoom", serial));
    let height: f32 = ui.data(|d| d.get_temp(id)).unwrap_or(0.0);
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, height * zoom), Sense::hover());
    let size = vec2(width / zoom, f32::INFINITY);
    let (mut inner, _) = zoomed_child(ui, id, rect.min, size, zoom);
    add(&mut inner);
    sharp_text(&inner, zoom);
    let drawn = inner.min_rect().height();
    if (drawn - height).abs() > 0.01 {
        ui.data_mut(|d| d.insert_temp(id, drawn));
        ui.ctx()
            .request_discard("ORB-TKR: the zoomed strip's height");
    }
}

/// The toolbar's ZOOM, as the Master Rack's top bar has it: −, the zoom (a click: 1x) and +.
fn zoom_control(ui: &mut Ui, t: &mut Tracker) {
    ui.label(RichText::new("ZOOM").size(10.0).color(INK_DIM));
    // buttons, not a slider: a slider's value field would take the focus on Tab
    let out = egui::Button::new(RichText::new("−").size(13.0)).min_size(vec2(24.0, 20.0));
    if ui
        .add_enabled(t.zoom > ZOOM_MIN + 1e-3, out)
        .on_hover_text("Zoom out (Ctrl + mouse wheel)")
        .clicked()
    {
        t.zoom = zoom_step(t.zoom, -1.0);
    }
    let value = RichText::new(format!("{:.2}x", t.zoom))
        .size(11.0)
        .color(INK);
    if ui
        .add(egui::Label::new(value).sense(Sense::click()))
        .on_hover_text("The size of the displays and the grid, 0.75x to 1.5x (click: 1x)")
        .clicked()
    {
        t.zoom = 1.0;
    }
    let zin = egui::Button::new(RichText::new("+").size(13.0)).min_size(vec2(24.0, 20.0));
    if ui
        .add_enabled(t.zoom < ZOOM_MAX - 1e-3, zin)
        .on_hover_text("Zoom in (Ctrl + mouse wheel)")
        .clicked()
    {
        t.zoom = zoom_step(t.zoom, 1.0);
    }
}

// ---- the window's parts ---------------------------------------------------------------------

/// The toolbar: the view, the entry settings and the options, the song view's pages and the
/// cursor's place.
fn toolbar(ui: &mut Ui, t: &mut Tracker, sheet: &Sheet) {
    ui.add_space(4.0);
    // wrapped: a narrow window takes the rest to a second line rather than cutting it off
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new("ORB-TKR")
                .monospace()
                .strong()
                .size(18.0)
                .color(AMBER),
        );
        ui.separator();
        // the panel's MODE switch: pressing one sets the transport's mode, and the view follows
        for (view, name, tip) in [
            (
                TrackerView::Song,
                "Song mode",
                "Song mode (the panel's MODE): the whole song, its patterns and automation",
            ),
            (
                TrackerView::Pattern,
                "Pattern mode",
                "Pattern mode (the panel's MODE): the selected pattern of each section",
            ),
        ] {
            let on = t.view == view;
            let (led, _) = ui.allocate_exact_size(vec2(9.0, 9.0), Sense::hover());
            mode_led(ui.painter(), led, on);
            if ui.selectable_label(on, name).on_hover_text(tip).clicked() {
                t.set_view(view);
            }
        }
        ui.separator();
        ui.label(RichText::new("Octave").color(INK_DIM));
        if ui.small_button("-").clicked() {
            t.octave = t.octave.saturating_sub(1);
        }
        ui.label(
            RichText::new(note_text(t.octave * 12))
                .monospace()
                .color(INK),
        );
        if ui.small_button("+").clicked() {
            t.octave = (t.octave + 1).min(2);
        }
        ui.separator();
        ui.label(RichText::new("Step").color(INK_DIM));
        ui.add(egui::DragValue::new(&mut t.edit_step).range(0..=16));
        ui.separator();
        ui.checkbox(&mut t.follow, "Follow");
        ui.checkbox(&mut t.audition, "Audition");
        ui.checkbox(&mut t.compact, "Compact");
        ui.checkbox(&mut t.hide_unused, "Hide unused")
            .on_hover_text("Hide the drum channels and automation tracks that hold nothing");
        ui.checkbox(&mut t.vu, "VU").on_hover_text(concat!(
            "VU meters per channel on a dB scale (-36 to 0 dB, red at the clip); ",
            "a drum channel's LED lights on its hits"
        ));
        ui.add_enabled_ui(t.vu, |ui| {
            ui.selectable_value(&mut t.vu_mode, VuMode::Peak, "PEAK")
                .on_hover_text("Rises at once, falls at 20 dB per second; the mark holds 1 s");
            ui.selectable_value(&mut t.vu_mode, VuMode::Avg, "AVG")
                .on_hover_text(
                    "A 300 ms average of the channel's meter (not a true RMS); the mark holds 1 s",
                );
        });
        ui.separator();
        ui.label(RichText::new("⌨ Keys").color(INK_DIM))
            .on_hover_text(
                "Notes: Z..M and Q..I   ·   [ ] octave   ·   . or Del clears\n\
             Space toggles   ·   0..9 values   ·   A..D + 1..8 patterns\n\
             + / - steps   ·   Tab next device",
            );
        ui.separator();
        zoom_control(ui, t);
    });
    if sheet.song {
        page_bar(ui, t, sheet);
    }
    ui.add_space(2.0);
}

// ---- the position strip: displays in the panel's seven-segment digits -----------------------

/// The transport's state the position strip shows (read only: nothing here writes the song).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Readout {
    tick: i32,
    /// BPM * 1000.
    tempo: i32,
    /// Song mode: the song position and the time are lit; in pattern mode they are off.
    song_mode: bool,
}

impl Readout {
    fn of(t: &crate::model::Transport) -> Self {
        Self {
            song_mode: t.song_mode,
            tick: t.position,
            tempo: t.tempo,
        }
    }

    /// The position and the time as the displays show them, and whether they are dim: in pattern
    /// mode there is no song position, so the digits are blank (same widths) and the displays
    /// draw only unlit segments.
    fn shown(&self) -> (String, String, bool) {
        let (pos, time) = (self.position(), self.time());
        if self.song_mode {
            return (pos, time, false);
        }
        let blank = |s: String| s.replace(|c: char| c.is_ascii_digit(), " ");
        (blank(pos), blank(time), true)
    }

    /// The position as bar.beat.sixteenth.tick, each counted from 1 (a beat is four
    /// sixteenths, a sixteenth 48 ticks), the bar right-aligned in three cells.
    fn position(&self) -> String {
        let tick = self.tick.max(0);
        let bar = tick / BAR + 1;
        let beat = tick % BAR / (4 * STEP_TICKS) + 1;
        let sixteenth = tick % (4 * STEP_TICKS) / STEP_TICKS + 1;
        let t = tick % STEP_TICKS + 1;
        format!("{bar:>3}.{beat}.{sixteenth}.{t:>2}")
    }

    /// The time from the song's start at the tempo: h:mm:ss:mmm. A bar is four beats of 192
    /// ticks; ReBirth has one tempo for the whole song, so the time is the tick over its rate.
    fn time(&self) -> String {
        let ms = self.ms();
        format!(
            "{}:{:02}:{:02}:{:03}",
            ms / 3_600_000,
            ms / 60_000 % 60,
            ms / 1000 % 60,
            ms % 1000
        )
    }

    /// The milliseconds from the start: tick * 60 000 ms / (192 ticks * BPM).
    fn ms(&self) -> i64 {
        let tempo = self.tempo.max(1) as i64;
        self.tick.max(0) as i64 * 312_500 / tempo
    }

    /// The tempo in whole BPM, rounded: the readout shows no decimals.
    fn tempo(&self) -> String {
        let t = self.tempo.max(0);
        format!("{:>3}", (t + 500) / 1000)
    }
}

/// The width of a display cell for `c`: a digit or a blank is the panel's 9 x 16 cell, a
/// separator a narrow one.
fn lcd_cell_w(c: char) -> f32 {
    if c == '.' || c == ':' { 4.0 } else { 9.0 }
}

/// The size of a display line: its cells and a margin of 3 around them.
fn lcd_size(s: &str) -> egui::Vec2 {
    vec2(s.chars().map(lcd_cell_w).sum::<f32>() + 6.0, 22.0)
}

/// The dark frame and face of a display (the panel's `display_frame`).
fn lcd_face(p: &egui::Painter, r: Rect) {
    p.rect_filled(r.expand(0.8), 0.8, Color32::from_rgb(0x0a, 0x0a, 0x0a));
    p.rect_filled(r, 0.4, LCD_FACE);
}

/// One line of a display at `at` (its cells' top left): digits and blanks in the panel's
/// seven-segment parts, `.` and `:` as lit dots; `dim` draws the dots unlit. A blank cell
/// (`seg_blank`) already is the part's unlit face (the disabled display, which the panel's
/// SONG POS shows at full tint), so a dim line is blanks at full tint and unlit dots.
fn lcd_line(ui: &Ui, at: egui::Pos2, s: &str, dim: bool) {
    let tint = Color32::WHITE;
    let lit = if dim { LCD_UNLIT } else { LCD_LIT };
    let mut x = at.x;
    for c in s.chars() {
        let w = lcd_cell_w(c);
        let cell = Rect::from_min_size(pos2(x, at.y), vec2(w, 16.0));
        match c {
            '0'..='9' | ' ' => {
                let name = if c == ' ' {
                    "seg_blank".to_string()
                } else {
                    format!("seg_{c}")
                };
                crate::app::paint_part_tinted(ui, &name, cell, tint);
            }
            '.' => {
                let dot =
                    Rect::from_center_size(pos2(cell.center().x, at.y + 14.0), vec2(1.8, 1.8));
                ui.painter().rect_filled(dot, 0.0, lit);
            }
            ':' => {
                for y in [5.5, 11.5] {
                    let dot =
                        Rect::from_center_size(pos2(cell.center().x, at.y + y), vec2(1.8, 1.8));
                    ui.painter().rect_filled(dot, 0.0, lit);
                }
            }
            _ => {}
        }
        x += w;
    }
}

/// A display of one or more lines under a small caption, as a box of the strip.
fn lcd_box(ui: &mut Ui, caption: &str, lines: &[(&str, bool)], tip: &str) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        ui.label(RichText::new(caption).size(9.0).color(INK_DIM));
        let w = lines.iter().map(|(s, _)| lcd_size(s).x).fold(0.0, f32::max);
        let h = 6.0 + 17.0 * lines.len() as f32 - 1.0;
        let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
        lcd_face(ui.painter(), rect);
        for (i, (s, dim)) in lines.iter().enumerate() {
            // right-aligned, as a display's digits are
            let x = rect.max.x - 3.0 - (lcd_size(s).x - 6.0);
            lcd_line(ui, pos2(x, rect.min.y + 3.0 + 17.0 * i as f32), s, *dim);
        }
        resp.on_hover_text(tip);
    });
}

/// ReBirth's small square LED in `r`: lit or dark.
fn mode_led(p: &egui::Painter, r: Rect, on: bool) {
    let led = Rect::from_center_size(r.center(), vec2(7.0, 7.0));
    p.rect_filled(led.expand(1.0), 1.0, Color32::from_rgb(0x0c, 0x0e, 0x0c));
    p.rect_filled(led, 0.5, if on { LED_ON } else { LED_OFF });
    if on {
        let glint = Rect::from_min_size(led.min + vec2(1.0, 1.0), vec2(2.5, 2.0));
        p.rect_filled(glint, 0.0, Color32::from_rgb(0xc8, 0xff, 0xc0));
    }
}

/// A one-line display of two readouts side by side, `gap` apart, under a small caption.
fn lcd_box_pair(ui: &mut Ui, caption: &str, (a, b): (&str, &str), dim: bool, gap: f32, tip: &str) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        ui.label(RichText::new(caption).size(9.0).color(INK_DIM));
        let (wa, wb) = (lcd_size(a).x - 6.0, lcd_size(b).x - 6.0);
        let (rect, resp) = ui.allocate_exact_size(vec2(wa + gap + wb + 6.0, 22.0), Sense::hover());
        lcd_face(ui.painter(), rect);
        let y = rect.min.y + 3.0;
        lcd_line(ui, pos2(rect.min.x + 3.0, y), a, dim);
        lcd_line(ui, pos2(rect.min.x + 3.0 + wa + gap, y), b, dim);
        resp.on_hover_text(tip);
    });
}

/// The panel's own controls the position strip shows, drawn by the app (`panel` of
/// [`position_strip`]): the same widgets, behavior, repeat and limits as the panel's.
#[derive(Clone, Copy, Debug, PartialEq)]
enum StripPart {
    /// The song position display and its arrows; lit in song mode only.
    SongPos(bool),
    /// The loop start display and its arrows.
    LoopStart,
    /// The loop length display and its arrows.
    LoopLength,
    /// The Loop lever with its LED.
    LoopSwitch,
}

/// Draws a [`StripPart`] with the app's panel controls, for the window `id`.
fn strip_part(
    app: &mut App,
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    p: StripPart,
) {
    match p {
        StripPart::SongPos(lit) => app.transport_bar_control_lit(ui, id, lit),
        StripPart::LoopStart => app.transport_loop_control(ui, id, false),
        StripPart::LoopLength => app.transport_loop_control(ui, id, true),
        StripPart::LoopSwitch => app.transport_loop_switch(ui, id),
    }
}

/// The strip under the toolbar: the panel's song position display with its arrows (`panel`),
/// then read-only displays: the position to the tick beside the time and the tempo, then the
/// panel's Loop start and Loop length displays with their arrows and its Loop lever (`panel`);
/// at the right end the transport's four buttons side by side as on the panel (`transport`) and
/// the window's size. When the room right of the displays is less than that right end needs (a
/// narrow window, or a high zoom), the right end goes to a line of its own under them.
fn position_strip(
    ui: &mut Ui,
    t: &mut Tracker,
    r: Readout,
    mut panel: impl FnMut(&mut Ui, StripPart),
    transport: impl FnOnce(&mut Ui),
) {
    // the right end's width, as last drawn
    let right_id = ui.make_persistent_id("orb_tkr_strip_right");
    let right_w: f32 = ui.data(|d| d.get_temp(right_id)).unwrap_or(0.0);
    let mut transport = Some(transport);
    fn right_end(ui: &mut Ui, t: &mut Tracker, id: Id, transport: Option<impl FnOnce(&mut Ui)>) {
        let Some(transport) = transport else {
            return;
        };
        let layout = egui::Layout::right_to_left(Align::Center);
        let w = ui
            .with_layout(layout, |ui| strip_right_end(ui, t, transport))
            .inner;
        ui.data_mut(|d| d.insert_temp(id, w));
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(RichText::new("SONG POS").size(9.0).color(INK_DIM));
            // lit in song mode only; the box is drawn either way, so the layout stays
            panel(ui, StripPart::SongPos(r.song_mode));
        });
        let (pos, time, dim) = r.shown();
        // one line: the position, then the time a little apart (no second row)
        lcd_box_pair(
            ui,
            "BAR . BEAT . 16TH . TICK  /  TIME",
            (&pos, &time),
            dim,
            14.0,
            "The song position to the tick, and the time from the song's start at the tempo \
             (h:mm:ss:ms)",
        );
        lcd_box(ui, "TEMPO", &[(&r.tempo(), false)], "Beats per minute");
        // the panel's Loop start and Loop length displays with their arrows, then its Loop
        // lever with the LED (no caption: the panel has none)
        ui.vertical(|ui| {
            // level with the other displays, which have a caption above
            ui.add_space(11.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                panel(ui, StripPart::LoopStart);
                panel(ui, StripPart::LoopLength);
                panel(ui, StripPart::LoopSwitch);
            });
        });
        let room = ui.available_width();
        if room >= right_w {
            right_end(ui, t, right_id, transport.take());
            // it grew past the room (the window narrowed, or the first frame): this frame is
            // drawn again with the right end on its own line, not shown overlapping
            let drawn: f32 = ui.data(|d| d.get_temp(right_id)).unwrap_or(0.0);
            if drawn > room + 0.5 {
                ui.ctx()
                    .request_discard("ORB-TKR: the strip's right end wraps");
            }
        }
    });
    // too narrow: the right end on a line of its own, still at the right
    if transport.is_some() {
        ui.horizontal(|ui| right_end(ui, t, right_id, transport.take()));
    }
    ui.add_space(3.0);
}

/// The position strip's right end, laid right to left: the transport's buttons, Full screen
/// and Maximize. Returns its width.
fn strip_right_end(ui: &mut Ui, t: &mut Tracker, transport: impl FnOnce(&mut Ui)) -> f32 {
    let right = ui.cursor().max.x;
    ui.spacing_mut().item_spacing.x = 4.0;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        transport(ui);
    });
    ui.add_space(6.0);
    ui.toggle_value(&mut t.fullscreen, "Full screen")
        .on_hover_text("The tracker fills the screen; Esc leaves full screen");
    if t.fullscreen {
        ui.add_enabled(false, egui::Button::selectable(true, "Maximize"));
    } else {
        ui.toggle_value(&mut t.maximized, "Maximize")
            .on_hover_text("The tracker fills the window");
    }
    right - ui.min_rect().min.x
}

/// Song view: the bars of a page (4, 8, 16 or All) and, while the transport is stopped, the
/// buttons that turn the page (the cursor goes with it, to the same place of the page).
fn page_bar(ui: &mut Ui, t: &mut Tracker, sheet: &Sheet) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Bars per page").color(INK_DIM));
        for (bars, name) in [
            (Some(4), "4"),
            (Some(8), "8"),
            (Some(16), "16"),
            (None, "All"),
        ] {
            if ui.selectable_value(&mut t.page_bars, bars, name).clicked() {
                t.scroll_to_cursor = true;
            }
        }
        let Some(n) = t.page_rows(sheet) else {
            return;
        };
        ui.separator();
        let (lo, hi) = page_range(t, sheet);
        let pages = (sheet.rows + n - 1) / n;
        let page = lo / n;
        let stopped = !sheet.playing;
        let mut to = None;
        if ui
            .add_enabled(stopped && page > 0, egui::Button::new("◀"))
            .on_hover_text("Previous page")
            .on_disabled_hover_text("Stop the transport to turn the page")
            .clicked()
        {
            to = Some((t.row - n).max(0));
        }
        ui.label(
            RichText::new(format!("Page {}/{pages}", page + 1))
                .monospace()
                .color(AMBER),
        );
        if ui
            .add_enabled(stopped && page + 1 < pages, egui::Button::new("▶"))
            .on_hover_text("Next page")
            .on_disabled_hover_text("Stop the transport to turn the page")
            .clicked()
        {
            to = Some((t.row + n).min(sheet.rows - 1));
        }
        ui.label(RichText::new(format!("Bars {}–{}", lo / 16 + 1, hi / 16)).color(INK_DIM));
        if let Some(row) = to {
            t.row = row;
            t.typed = None;
            t.letter = None;
            t.scroll_to_cursor = true;
        }
    });
}

/// The grid at the tracker's zoom: its scroll area is the window's, at the size on the screen
/// (so the wheel and the scroll bars are egui's own), and holds the grid laid out at 1x in a
/// zoomed layer ([`zoomed_child`]) that follows the scrolling; what the grid asks to bring in
/// sight is taken to the window's coordinates first.
fn grid(ui: &mut Ui, t: &mut Tracker, sheet: &Sheet, edits: &mut Vec<Edit>) {
    let zoom = t.zoom;
    let font = FontId::monospace(FONT);
    let cw = ui
        .painter()
        .layout_no_wrap("0".into(), font.clone(), INK)
        .size()
        .x;
    let (cols, groups, total_w) = layout(sheet, t, cw);
    if cols.is_empty() {
        return;
    }
    if !cols.iter().any(|c| c.key == t.col) {
        t.col = cols[0].key;
        t.sub = 0;
    }
    t.row = t.row.clamp(0, sheet.rows - 1);
    let (lo, hi) = page_range(t, sheet);
    t.row = t.row.clamp(lo, hi - 1);
    let total = vec2(total_w, HEAD_H + (hi - lo) as f32 * ROW_H);
    let mut area = egui::ScrollArea::both()
        .id_salt(("orb_tkr_scroll", t.serial))
        .auto_shrink([false, false]);
    // a new zoom: the offset scaled with it, so the same rows stay at the top, and the cursor
    // brought back in sight if that leaves it out
    if let Some((was, offset)) = t.scrolled.filter(|(was, _)| *was != zoom) {
        area = area.scroll_offset(offset * (zoom / was));
        t.scroll_to_cursor = true;
    }
    let layer = Id::unique(("orb_tkr_grid_zoom", t.serial));
    // solid scroll bars, in a room of their own beside the rows: the zoomed layer is drawn
    // above the window's, where egui paints the bars, so floating bars (egui's default, laid
    // over the content) would be under the rows (task-223 review); at the zoom, as the rows
    let style = ui.spacing().scroll;
    let mut bars = egui::style::ScrollStyle::solid();
    bars.bar_width *= zoom;
    bars.bar_inner_margin *= zoom;
    bars.bar_outer_margin *= zoom;
    bars.handle_min_length *= zoom;
    ui.spacing_mut().scroll = bars;
    let shown = area.show_viewport(ui, |ui, viewport| {
        let (outer, _) = ui.allocate_exact_size(total * zoom, Sense::hover());
        let (mut inner, to_window) = zoomed_child(ui, layer, outer.min, total, zoom);
        let ui = &mut inner;
        let rect = Rect::from_min_size(pos2(0.0, 0.0), total);
        let resp = ui.interact(rect, t.grid_id(), Sense::click());
        // the viewport in the layer: it is the content's, at the zoom
        let vis = Rect::from_min_max(
            pos2(viewport.min.x / zoom, viewport.min.y / zoom),
            pos2(viewport.max.x / zoom, viewport.max.y / zoom),
        );
        // where row 0 would be: the page's first row is at the top
        let o = rect.min - vec2(0.0, lo as f32 * ROW_H);
        let col_at = |x: f32| {
            cols.iter()
                .position(|c| (c.x..c.x + c.w).contains(&(x - o.x)))
        };

        // ---- the pointer
        if let Some(p) = resp.interact_pointer_pos().filter(|_| resp.clicked()) {
            resp.request_focus();
            if p.y < vis.min.y + HEAD_H {
                if let Some(i) = col_at(p.x).filter(|_| p.x > vis.min.x + ROWNUM_W) {
                    let key = cols[i].key;
                    if key.collapsible() && !t.pinned.remove(&key) {
                        t.pinned.insert(key);
                    }
                }
            } else {
                let row = ((p.y - o.y - HEAD_H) / ROW_H).floor() as i32;
                t.row = row.clamp(lo, hi - 1);
                if let Some(i) = col_at(p.x).filter(|_| p.x > vis.min.x + ROWNUM_W) {
                    let c = &cols[i];
                    t.col = c.key;
                    t.sub = match c.key {
                        ColKey::Synth(_) => {
                            let ch = ((p.x - o.x - c.x - 5.0) / cw).floor();
                            if ch >= 5.0 {
                                2
                            } else if ch >= 4.0 {
                                1
                            } else {
                                0
                            }
                        }
                        _ => 0,
                    };
                }
                t.typed = None;
                t.letter = None;
            }
        }
        if resp.double_clicked() {
            toggle(t, sheet, edits);
        }
        if resp.has_focus() {
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    resp.id,
                    egui::EventFilter {
                        tab: true,
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        escape: false,
                    },
                )
            });
            keyboard(ui, t, sheet, &cols, &groups, edits);
        }
        t.has_keys = resp.has_focus();

        // ---- scrolling
        let row_rect = |row: i32| {
            Rect::from_min_size(
                pos2(o.x, o.y + HEAD_H + row as f32 * ROW_H),
                vec2(total_w, ROW_H),
            )
        };
        // not in a pass egui draws again (the zoomed strip's height changed): the rows'
        // places are the next pass's
        let settled = !ui.ctx().will_discard();
        if t.scroll_to_cursor && settled {
            t.scroll_to_cursor = false;
            if let Some(c) = cols.iter().find(|c| c.key == t.col) {
                let r = row_rect(t.row);
                let cell = Rect::from_min_max(
                    pos2(o.x + c.x - ROWNUM_W - 4.0, r.min.y - HEAD_H),
                    pos2(o.x + c.x + c.w + 4.0, r.max.y + ROW_H),
                );
                ui.scroll_to_rect(to_window * cell, None);
            }
        }
        if let Some(play) = sheet.play_row.filter(|_| t.follow && sheet.playing) {
            if t.followed_row != Some(play) && settled {
                t.followed_row = Some(play);
                let r = row_rect(play);
                let r = Rect::from_min_max(
                    pos2(vis.min.x, r.min.y - HEAD_H),
                    pos2(vis.min.x + 1.0, r.max.y),
                );
                ui.scroll_to_rect(to_window * r, Some(Align::Center));
            }
        } else {
            t.followed_row = None;
        }

        paint(ui, t, sheet, &cols, &groups, o, vis, (lo, hi), cw, &font);
        if let Some(p) = resp.hover_pos().filter(|p| p.y < vis.min.y + HEAD_H)
            && let Some(i) = col_at(p.x).filter(|_| p.x > vis.min.x + ROWNUM_W)
        {
            let c = &cols[i];
            let tip = match c.key {
                ColKey::Pat(r) => format!("{} pattern", ROW_DEVICES[r].name()),
                ColKey::Synth(s) => format!("{} notes, accent, slide", ROW_DEVICES[s].name()),
                ColKey::Drum(r, inst) => format!(
                    "{} {}",
                    ROW_DEVICES[r].name(),
                    if r == 2 {
                        rbs::TR808_COLUMNS[inst]
                    } else {
                        rbs::TR909_COLUMNS[inst]
                    }
                ),
                ColKey::Auto(track, ctrl) => format!(
                    "{} {}",
                    Device::from_id(track as u8).map_or("?", |d| d.name()),
                    rbs::controller_name(track, ctrl)
                        .unwrap_or_else(|| format!("controller {ctrl}"))
                ),
            };
            let tip = if c.key.collapsible() {
                format!("{tip}\nClick to keep it open")
            } else {
                tip
            };
            resp.on_hover_text(tip);
        }
        sharp_text(ui, zoom);
    });
    ui.spacing_mut().scroll = style;
    t.scrolled = Some((zoom, shown.state.clamped_offset()));
}

/// Space and a double click: toggles what is under the cursor.
fn toggle(t: &mut Tracker, sheet: &Sheet, edits: &mut Vec<Edit>) {
    let row = t.row;
    let step = sheet.step(row);
    match t.col {
        ColKey::Synth(s) => {
            let pattern = sheet.pattern(s, row) as usize;
            let st = sheet.synth[s][pattern][step];
            let (flag, on) = match t.sub {
                1 => (Flag::Accent, !st.accent),
                2 => (Flag::Slide, !st.slide),
                _ => (Flag::Rest, !st.rest),
            };
            edits.push(Edit::SynthFlag {
                synth: s,
                pattern,
                step,
                flag,
                on,
            });
        }
        ColKey::Drum(r, inst) => {
            let pattern = sheet.pattern(r, row);
            let cur = sheet.drum(r, pattern, step, inst);
            let value = if r == 2 {
                u8::from(cur == 0)
            } else {
                behavior::tr909_step_value(cur, inst == 0, false, Mods::default())
            };
            edits.push(Edit::Drum {
                row: r,
                pattern,
                step,
                inst,
                value,
            });
        }
        _ => {}
    }
}

fn keyboard(
    ui: &Ui,
    t: &mut Tracker,
    sheet: &Sheet,
    cols: &[Col],
    groups: &[Group],
    edits: &mut Vec<Edit>,
) {
    let events = ui.input(|i| i.events.clone());
    for ev in events {
        let egui::Event::Key {
            key,
            physical_key,
            pressed: true,
            repeat,
            modifiers,
        } = ev
        else {
            continue;
        };
        if modifiers.command || modifiers.ctrl || modifiers.alt {
            continue;
        }
        let phys = crate::keys::position(key, physical_key);
        let ci = cols.iter().position(|c| c.key == t.col).unwrap_or(0);
        let before = (t.row, t.col, t.sub);
        let last = sheet.rows - 1;
        match key {
            Key::ArrowUp => t.row = (t.row - 1).max(0),
            Key::ArrowDown => t.row = (t.row + 1).min(last),
            Key::PageUp => t.row = (t.row - 16).max(0),
            Key::PageDown => t.row = (t.row + 16).min(last),
            Key::Home => t.row = 0,
            Key::End => t.row = last,
            Key::ArrowLeft => {
                if t.sub > 0 {
                    t.sub -= 1;
                } else if ci > 0 {
                    t.col = cols[ci - 1].key;
                    t.sub = t.col.subs() - 1;
                }
            }
            Key::ArrowRight => {
                if t.sub + 1 < t.col.subs() {
                    t.sub += 1;
                } else if ci + 1 < cols.len() {
                    t.col = cols[ci + 1].key;
                    t.sub = 0;
                }
            }
            Key::Tab => {
                let g = cols[ci].group;
                let to = if modifiers.shift {
                    if g == 0 { groups.len() - 1 } else { g - 1 }
                } else {
                    (g + 1) % groups.len()
                };
                t.col = cols[groups[to].first].key;
                t.sub = 0;
            }
            Key::OpenBracket => t.octave = t.octave.saturating_sub(1),
            Key::CloseBracket => t.octave = (t.octave + 1).min(2),
            _ if !repeat || matches!(key, Key::Delete | Key::Period | Key::Backspace) => {
                entry(t, sheet, key, phys, modifiers.shift, edits);
            }
            _ => {}
        }
        if (t.row, t.col, t.sub) != before {
            t.scroll_to_cursor = true;
            if t.typed.is_some_and(|(c, r, _)| c != t.col || r != t.row) {
                t.typed = None;
            }
            if t.letter.is_some_and(|(r, _)| r / 16 != t.row / 16) || t.col != before.1 {
                t.letter = None;
            }
        }
    }
}

fn digit(k: Key) -> Option<u8> {
    Some(match k {
        Key::Num0 => 0,
        Key::Num1 => 1,
        Key::Num2 => 2,
        Key::Num3 => 3,
        Key::Num4 => 4,
        Key::Num5 => 5,
        Key::Num6 => 6,
        Key::Num7 => 7,
        Key::Num8 => 8,
        Key::Num9 => 9,
        _ => return None,
    })
}

/// A key that writes into the cell under the cursor.
fn entry(t: &mut Tracker, sheet: &Sheet, key: Key, phys: Key, shift: bool, edits: &mut Vec<Edit>) {
    let row = t.row;
    let step = sheet.step(row);
    let clear = matches!(key, Key::Delete | Key::Period | Key::Backspace);
    let mut advance = false;
    match t.col {
        ColKey::Synth(s) => {
            let pattern = sheet.pattern(s, row) as usize;
            let st = sheet.synth[s][pattern][step];
            if key == Key::Space {
                toggle(t, sheet, edits);
                advance = true;
            } else if clear {
                let flag = match t.sub {
                    1 => Flag::Accent,
                    2 => Flag::Slide,
                    _ => Flag::Rest,
                };
                let on = flag == Flag::Rest;
                edits.push(Edit::SynthFlag {
                    synth: s,
                    pattern,
                    step,
                    flag,
                    on,
                });
                advance = true;
            } else if t.sub == 0
                && let Some(k) = piano_key(phys)
            {
                let pitch = (t.octave * 12 + k).min(36);
                edits.push(Edit::SynthNote {
                    synth: s,
                    pattern,
                    step,
                    pitch,
                });
                advance = true;
            } else if t.sub > 0 && matches!(key, Key::A | Key::S | Key::Num1 | Key::Enter) {
                let (flag, on) = if t.sub == 1 {
                    (Flag::Accent, !st.accent)
                } else {
                    (Flag::Slide, !st.slide)
                };
                edits.push(Edit::SynthFlag {
                    synth: s,
                    pattern,
                    step,
                    flag,
                    on,
                });
                advance = true;
            }
        }
        ColKey::Drum(r, inst) => {
            let pattern = sheet.pattern(r, row);
            let value = if key == Key::Space || key == Key::Enter {
                toggle(t, sheet, edits);
                advance = true;
                None
            } else if clear || key == Key::Num0 {
                Some(0)
            } else if r == 2 && matches!(key, Key::X | Key::Num1) {
                Some(1)
            } else if r == 3 {
                match (key, inst) {
                    (Key::Num1 | Key::Num2 | Key::Num3 | Key::X, 0) => Some(2),
                    (Key::Num1 | Key::X, _) => Some(1),
                    (Key::Num2, _) => Some(2),
                    (Key::Num3, _) => Some(3),
                    _ => None,
                }
            } else {
                None
            };
            if let Some(value) = value {
                edits.push(Edit::Drum {
                    row: r,
                    pattern,
                    step,
                    inst,
                    value,
                });
                advance = true;
            }
        }
        ColKey::Auto(track, ctrl) => {
            let tick = Sheet::tick(row);
            let max = value_max(track, ctrl);
            let (cur, _) = sheet.auto_at(track, ctrl, row);
            if clear {
                edits.push(Edit::Auto {
                    track,
                    ctrl,
                    tick,
                    value: None,
                });
                t.typed = None;
                advance = true;
            } else if let Some(d) = digit(key) {
                let v = match t.typed {
                    Some((c, r, v)) if c == t.col && r == row => v * 10 + d as u16,
                    _ => d as u16,
                };
                let v = if v > max as u16 { d as u16 } else { v };
                let v = v.min(max as u16);
                t.typed = Some((t.col, row, v));
                edits.push(Edit::Auto {
                    track,
                    ctrl,
                    tick,
                    value: Some(v as u8),
                });
            } else if matches!(key, Key::Plus | Key::Equals | Key::Minus) {
                let d = if shift { 10 } else { 1 };
                let c = cur.unwrap_or(0) as i32;
                let v = if key == Key::Minus { c - d } else { c + d };
                edits.push(Edit::Auto {
                    track,
                    ctrl,
                    tick,
                    value: Some(v.clamp(0, max as i32) as u8),
                });
                t.typed = None;
            } else if key == Key::Enter {
                t.typed = None;
                advance = true;
            }
        }
        ColKey::Pat(r) => {
            let cur = sheet.pattern(r, row);
            let set = |p: u8| {
                if sheet.song {
                    Edit::PatBar {
                        row: r,
                        bar: row / 16 + 1,
                        pattern: Some(p + 1),
                    }
                } else {
                    Edit::PatView { row: r, pattern: p }
                }
            };
            let bank = match key {
                Key::A => Some(0),
                Key::B => Some(1),
                Key::C => Some(2),
                Key::D => Some(3),
                _ => None,
            };
            if let Some(b) = bank {
                t.letter = Some((row, b));
            } else if let Some(d) = digit(key).filter(|d| (1..=8).contains(d)) {
                let b = t.letter.map_or(cur / 8, |(_, b)| b);
                edits.push(set(b * 8 + d - 1));
                t.letter = None;
            } else if matches!(key, Key::Plus | Key::Equals) {
                edits.push(set((cur + 1).min(31)));
            } else if key == Key::Minus {
                edits.push(set(cur.saturating_sub(1)));
            } else if clear && sheet.song {
                edits.push(Edit::PatBar {
                    row: r,
                    bar: row / 16 + 1,
                    pattern: None,
                });
            }
        }
    }
    if advance && t.edit_step > 0 {
        t.row = (t.row + t.edit_step as i32).min(sheet.rows - 1);
    }
}

#[allow(clippy::too_many_arguments)]
fn paint(
    ui: &Ui,
    t: &Tracker,
    sheet: &Sheet,
    cols: &[Col],
    groups: &[Group],
    o: egui::Pos2,
    vis: Rect,
    (lo, hi): (i32, i32),
    cw: f32,
    font: &FontId,
) {
    let p = ui.painter().with_clip_rect(vis.intersect(ui.clip_rect()));
    p.rect_filled(vis, 0.0, BG);
    let first = (((vis.min.y - o.y) / ROW_H).floor() as i32 - 1).max(lo);
    let last = (((vis.max.y - o.y - HEAD_H) / ROW_H).ceil() as i32 + 1).min(hi);
    let visible: Vec<&Col> = cols
        .iter()
        .filter(|c| o.x + c.x + c.w >= vis.min.x + ROWNUM_W && o.x + c.x <= vis.max.x)
        .collect();
    let text = |pos: egui::Pos2, s: &str, color: Color32| {
        p.text(pos, Align2::LEFT_CENTER, s, font.clone(), color);
    };

    // ---- the rows
    for row in first..last {
        let y = o.y + HEAD_H + row as f32 * ROW_H;
        let band = Rect::from_min_size(pos2(vis.min.x, y), vec2(vis.width(), ROW_H));
        let step = sheet.step(row);
        let bg = if step == 0 {
            BG_BAR
        } else if step.is_multiple_of(4) {
            BG_BEAT
        } else {
            BG
        };
        p.rect_filled(band, 0.0, bg);
        if row == t.row {
            p.rect_filled(band, 0.0, CURSOR_ROW);
        }
        if sheet.play_row == Some(row) {
            let c = if sheet.playing {
                PLAY_ROW
            } else {
                PLAY_ROW.gamma_multiply(0.5)
            };
            p.rect_filled(band, 0.0, c);
        }
        for c in &visible {
            let cell = Rect::from_min_size(pos2(o.x + c.x, y), vec2(c.w, ROW_H));
            if c.collapsed {
                p.line_segment(
                    [cell.center_top(), cell.center_bottom()],
                    Stroke::new(1.0, LINE.gamma_multiply(0.6)),
                );
                continue;
            }
            let at_cursor = row == t.row && c.key == t.col;
            let section = match c.key {
                ColKey::Pat(r) | ColKey::Synth(r) | ColKey::Drum(r, _) => Some(r),
                ColKey::Auto(..) => None,
            };
            let dim = section.is_some_and(|r| !sheet.on(r, row));
            let fade = |col: Color32| if dim { col.gamma_multiply(0.35) } else { col };
            if let Some(r) = section
                && sheet.play_steps[r] == Some(step)
            {
                p.rect_filled(cell, 0.0, PLAY_ROW);
            }
            let tx = cell.min.x + 5.0;
            let cy = cell.center().y;
            match c.key {
                ColKey::Pat(r) => {
                    if at_cursor {
                        p.rect_filled(cell.shrink(1.0), 2.0, CURSOR);
                    }
                    if step == 0 || !sheet.song {
                        if row != 0 && !sheet.song {
                            continue;
                        }
                        let bar = row / 16;
                        let pat = sheet.pattern(r, row);
                        let label = behavior::pattern_label(pat);
                        let bright = !sheet.song || sheet.pat_event_in_bar(r, bar) || bar == 0;
                        let color = if bright {
                            AMBER
                        } else {
                            AMBER.gamma_multiply(0.4)
                        };
                        text(pos2(tx, cy), &label, fade(color));
                    }
                }
                ColKey::Synth(s) => {
                    let pattern = sheet.pattern(s, row) as usize;
                    let st = sheet.synth[s][pattern][step];
                    let out = step >= sheet.lens[s][pattern].clamp(1, 16) as usize;
                    let f = |col: Color32| {
                        let col = fade(col);
                        if out { col.gamma_multiply(0.4) } else { col }
                    };
                    if at_cursor {
                        let (a, n) = match t.sub {
                            1 => (4.0, 1.0),
                            2 => (5.0, 1.0),
                            _ => (0.0, 3.0),
                        };
                        let r = Rect::from_min_size(
                            pos2(tx + a * cw - 1.0, cell.min.y + 1.0),
                            vec2(n * cw + 2.0, ROW_H - 2.0),
                        );
                        p.rect_filled(r, 2.0, CURSOR);
                    }
                    if st.rest {
                        text(pos2(tx, cy), "···", f(DIM));
                    } else {
                        text(pos2(tx, cy), &note_text(step_to_pitch(&st)), f(INK));
                    }
                    let (a, ac) = if st.accent {
                        ("A", ACCENT)
                    } else {
                        ("·", DIM)
                    };
                    let (s_, sc) = if st.slide { ("S", SLIDE) } else { ("·", DIM) };
                    text(pos2(tx + 4.0 * cw, cy), a, f(ac));
                    text(pos2(tx + 5.0 * cw, cy), s_, f(sc));
                }
                ColKey::Drum(r, inst) => {
                    if at_cursor {
                        p.rect_filled(cell.shrink(1.0), 2.0, CURSOR);
                    }
                    let pattern = sheet.pattern(r, row);
                    let v = sheet.drum(r, pattern, step, inst);
                    let out = step >= sheet.lens[r][pattern as usize].clamp(1, 16) as usize;
                    let color = match (v, inst) {
                        (0, _) => None,
                        (_, 0) => Some(ACCENT),
                        (1, _) => Some(HIT),
                        (2, _) => Some(ACCENT),
                        _ => Some(FLAM),
                    };
                    match color {
                        Some(col) => {
                            let col = fade(if out { col.gamma_multiply(0.4) } else { col });
                            let size = if r == 3 && v == 1 && inst != 0 {
                                vec2(8.0, 6.0)
                            } else {
                                vec2(11.0, 9.0)
                            };
                            p.rect_filled(Rect::from_center_size(cell.center(), size), 1.5, col);
                        }
                        None => {
                            p.circle_filled(cell.center(), 1.0, fade(DIM));
                        }
                    }
                }
                ColKey::Auto(track, ctrl) => {
                    if at_cursor {
                        p.rect_filled(cell.shrink(1.0), 2.0, CURSOR);
                    }
                    match sheet.auto_at(track, ctrl, row) {
                        (Some(v), n) => {
                            text(pos2(tx, cy), &format!("{v:03}"), VALUE);
                            if n > 1 {
                                p.circle_filled(
                                    pos2(cell.max.x - 3.0, cell.min.y + 4.0),
                                    1.5,
                                    AMBER,
                                );
                            }
                        }
                        _ => text(pos2(tx, cy), "···", DIM),
                    }
                }
            }
        }
    }
    // the lines between the devices
    for g in groups {
        let x = o.x + g.x1 + GROUP_GAP / 2.0;
        p.line_segment(
            [pos2(x, vis.min.y), pos2(x, vis.max.y)],
            Stroke::new(1.0, LINE),
        );
    }

    // ---- the row numbers, at the left edge
    let nums = Rect::from_min_size(
        pos2(vis.min.x, vis.min.y + HEAD_H),
        vec2(ROWNUM_W, vis.height() - HEAD_H),
    );
    p.rect_filled(nums, 0.0, HEAD_BG);
    for row in first..last {
        let y = o.y + HEAD_H + row as f32 * ROW_H + ROW_H / 2.0;
        if y < nums.min.y {
            continue;
        }
        let step = sheet.step(row);
        let pos = pos2(vis.min.x + 6.0, y);
        if sheet.song {
            let bar_color = if step == 0 { AMBER } else { DIM };
            text(pos, &format!("{:>3}", row / 16 + 1), bar_color);
            let sc = if row == t.row {
                INK
            } else if step.is_multiple_of(4) {
                INK_DIM
            } else {
                DIM
            };
            text(
                pos + vec2(cw * 3.0 + 6.0, 0.0),
                &format!("{:02}", step + 1),
                sc,
            );
        } else {
            let sc = if row == t.row { INK } else { INK_DIM };
            text(pos, &format!("{:02}", step + 1), sc);
        }
    }
    p.line_segment(
        [pos2(nums.max.x, nums.min.y), pos2(nums.max.x, nums.max.y)],
        Stroke::new(1.0, LINE),
    );

    // ---- the heads, at the top edge
    let head = Rect::from_min_size(vis.min, vec2(vis.width(), HEAD_H));
    p.rect_filled(head, 0.0, HEAD_BG);
    let hp = p.with_clip_rect(Rect::from_min_max(
        pos2(vis.min.x + ROWNUM_W, head.min.y),
        head.max,
    ));
    for g in groups {
        let band = Rect::from_min_max(
            pos2(o.x + g.x0, head.min.y + 2.0),
            pos2(o.x + g.x1, head.min.y + GROUP_H),
        );
        if band.max.x < vis.min.x || band.min.x > vis.max.x {
            continue;
        }
        hp.rect_filled(band, 3.0, g.color.gamma_multiply(0.55));
        let gp = hp.with_clip_rect(band.intersect(hp.clip_rect()));
        let mut tx = band.min.x.max(vis.min.x + ROWNUM_W) + 5.0;
        if let Some(r) = g.row {
            // ReBirth's square pattern LED: lit while the section is on
            let led = Rect::from_min_size(pos2(tx, band.center().y - 3.5), vec2(7.0, 7.0));
            mode_led(&gp, led, sheet.live_on[r]);
            tx += 12.0;
        }
        gp.text(
            pos2(tx, band.center().y),
            Align2::LEFT_CENTER,
            g.name,
            FontId::proportional(11.0),
            INK,
        );
    }
    let label_bottom = head.max.y - 4.0;
    for c in &visible {
        let x0 = o.x + c.x;
        let cell = Rect::from_min_max(
            pos2(x0, head.min.y + GROUP_H + 2.0),
            pos2(x0 + c.w, head.max.y),
        );
        let selected = c.key == t.col;
        let color = if selected { AMBER } else { INK_DIM };
        if t.pinned.contains(&c.key) {
            hp.rect_filled(cell.shrink(1.0), 2.0, LINE.gamma_multiply(0.6));
        }
        match c.key {
            ColKey::Pat(_) => {
                hp.text(
                    pos2(x0 + 5.0, label_bottom),
                    Align2::LEFT_BOTTOM,
                    "PAT",
                    FontId::proportional(10.0),
                    color,
                );
            }
            ColKey::Synth(_) => {
                hp.text(
                    pos2(x0 + 5.0, label_bottom),
                    Align2::LEFT_BOTTOM,
                    "NOTE AS",
                    FontId::monospace(10.0),
                    color,
                );
            }
            ColKey::Drum(r, inst) => {
                let name = if r == 2 {
                    NAMES_808[inst]
                } else {
                    NAMES_909[inst]
                };
                if c.collapsed {
                    vertical(&hp, cell, name, color.gamma_multiply(0.7));
                } else {
                    hp.text(
                        pos2(cell.center().x, label_bottom),
                        Align2::CENTER_BOTTOM,
                        name,
                        FontId::proportional(9.5),
                        color,
                    );
                }
            }
            ColKey::Auto(track, ctrl) => {
                let color = if c.collapsed {
                    color.gamma_multiply(0.6)
                } else if selected {
                    AMBER
                } else {
                    VALUE
                };
                vertical(&hp, cell, &short_name(track, ctrl), color);
            }
        }
        if t.vu && !c.collapsed {
            if let ColKey::Drum(r, inst) = c.key {
                led(
                    &hp,
                    pos2(cell.center().x, cell.min.y + 9.0),
                    sheet.drum_led(r, inst),
                );
            } else if let Some(level) = sheet.vu_level(c.key) {
                let bar = Rect::from_min_max(
                    pos2(cell.max.x - 7.0, cell.min.y + 4.0),
                    pos2(cell.max.x - 3.0, label_bottom - 16.0),
                );
                vu_bar(&hp, bar, level, sheet.vu_hold(c.key));
            }
        }
        hp.line_segment(
            [pos2(x0, cell.min.y + 2.0), pos2(x0, head.max.y)],
            Stroke::new(0.5, LINE),
        );
    }
    p.line_segment(
        [pos2(head.min.x, head.max.y), pos2(head.max.x, head.max.y)],
        Stroke::new(1.0, LINE),
    );
    // the corner
    let corner = Rect::from_min_size(vis.min, vec2(ROWNUM_W, HEAD_H));
    p.rect_filled(corner, 0.0, HEAD_BG);
    p.text(
        corner.center() - vec2(0.0, 10.0),
        Align2::CENTER_CENTER,
        "ORB",
        FontId::monospace(14.0),
        AMBER,
    );
    p.text(
        corner.center() + vec2(0.0, 6.0),
        Align2::CENTER_CENTER,
        "TKR",
        FontId::monospace(14.0),
        AMBER.gamma_multiply(0.7),
    );
    p.rect_stroke(corner, 0.0, Stroke::new(1.0, LINE), StrokeKind::Inside);
}

/// The color of a meter level 1..=10: green, yellow, orange, red.
fn vu_color(level: u8) -> Color32 {
    if level >= tracker_vu::RED_FROM {
        VU_RED
    } else if level >= tracker_vu::ORANGE_FROM {
        VU_ORANGE
    } else if level >= tracker_vu::YELLOW_FROM {
        VU_YELLOW
    } else {
        VU_GREEN
    }
}

/// A segmented VU bar, filled upward: ten segments, the lit ones of `level` (0..=10), and a
/// thin hold mark across the segment `hold` (1..=10; 0: none).
fn vu_bar(p: &egui::Painter, bar: Rect, level: u8, hold: u8) {
    p.rect_filled(bar.expand(1.0), 1.0, VU_OFF.gamma_multiply(0.6));
    let seg_h = bar.height() / 10.0;
    for i in 1..=10u8 {
        let y1 = bar.max.y - (i - 1) as f32 * seg_h;
        let seg = Rect::from_min_max(pos2(bar.min.x, y1 - seg_h + 1.0), pos2(bar.max.x, y1));
        let color = if i <= level {
            vu_color(i)
        } else {
            vu_color(i).gamma_multiply(0.12)
        };
        p.rect_filled(seg, 0.0, color);
    }
    if hold > 0 {
        let y = bar.max.y - hold as f32 * seg_h + 0.5;
        let mark = [pos2(bar.min.x - 1.0, y), pos2(bar.max.x + 1.0, y)];
        p.line_segment(mark, Stroke::new(1.5, vu_color(hold)));
    }
}

/// A drum channel's LED, lit in the color of `level` (0: dark).
fn led(p: &egui::Painter, at: egui::Pos2, level: u8) {
    if level == 0 {
        p.circle(at, 4.0, VU_OFF, Stroke::new(1.0, LINE));
        return;
    }
    let color = vu_color(level);
    p.circle_filled(at, 7.0, color.gamma_multiply(0.25));
    p.circle(at, 4.0, color, Stroke::new(1.0, color.gamma_multiply(0.6)));
}

/// A column's name written upward from the bottom of `cell`.
fn vertical(p: &egui::Painter, cell: Rect, name: &str, color: Color32) {
    let galley = p.layout_no_wrap(name.to_string(), FontId::proportional(10.0), color);
    let h = galley.size().y;
    let pos = pos2(cell.center().x - h / 2.0, cell.max.y - 4.0);
    let clip = p.clip_rect().intersect(cell);
    p.with_clip_rect(clip)
        .add(egui::epaint::TextShape::new(pos, galley, color).with_angle(-FRAC_PI_2));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn piano_rows_follow_the_tracker_layout() {
        assert_eq!(piano_key(Key::Z), Some(0));
        assert_eq!(piano_key(Key::M), Some(11));
        assert_eq!(piano_key(Key::Q), Some(12));
        assert_eq!(piano_key(Key::Comma), Some(12));
        assert_eq!(piano_key(Key::I), Some(24));
        assert_eq!(piano_key(Key::A), None);
    }

    #[test]
    fn notes_are_three_characters() {
        assert_eq!(note_text(0), "C-1");
        assert_eq!(note_text(13), "C#2");
        assert_eq!(note_text(36), "C-4");
    }

    #[test]
    fn the_last_change_at_or_before_a_tick_holds() {
        let changes = [(0, 3u8), (BAR, 5), (4 * BAR, 7)];
        assert_eq!(value_at(&changes, 0), Some(3));
        assert_eq!(value_at(&changes, BAR - 1), Some(3));
        assert_eq!(value_at(&changes, BAR), Some(5));
        assert_eq!(value_at(&changes, 10 * BAR), Some(7));
        assert_eq!(value_at::<u8>(&[], BAR), None);
        assert_eq!(value_at(&[(BAR, 1u8)], 0), None);
    }

    #[test]
    fn short_names_and_ranges_come_from_the_rbs_tables() {
        assert_eq!(short_name(1, 0), "ON");
        assert_eq!(short_name(1, 3), "CUT");
        assert_eq!(short_name(0, 6), "303I LVL");
        assert_eq!(short_name(3, 28), "CL HH LVL");
        assert_eq!(value_max(1, 0), 1);
        assert_eq!(value_max(1, 3), 127);
        assert_eq!(value_max(0, 1), 5);
        assert_eq!(value_max(5, 1), 32);
    }

    #[test]
    fn a_pattern_track_is_the_pat_column_not_an_automation_track() {
        let mut auto = HashMap::new();
        auto.insert((1usize, 3u8), vec![]);
        auto.insert((1usize, 40u8), vec![]);
        let ctrls = track_ctrls(1, &auto);
        assert!(!ctrls.contains(&1));
        assert!(ctrls.contains(&0) && ctrls.contains(&3) && ctrls.contains(&40));
        // the mixer's own controller 1 (the compressor's input) stays
        assert!(track_ctrls(0, &HashMap::new()).contains(&1));
    }

    fn song_sheet(bars: i32, playing: bool, play_row: Option<i32>) -> Sheet {
        Sheet {
            song: true,
            rows: bars * 16,
            playing,
            play_row,
            play_steps: [None; 4],
            vu_steps: [None; 4],
            meters: [0; 4],
            silent: [false; 4],
            levels: [0; 4],
            holds: [0; 4],
            play_tick: None,
            view_pats: [0; 4],
            init_pat: [0; 4],
            pat_changes: Default::default(),
            init_on: [true; 4],
            on_changes: Default::default(),
            live_on: [true; 4],
            synth: [Vec::new(), Vec::new()],
            lens: [[16; 32]; 4],
            drums: [Vec::new(), Vec::new()],
            auto: HashMap::new(),
        }
    }

    #[test]
    fn hide_unused_leaves_out_empty_channels_and_devices() {
        let mut sheet = song_sheet(4, false, None);
        // a BD hit in pattern 0 of the 808, and a cutoff move of TB-303 I after tick 0
        let mut drums = vec![0u8; 194];
        drums[2 + 1] = 1;
        sheet.drums[0] = drums;
        sheet.auto.insert(
            (1, 3),
            vec![TrackEvent {
                tick: BAR,
                ctrl: 3,
                value: 9,
            }],
        );
        let mut t = Tracker {
            col: ColKey::Pat(0),
            ..Tracker::default()
        };
        let (all, all_groups, _) = layout(&sheet, &t, 8.0);
        t.hide_unused = true;
        let (cols, groups, _) = layout(&sheet, &t, 8.0);
        assert!(cols.len() < all.len() && groups.len() < all_groups.len());
        let keys: Vec<ColKey> = cols.iter().map(|c| c.key).collect();
        assert!(keys.contains(&ColKey::Drum(2, 1)) && !keys.contains(&ColKey::Drum(2, 2)));
        assert!(keys.contains(&ColKey::Auto(1, 3)) && !keys.contains(&ColKey::Auto(1, 4)));
        // every section keeps its PAT column; the mixer, with nothing automated, goes
        assert!((0..4).all(|r| keys.contains(&ColKey::Pat(r))));
        assert!(!keys.iter().any(|k| matches!(k, ColKey::Auto(0, _))));
        assert!(cols.iter().all(|c| groups[c.group].first <= cols.len()));
        // the cursor's column stays although it holds nothing
        t.col = ColKey::Drum(3, 5);
        let (cols, _, _) = layout(&sheet, &t, 8.0);
        assert!(cols.iter().any(|c| c.key == ColKey::Drum(3, 5)));
    }

    #[test]
    fn vu_meters_follow_the_mixer_the_hits_and_the_automation() {
        let mut sheet = song_sheet(4, true, Some(16 + 2));
        sheet.levels = [3, 0, 9, 0];
        let mut drums = vec![0u8; 194];
        drums[2 + 12 * 2 + 1] = 1; // BD on step 3 of pattern 0
        sheet.drums[0] = drums;
        sheet.vu_steps = [Some(2), None, Some(2), Some(2)];
        sheet.play_tick = Some(BAR + 2 * STEP_TICKS);
        sheet.auto.insert(
            (1, 3),
            vec![TrackEvent {
                tick: BAR,
                ctrl: 3,
                value: 127,
            }],
        );
        assert_eq!(sheet.vu_level(ColKey::Synth(0)), Some(3));
        assert_eq!(sheet.vu_level(ColKey::Pat(2)), Some(9));
        assert_eq!(sheet.vu_level(ColKey::Pat(0)), None);
        assert_eq!(sheet.vu_level(ColKey::Auto(1, 3)), Some(10));
        assert_eq!(sheet.vu_level(ColKey::Auto(1, 4)), Some(0));
        assert_eq!(sheet.drum_led(2, 1), 9);
        assert_eq!(sheet.drum_led(2, 2), 0);
        // the 909 is silent: no hit, no light
        assert_eq!(sheet.drum_led(3, 1), 0);
        assert_eq!(vu_color(1), VU_GREEN);
        assert_eq!(vu_color(7), VU_YELLOW);
        assert_eq!(vu_color(8), VU_ORANGE);
        assert_eq!(vu_color(10), VU_RED);
    }

    /// The tracker's sheet from an app with a player and a panel in the given state, at
    /// 0.5 s intervals of `frames` updates of the VU state.
    fn vu_sheet_of(app: &mut App, mode: VuMode, frames: usize) -> Sheet {
        let mut state = VuState::default();
        let mut sheet = app.tracker_sheet(TrackerView::Pattern).unwrap();
        for k in 0..frames {
            sheet = app.tracker_sheet(TrackerView::Pattern).unwrap();
            sheet.apply_vu(&mut state, mode, k as f64 * 0.05);
        }
        sheet
    }

    /// A machine switched off (each of the four), or its mixer channel muted or at level 0,
    /// lights none of its meters, LEDs or holds while playing, in both modes (the user's bug of
    /// 2026-12-18: the sequencer's step runs while a machine is off, so its LED lit at the first
    /// green on every hit); the others stay lit.
    #[test]
    fn a_machine_that_is_off_or_silent_lights_nothing_in_the_tracker() {
        use orb_engine::tables::Tables;
        let (link, _audio) = crate::link::Link::new(std::sync::Arc::new(Tables::new()), None);
        let mut app = App::with_link(crate::model::Panel::new(), link, None);
        let mut hit = vec![0u8; 194 * 32];
        for step in 0..16 {
            hit[2 + 12 * step + 1] = 1;
        }
        for mode in [VuMode::Peak, VuMode::Avg] {
            for off in 0..4 {
                for how in 0..3 {
                    let p = &mut app.panel;
                    p.transport.playing = true;
                    p.playing_step303 = [Some(3); 2];
                    p.playing_step808 = Some(3);
                    p.playing_step909 = Some(3);
                    p.channel_bytes = [120; 4];
                    p.channel_audible = [true; 4];
                    for r in 0..4 {
                        p.rows[r].enabled = true;
                    }
                    match how {
                        0 => p.rows[off].enabled = false,
                        1 => p.channel_audible[off] = false,
                        // the bytes are stale (not decayed yet) with the machine off
                        _ => p.rows[off].enabled = false,
                    }
                    let mut sheet = vu_sheet_of(&mut app, mode, 40);
                    sheet.drums = [hit.clone(), hit.clone()];
                    assert!(sheet.silent[off]);
                    for r in 0..4 {
                        let lit = r != off;
                        // the bars: the TB-303s' notes and the drum machines' PAT
                        let key = if r < 2 {
                            ColKey::Synth(r)
                        } else {
                            ColKey::Pat(r)
                        };
                        assert_eq!(
                            sheet.vu_level(key).unwrap() > 0,
                            lit,
                            "{mode:?} off {off} how {how}: bar {r}"
                        );
                        assert_eq!(sheet.vu_hold(key) > 0, lit, "{mode:?} off {off}: hold {r}");
                        if r >= 2 {
                            assert_eq!(
                                sheet.drum_led(r, 1) > 0,
                                lit,
                                "{mode:?} off {off} how {how}: LED {r}"
                            );
                        }
                    }
                }
            }
        }
    }

    /// The bars and the hold marks are painted in the zoomed layer: a hold mark is a line over
    /// the bar, in the color of its segment, and the bar has ten segments at any size.
    #[test]
    fn the_bar_paints_ten_segments_and_a_hold_mark() {
        let ctx = egui::Context::default();
        let mut shapes = Vec::new();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let p = ui.painter().clone();
            let bar = Rect::from_min_max(pos2(10.0, 10.0), pos2(14.0, 110.0));
            vu_bar(&p, bar, 5, 8);
            vu_bar(&p, bar, 5, 0);
            shapes = ui.ctx().graphics_mut(|g| {
                g.entry(ui.layer_id())
                    .all_entries()
                    .map(|c| c.shape.clone())
                    .collect()
            });
        });
        out.textures_delta.clear();
        let lines: Vec<_> = shapes
            .iter()
            .filter_map(|s| match s {
                egui::Shape::LineSegment { points, stroke } => Some((*points, stroke.color)),
                _ => None,
            })
            .collect();
        // one hold mark, across the top of segment 8 (10 high each), in orange
        assert_eq!(lines.len(), 1);
        assert!((lines[0].0[0].y - (110.0 - 80.0 + 0.5)).abs() < 1e-3);
        assert_eq!(lines[0].1, VU_ORANGE);
        let rects = shapes
            .iter()
            .filter(|s| matches!(s, egui::Shape::Rect(_)))
            .count();
        assert_eq!(rects, 2 * 11);
    }

    #[test]
    fn view_follows_the_mode_and_starts_at_the_top() {
        assert_eq!(TrackerView::of_mode(true), TrackerView::Song);
        assert_eq!(TrackerView::of_mode(false), TrackerView::Pattern);
        let mut t = Tracker {
            view: TrackerView::Song,
            row: 37,
            col: ColKey::Auto(5, 3),
            ..Tracker::default()
        };
        t.set_view(TrackerView::Song);
        assert_eq!(t.row, 37, "the same view keeps the cursor");
        t.set_view(TrackerView::Pattern);
        assert_eq!((t.view, t.row), (TrackerView::Pattern, 0));
        assert_eq!(
            t.col,
            ColKey::Synth(0),
            "the pattern view has no automation column"
        );
    }

    #[test]
    fn readout_counts_bars_beats_sixteenths_ticks_and_time() {
        let mut r = Readout {
            tick: 0,
            tempo: 120_000,
            song_mode: true,
        };
        assert_eq!(r.position(), "  1.1.1. 1");
        assert_eq!(r.time(), "0:00:00:000");
        // bar 2, beat 2, sixteenth 3, tick 7
        r.tick = BAR + 4 * STEP_TICKS + 2 * STEP_TICKS + 6;
        assert_eq!(r.position(), "  2.2.3. 7");
        // 120 BPM: a bar is 2 s; 30 bars is a minute
        r.tick = 30 * BAR;
        assert_eq!(r.time(), "0:01:00:000");
        r.tick = 1800 * BAR;
        assert_eq!(r.time(), "1:00:00:000");
        // a sixteenth at 120 BPM: 125 ms
        r.tick = STEP_TICKS;
        assert_eq!(r.time(), "0:00:00:125");
        assert_eq!(r.tempo(), "120");
        r.tempo = 99_600;
        assert_eq!(r.tempo(), "100");
        assert_eq!(lcd_size("  1.1.1. 1").x, 7.0 * 9.0 + 3.0 * 4.0 + 6.0);
    }

    /// What one frame of the position strip painted: its rect, the lit and the unlit display
    /// dots, and the image parts (digit cells and arrows) in painting order.
    #[derive(Debug, PartialEq)]
    struct Painted {
        rect: Rect,
        lit_dots: usize,
        unlit_dots: usize,
        /// (texture, tint, rect) of each image part.
        images: Vec<(egui::TextureId, Color32, Rect)>,
    }

    fn collect(s: &egui::Shape, p: &mut Painted) {
        match s {
            egui::Shape::Rect(r) => {
                if let Some(brush) = &r.brush {
                    p.images.push((brush.fill_texture_id, r.fill, r.rect));
                } else if r.fill == LCD_LIT {
                    p.lit_dots += 1;
                } else if r.fill == LCD_UNLIT {
                    p.unlit_dots += 1;
                }
            }
            egui::Shape::Vec(v) => v.iter().for_each(|s| collect(s, p)),
            _ => {}
        }
    }

    /// Runs `ui` for two frames in `ctx` (the art's textures settle in the first) and gives
    /// what the second painted.
    fn paint_frames(ctx: &egui::Context, mut ui: impl FnMut(&mut Ui) -> Rect) -> Painted {
        let mut p = None;
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1400.0, 300.0))),
                ..Default::default()
            };
            let mut rect = Rect::NOTHING;
            let mut out = ctx.run_ui(input, |u| rect = ui(u));
            out.textures_delta.clear();
            let mut painted = Painted {
                rect,
                lit_dots: 0,
                unlit_dots: 0,
                images: Vec::new(),
            };
            out.shapes
                .iter()
                .for_each(|c| collect(&c.shape, &mut painted));
            p = Some(painted);
        }
        p.unwrap()
    }

    /// The tracker's position strip for the app's transport, painted through the app as in
    /// the window.
    fn strip_frame(ctx: &egui::Context, app: &mut App) -> Painted {
        paint_frames(ctx, |ui| {
            let top = ui.cursor().min;
            let r = Readout::of(&app.panel.transport);
            let mut t = Tracker::default();
            position_strip(
                ui,
                &mut t,
                r,
                |ui, part| strip_part(app, ui, "test", part),
                |_| {},
            );
            Rect::from_min_max(top, ui.min_rect().max)
        })
    }

    #[test]
    fn the_song_position_displays_are_off_in_pattern_mode() {
        let mut r = Readout {
            tick: 3 * BAR + 100,
            tempo: 120_000,
            song_mode: true,
        };
        // the text: song mode as before, pattern mode blank digits of the same widths
        let (pos, time, dim) = r.shown();
        assert_eq!(
            (pos.as_str(), time.as_str(), dim),
            ("  4.1.3. 5", "0:00:06:260", false)
        );
        r.song_mode = false;
        let (off_pos, off_time, dim) = r.shown();
        assert_eq!(
            (off_pos.as_str(), off_time.as_str(), dim),
            ("   . . .  ", " :  :  :   ", true)
        );
        assert_eq!(lcd_size(&off_pos), lcd_size(&pos));
        assert_eq!(lcd_size(&off_time), lcd_size(&time));
    }

    /// Painted through the app: SONG POS (3 digits and 2 arrows), the position (7 cells), the
    /// time (8), TEMPO (3) and the loop (7). In pattern mode the position, the time and the
    /// SONG POS digits are all `seg_blank` (the part's unlit face) at the same tint and their
    /// dots unlit; in song mode they show digits and lit dots; TEMPO, the loop and the arrows
    /// are the same, and the strip does not move, whether stopped or playing.
    #[test]
    fn the_song_position_displays_draw_off_in_pattern_mode_and_follow_the_switch() {
        let mut app = App::new(crate::model::Panel::new(), None);
        let ctx = egui::Context::default();
        // the blank cell's texture, from a part painted alone
        let blank = paint_frames(&ctx, |ui| {
            let at = Rect::from_min_size(pos2(10.0, 10.0), vec2(9.0, 16.0));
            crate::app::paint_part_tinted(ui, "seg_blank", at, Color32::WHITE);
            at
        })
        .images[0];
        let (blank_id, blank_tint) = (blank.0, blank.1);
        let blanks = |p: &Painted, r: std::ops::Range<usize>| {
            p.images[r].iter().filter(|i| i.0 == blank_id).count()
        };
        let digits = |p: &Painted, r: std::ops::Range<usize>| p.images[r].to_vec();
        // image order: SONG POS 0..3, its arrows 3..5, position 5..12, time 12..20,
        // TEMPO 20..23, loop start 23..26 and its arrows 26..28, loop length 28..31 and its
        // arrows 31..33, the Loop lever 33
        let (song_pos, arrows, pos, time, tempo) = (0..3, 3..5, 5..12, 12..20, 20..23);
        let (loop_digits, loop_rest) = ([23..26, 28..31], [26..28, 31..34]);

        for playing in [false, true] {
            let t = &mut app.panel.transport;
            (t.song_mode, t.playing, t.position, t.looping) = (true, playing, 3 * BAR + 100, true);
            let song = strip_frame(&ctx, &mut app);
            assert_eq!(song.images.len(), 34, "{song:?}");
            // song mode: digits and lit dots (the position's 3 and the time's 3 colons x 2)
            assert_eq!(
                (song.lit_dots, song.unlit_dots),
                (9, 0),
                "playing {playing}"
            );
            assert_eq!(blanks(&song, song_pos.clone()), 2, "bar 4: two blank cells");
            assert_eq!(blanks(&song, pos.clone()), 3, "bar and tick padding");
            assert_eq!(blanks(&song, time.clone()), 0);

            // pattern mode, the next frame: only unlit faces, same tint, unlit dots
            app.panel.set_switch("transport.mode", 0);
            let off = strip_frame(&ctx, &mut app);
            assert_eq!(off.images.len(), 34);
            assert_eq!((off.lit_dots, off.unlit_dots), (0, 9), "playing {playing}");
            for (name, range) in [("song pos", &song_pos), ("pos", &pos), ("time", &time)] {
                assert_eq!(
                    blanks(&off, range.clone()),
                    range.len(),
                    "{name} is all blank"
                );
                for i in &off.images[range.clone()] {
                    assert_eq!(i.1, blank_tint, "{name}: the same tint as the panel's");
                }
            }
            // the layout and everything else stay put
            assert_eq!(off.rect, song.rect);
            for r in [&arrows, &tempo].into_iter().chain(&loop_rest) {
                assert_eq!(digits(&off, r.clone()), digits(&song, r.clone()));
            }
            // the loop displays are off in pattern mode too, as the panel's (`Panel::display`)
            for r in &loop_digits {
                assert_eq!(blanks(&song, r.clone()), 2, "bar 1: two blank cells");
                assert_eq!(blanks(&off, r.clone()), 3, "the loop digits are blank");
            }
            for r in [&song_pos, &pos, &time] {
                let cells = |p: &Painted| -> Vec<Rect> {
                    p.images[r.clone()].iter().map(|i| i.2).collect()
                };
                assert_eq!(cells(&off), cells(&song), "same cells");
            }
            // and back to song mode, at once
            app.panel.set_switch("transport.mode", 1);
            let back = strip_frame(&ctx, &mut app);
            assert_eq!(back, song);
        }
    }

    /// The strip at `zoom` and a click on the part image `index` (its order is in the test of
    /// the displays above), as in the window: gives the app after the click, with the panel's
    /// edits noted as the app's frame does (`note_edits`).
    fn click_strip_part(app: &mut App, zoom: f32, index: usize) {
        let sheet = full_sheet(8, false, None);
        let room = vec2(1100.0, 300.0) * zoom;
        let ctx = egui::Context::default();
        let mut t = Tracker::default();
        let shapes = flat(zoom_frames(
            &ctx,
            app,
            &mut t,
            &sheet,
            zoom,
            room,
            3,
            vec![],
        ));
        let images: Vec<Rect> = shapes
            .iter()
            .filter_map(|s| match s {
                egui::Shape::Rect(r) if r.brush.is_some() => Some(r.rect),
                _ => None,
            })
            .collect();
        let at = images[index].center();
        let press = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        for events in [
            vec![egui::Event::PointerMoved(at)],
            vec![press(true)],
            vec![press(false)],
        ] {
            zoom_frames(&ctx, app, &mut t, &sheet, zoom, room, 1, events);
        }
        app.note_edits();
    }

    /// The loop's start, its length and Loop, as the panel's displays and lever show them.
    fn loop_state(app: &App) -> (i32, i32, bool) {
        let p = &app.panel;
        (
            p.display("transport.loop_start").unwrap_or(-1),
            p.display("transport.loop_length").unwrap_or(-1),
            p.transport.looping,
        )
    }

    /// The strip's Loop start and Loop length arrows and its Loop lever, clicked at every zoom,
    /// do what the panel's do (task-224): the panel's displays and the transport change, the
    /// panel's events carry the change to the player, the song is marked modified, and the
    /// limits hold (start 1 to the last bar, length at least 1 bar).
    #[test]
    fn the_loop_arrows_and_lever_change_the_panels_loop_at_every_zoom() {
        let _look = crate::art::LookGuard::take();
        // image order: loop start's arrows 26 (up) and 27 (down), loop length's 31 and 32,
        // the Loop lever 33
        let (start_up, start_down, len_up, len_down, lever) = (26, 27, 31, 32, 33);
        for zoom in ZOOMS {
            let mut app = test_app();
            let t = &mut app.panel.transport;
            (t.song_mode, t.loop_start, t.loop_end, t.looping) = (true, 2 * BAR, 6 * BAR, false);
            assert_eq!(loop_state(&app), (3, 4, false));
            let events = app.panel.events.len();
            // the start moves and keeps the length
            click_strip_part(&mut app, zoom, start_up);
            assert_eq!(loop_state(&app), (4, 4, false), "zoom {zoom}");
            assert_eq!(app.panel.transport.loop_end, 7 * BAR);
            assert!(
                app.panel.events.len() > events,
                "zoom {zoom}: the player is told"
            );
            assert!(app.doc.modified, "zoom {zoom}: marked modified");
            click_strip_part(&mut app, zoom, start_down);
            assert_eq!(loop_state(&app), (3, 4, false), "zoom {zoom}");
            // the length changes the end
            click_strip_part(&mut app, zoom, len_up);
            assert_eq!(loop_state(&app), (3, 5, false), "zoom {zoom}");
            for _ in 0..8 {
                click_strip_part(&mut app, zoom, len_down);
            }
            assert_eq!(
                loop_state(&app),
                (3, 1, false),
                "zoom {zoom}: at least 1 bar"
            );
            // the start stops at bar 1
            for _ in 0..5 {
                click_strip_part(&mut app, zoom, start_down);
            }
            assert_eq!(loop_state(&app).0, 1, "zoom {zoom}: bar 1");
            // the lever: Loop on and off, as the panel's switch
            let events = app.panel.events.len();
            app.doc.modified = false;
            click_strip_part(&mut app, zoom, lever);
            assert!(app.panel.transport.looping, "zoom {zoom}: Loop on");
            assert!(
                app.panel.events.len() > events,
                "zoom {zoom}: the player is told"
            );
            assert!(app.doc.modified, "zoom {zoom}: marked modified");
            click_strip_part(&mut app, zoom, lever);
            assert!(!app.panel.transport.looping, "zoom {zoom}: Loop off");
        }
    }

    /// The loop's length stops at the end's limit, and in pattern mode the arrows do nothing
    /// (blank displays) while the lever still toggles Loop, as on the panel.
    #[test]
    fn the_loop_length_stops_at_the_limit_and_the_arrows_are_inert_in_pattern_mode() {
        let _look = crate::art::LookGuard::take();
        let (start_up, len_up, lever) = (26, 31, 33);
        let mut app = test_app();
        let t = &mut app.panel.transport;
        (t.song_mode, t.loop_start, t.loop_end) = (true, 0, BAR);
        // from the bar before the end's limit: the length stops there, as the panel's
        app.panel.transport.loop_start = 0;
        app.panel.transport.loop_end = 997 * BAR;
        for _ in 0..4 {
            click_strip_part(&mut app, 1.0, len_up);
        }
        assert_eq!(app.panel.transport.loop_end, 999 * BAR, "the last bar");
        assert_eq!(loop_state(&app), (1, 999, app.panel.transport.looping));
        // pattern mode: blank displays, the arrows change nothing, the lever works
        app.panel.set_switch("transport.mode", 0);
        assert_eq!(loop_state(&app).0, -1);
        let before = (app.panel.transport.loop_start, app.panel.transport.loop_end);
        let events = app.panel.events.len();
        click_strip_part(&mut app, 1.0, start_up);
        click_strip_part(&mut app, 1.0, len_up);
        assert_eq!(
            (app.panel.transport.loop_start, app.panel.transport.loop_end),
            before
        );
        assert_eq!(app.panel.events.len(), events, "nothing is sent");
        let on = app.panel.transport.looping;
        click_strip_part(&mut app, 1.0, lever);
        assert_eq!(app.panel.transport.looping, !on);
    }

    #[test]
    fn a_page_holds_the_cursor_or_the_followed_song_position() {
        let mut t = Tracker::default();
        let stopped = song_sheet(18, false, Some(0));
        assert_eq!(page_range(&t, &stopped), (0, 18 * 16));
        t.page_bars = Some(8);
        t.row = 8 * 16 + 3;
        assert_eq!(page_range(&t, &stopped), (8 * 16, 16 * 16));
        // the last page is short
        t.row = 17 * 16;
        assert_eq!(page_range(&t, &stopped), (16 * 16, 18 * 16));
        // playing and followed: the song position's page
        let playing = song_sheet(18, true, Some(5 * 16));
        assert_eq!(page_range(&t, &playing), (0, 8 * 16));
        t.follow = false;
        assert_eq!(page_range(&t, &playing), (16 * 16, 18 * 16));
        // the Pattern view has no pages
        let mut pattern = song_sheet(1, false, None);
        pattern.song = false;
        t.row = 3;
        assert_eq!(page_range(&t, &pattern), (0, 16));
    }

    // ---- the zoom (task-223) ------------------------------------------------------------------

    /// The zooms the tests take: the ZOOM's ends and 1x.
    const ZOOMS: [f32; 3] = [0.75, 1.0, 1.5];
    /// Where the zoomed part of the window is on the screen in the tests.
    const AT: egui::Pos2 = pos2(50.0, 40.0);

    /// A song of `bars` bars with patterns to show: every TB-303 step a note, the 808's BD on
    /// the beats, and one automation track.
    fn full_sheet(bars: i32, playing: bool, play_row: Option<i32>) -> Sheet {
        let mut sheet = song_sheet(bars, playing, play_row);
        let note = Step303 {
            rest: false,
            note: 5,
            ..Step303::default()
        };
        sheet.synth = [vec![[note; 16]; 32], vec![[Step303::default(); 16]; 32]];
        let mut drums = vec![0u8; 194 * 32];
        for step in (0..16).step_by(4) {
            drums[2 + 12 * step + 1] = 1;
        }
        sheet.drums = [drums, vec![0u8; 194 * 32]];
        sheet.auto.insert(
            (1, 3),
            vec![TrackEvent {
                tick: BAR,
                ctrl: 3,
                value: 9,
            }],
        );
        sheet
    }

    /// The position strip (through the app, as in the window) and the grid at `zoom`, in a room
    /// of `room` points at [`AT`] on the screen, for `frames` frames; `events` go into the last
    /// one. Gives what the last frame painted, in the screen's coordinates.
    #[allow(clippy::too_many_arguments)]
    fn zoom_frames(
        ctx: &egui::Context,
        app: &mut App,
        t: &mut Tracker,
        sheet: &Sheet,
        zoom: f32,
        room: egui::Vec2,
        frames: usize,
        events: Vec<egui::Event>,
    ) -> Vec<egui::Shape> {
        let shapes = zoom_frames_clipped(ctx, app, t, sheet, zoom, room, frames, events);
        shapes.into_iter().map(|c| c.shape).collect()
    }

    /// [`zoom_frames`] with each shape's clip rect.
    #[allow(clippy::too_many_arguments)]
    fn zoom_frames_clipped(
        ctx: &egui::Context,
        app: &mut App,
        t: &mut Tracker,
        sheet: &Sheet,
        zoom: f32,
        room: egui::Vec2,
        frames: usize,
        events: Vec<egui::Event>,
    ) -> Vec<egui::epaint::ClippedShape> {
        let mut shapes = Vec::new();
        for i in 0..frames {
            let time = ctx.input(|i| i.time) + 1.0 / 60.0;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1500.0, 1100.0))),
                time: Some(time),
                events: if i + 1 == frames {
                    events.clone()
                } else {
                    Vec::new()
                },
                ..Default::default()
            };
            let readout = Readout::of(&app.panel.transport);
            let app_cell = std::cell::RefCell::new(&mut *app);
            let mut edits = Vec::new();
            t.zoom = zoom;
            let mut out = ctx.run_ui(input, |ui| {
                // an area, as the window is: the wheel goes to the area under the pointer
                let area = egui::Area::new(Id::unique("test_tracker"))
                    .fixed_pos(AT)
                    .constrain(false)
                    .fade_in(false);
                area.show(ui.ctx(), |ui| {
                    let region = Rect::from_min_size(AT, room);
                    ui.scope_builder(egui::UiBuilder::new().max_rect(region), |ui| {
                        zoomed_strip(ui, zoom, 1, |ui| {
                            position_strip(
                                ui,
                                t,
                                readout,
                                |ui, part| strip_part(&mut app_cell.borrow_mut(), ui, "test", part),
                                |ui| {
                                    app_cell.borrow_mut().transport_buttons(
                                        ui,
                                        "test",
                                        TRANSPORT_SCALE,
                                    )
                                },
                            );
                        });
                        grid(ui, t, sheet, &mut edits);
                    });
                });
            });
            out.textures_delta.clear();
            shapes = out.shapes;
        }
        shapes
    }

    /// An app with the default settings (not the user's file).
    fn test_app() -> App {
        App::with_settings(crate::model::Panel::new(), None, Default::default())
    }

    /// The shapes in painting order, the ones a shape holds in its place.
    fn flat(shapes: Vec<egui::Shape>) -> Vec<egui::Shape> {
        let mut all = Vec::new();
        for s in shapes {
            match s {
                egui::Shape::Vec(v) => all.extend(flat(v)),
                egui::Shape::Noop => {}
                s => all.push(s),
            }
        }
        all
    }

    /// The screen rect of the cursor's cell (the CURSOR fill): there is one.
    #[track_caller]
    fn cursor_rect(shapes: &[egui::Shape]) -> Rect {
        let found: Vec<Rect> = shapes
            .iter()
            .filter_map(|s| match s {
                egui::Shape::Rect(r) if r.fill == CURSOR => Some(r.rect),
                _ => None,
            })
            .collect();
        assert_eq!(found.len(), 1, "one cursor: {found:?}");
        found[0]
    }

    /// The width of a grid character at 1x, as `grid` measures it.
    fn char_w(ctx: &egui::Context) -> f32 {
        ctx.fonts_mut(|f| {
            f.layout_no_wrap("0".into(), FontId::monospace(FONT), INK)
                .size()
                .x
        })
    }

    /// The strip and the grid laid out in the same room at 0.75x, 1x and 1.5x (the room on the
    /// screen times the zoom) paint the same shapes in the same order, each at its 1x place and
    /// size times the zoom from the zoomed part's corner: the rows, the columns, the head, the
    /// displays, the transport buttons, the cursor and the text scale together, so nothing
    /// overlaps or is cut off that is not at 1x. The text is laid out again at its size on the
    /// screen (sharp, task-209): its font is the 1x font times the zoom.
    #[test]
    fn the_strip_and_the_grid_scale_together_at_every_zoom() {
        let _look = crate::art::LookGuard::take();
        let sheet = full_sheet(8, false, Some(0));
        let room = vec2(900.0, 560.0);
        let mut painted = Vec::new();
        for zoom in ZOOMS {
            let ctx = egui::Context::default();
            let mut app = test_app();
            let mut t = Tracker {
                vu: true,
                ..Tracker::default()
            };
            // a half second of frames: the scroll bars open in an animation
            let shapes = zoom_frames(
                &ctx,
                &mut app,
                &mut t,
                &sheet,
                zoom,
                room * zoom,
                30,
                vec![],
            );
            // what shows of the strip and the grid: not the scroll bars (the window's, sized by
            // the zoom but placed by egui's own rounding; `the_scroll_bars_show_above_...`)
            let visuals = ctx.global_style().visuals.clone();
            let bar_fills = [visuals.extreme_bg_color, visuals.widgets.inactive.bg_fill];
            let seen = |s: &egui::Shape| match s {
                egui::Shape::Rect(r) => {
                    (r.fill.a() > 0 || r.brush.is_some() || r.stroke.color.a() > 0)
                        && !(r.brush.is_none() && bar_fills.contains(&r.fill))
                }
                egui::Shape::Mesh(m) => m.vertices.iter().any(|v| v.color.a() > 0),
                _ => true,
            };
            painted.push((
                zoom,
                flat(shapes).into_iter().filter(seen).collect::<Vec<_>>(),
            ));
        }
        let (_, one) = &painted[1];
        let texts = one
            .iter()
            .filter(|s| matches!(s, egui::Shape::Text(_)))
            .count();
        assert!(
            one.len() > 500 && texts > 200,
            "{} shapes, {texts} texts",
            one.len()
        );
        let images = |s: &[egui::Shape]| {
            s.iter()
                .filter(|s| matches!(s, egui::Shape::Rect(r) if r.brush.is_some()))
                .count()
        };
        // the 34 display cells, arrows and the Loop lever, the transport's buttons
        assert!(images(one) >= 38, "{}", images(one));
        for (zoom, shapes) in &painted {
            assert_eq!(shapes.len(), one.len(), "zoom {zoom}: the same shapes");
            // back to 1x about the zoomed part's corner
            let back =
                |r: Rect| Rect::from_min_max(AT + (r.min - AT) / *zoom, AT + (r.max - AT) / *zoom);
            for (i, (z, s)) in shapes.iter().zip(one).enumerate() {
                assert_eq!(
                    std::mem::discriminant(z),
                    std::mem::discriminant(s),
                    "zoom {zoom}: shape {i}"
                );
                if let (egui::Shape::Text(a), egui::Shape::Text(b)) = (z, s) {
                    // its 1x place (within a physical pixel: the layers start on one); its
                    // size within a pixel or two of the 1x layout
                    let pa = AT + (a.pos - AT) / *zoom;
                    let off = (pa - b.pos).abs().max_elem();
                    assert!(
                        off <= 1.0 / zoom + 0.01,
                        "zoom {zoom}: {:?}",
                        b.galley.text()
                    );
                    let size = a.galley.size() / *zoom;
                    assert!(
                        (size - b.galley.size()).length() < 2.0,
                        "zoom {zoom}: {:?} {size:?} {:?}",
                        b.galley.text(),
                        b.galley.size()
                    );
                    for (fa, fb) in a.galley.job.sections.iter().zip(&b.galley.job.sections) {
                        assert_eq!(
                            fa.format.font_id.size,
                            fb.format.font_id.size * zoom,
                            "zoom {zoom}: the glyphs of {:?} at their size on the screen",
                            b.galley.text()
                        );
                    }
                    continue;
                }
                let (a, b) = (back(z.visual_bounding_rect()), s.visual_bounding_rect());
                if !b.is_finite() {
                    // nothing to see (an empty shape)
                    assert!(!a.is_finite(), "zoom {zoom}: shape {i}");
                    continue;
                }
                // each side within a physical pixel on the screen (the layers start on a
                // pixel, and the parts' art lands on the pixels of its size)
                let px = 1.0 / zoom + 0.01;
                let off = (a.min - b.min).abs().max((a.max - b.max).abs()).max_elem();
                assert!(off <= px, "zoom {zoom}: shape {i}: {a:?} at 1x is {b:?}");
            }
        }
    }

    /// In the default window's room (its width on the screen, whatever the zoom), the position
    /// strip's displays, its transport buttons and Maximize and Full screen do not overlap and
    /// stay inside the room: at 1.5x the right end goes to a line of its own.
    #[test]
    fn the_strip_fits_the_default_window_at_every_zoom() {
        let _look = crate::art::LookGuard::take();
        let sheet = full_sheet(8, false, None);
        // the default window's 1120 points, less its margins and the cheeks
        let room = vec2(1120.0 - 2.0 * (crate::wood::WOOD_W + 8.0) - 12.0, 600.0);
        for zoom in ZOOMS {
            let ctx = egui::Context::default();
            let mut app = test_app();
            let mut t = Tracker::default();
            let shapes = flat(zoom_frames(
                &ctx,
                &mut app,
                &mut t,
                &sheet,
                zoom,
                room,
                3,
                vec![],
            ));
            let images: Vec<Rect> = shapes
                .iter()
                .filter_map(|s| match s {
                    egui::Shape::Rect(r) if r.brush.is_some() => Some(r.rect),
                    _ => None,
                })
                .collect();
            let (displays, transport) = images.split_at(34);
            let bound = |rs: &[Rect]| rs.iter().fold(Rect::NOTHING, |a, r| a.union(*r));
            let buttons: Vec<Rect> = shapes
                .iter()
                .filter_map(|s| match s {
                    egui::Shape::Text(t)
                        if ["Maximize", "Full screen"].contains(&t.galley.text()) =>
                    {
                        Some(s.visual_bounding_rect())
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(buttons.len(), 2, "zoom {zoom}");
            let right = bound(transport).union(bound(&buttons));
            for d in displays {
                assert!(!d.intersects(right), "zoom {zoom}: {d:?} under {right:?}");
            }
            // inside the room, the parts' art reaching a little beyond its control (its
            // bleed; the window has 8 points between the cheeks and the room)
            let region = Rect::from_min_size(AT, room).expand(3.0);
            for r in images.iter().chain(&buttons) {
                assert!(
                    r.min.x >= region.min.x && r.max.x <= region.max.x,
                    "zoom {zoom}: {r:?} out of {region:?}"
                );
            }
            // on a line of their own at 1.5x only
            let own_line = right.min.y > bound(displays).max.y;
            assert_eq!(own_line, zoom > 1.25, "zoom {zoom}");
        }
    }

    /// A click lands on the row, the column and the field under the pointer at every zoom; a
    /// click on a narrowed column's name opens it.
    #[test]
    fn clicks_land_on_the_row_column_and_field_at_every_zoom() {
        let _look = crate::art::LookGuard::take();
        let sheet = full_sheet(8, false, None);
        let room = vec2(900.0, 560.0);
        for zoom in ZOOMS {
            let ctx = egui::Context::default();
            let mut app = test_app();
            let mut t = Tracker::default();
            let room = room * zoom;
            let shapes = flat(zoom_frames(
                &ctx,
                &mut app,
                &mut t,
                &sheet,
                zoom,
                room,
                3,
                vec![],
            ));
            // the grid's corner on the screen, from the cursor on row 0's note (it starts on
            // the first TB-303's note: its rect starts 4 points into the cell, 1 down)
            let cw = char_w(&ctx);
            let (cols, _, _) = layout(&sheet, &t, cw);
            let x_of = |k: ColKey| cols.iter().find(|c| c.key == k).unwrap().x;
            let cursor = cursor_rect(&shapes);
            let o = cursor.min - vec2(4.0 + x_of(ColKey::Synth(0)), 1.0 + HEAD_H) * zoom;
            let click = |app: &mut App, t: &mut Tracker, at: egui::Pos2| {
                let press = |pressed| egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                };
                for events in [
                    vec![egui::Event::PointerMoved(at)],
                    vec![press(true)],
                    vec![press(false)],
                ] {
                    zoom_frames(&ctx, app, t, &sheet, zoom, room, 1, events);
                }
            };
            // row 5 of the second TB-303, on its slide (the sixth character)
            let x = x_of(ColKey::Synth(1)) + 5.0 + 5.5 * cw;
            click(&mut app, &mut t, o + vec2(x, HEAD_H + 5.5 * ROW_H) * zoom);
            assert_eq!(
                (t.row, t.col, t.sub),
                (5, ColKey::Synth(1), 2),
                "zoom {zoom}"
            );
            // row 21 of the 808's BD, near the cell's edge
            let x = x_of(ColKey::Drum(2, 1)) + DRUM_W - 2.0;
            click(&mut app, &mut t, o + vec2(x, HEAD_H + 21.9 * ROW_H) * zoom);
            assert_eq!(
                (t.row, t.col, t.sub),
                (21, ColKey::Drum(2, 1), 0),
                "zoom {zoom}"
            );
            // the 808's empty SD, narrowed: a click on its name keeps it open
            let k = ColKey::Drum(2, 2);
            assert!(cols.iter().any(|c| c.key == k && c.collapsed));
            let at = o + vec2(x_of(k) + COLLAPSED_W / 2.0, HEAD_H / 2.0) * zoom;
            click(&mut app, &mut t, at);
            assert!(t.pinned.contains(&k), "zoom {zoom}");
            // and the cursor is drawn where it was clicked
            let shapes = flat(zoom_frames(
                &ctx,
                &mut app,
                &mut t,
                &sheet,
                zoom,
                room,
                1,
                vec![],
            ));
            let cell = cursor_rect(&shapes);
            let want = o + vec2(x_of(ColKey::Drum(2, 1)) + 1.0, HEAD_H + 21.0 * ROW_H + 1.0) * zoom;
            assert!(
                (cell.min - want).length() < 0.01,
                "zoom {zoom}: {cell:?} {want:?}"
            );
            assert!((cell.height() - (ROW_H - 2.0) * zoom).abs() < 0.01);
        }
    }

    /// Scrolling at every zoom: the mouse wheel scrolls the same rows (the layer takes the
    /// wheel's points as its own), the cursor sent below the room is brought into it, and
    /// Follow keeps the playing row in the middle of the room.
    #[test]
    fn scrolling_and_follow_play_land_on_the_right_rows_at_every_zoom() {
        let _look = crate::art::LookGuard::take();
        let room = vec2(900.0, 560.0);
        for zoom in ZOOMS {
            let room = room * zoom;
            let region = Rect::from_min_size(AT, room);
            let ctx = egui::Context::default();
            let mut app = test_app();
            let sheet = full_sheet(32, false, None);
            let mut t = Tracker {
                row: 20,
                ..Tracker::default()
            };
            let shapes = flat(zoom_frames(
                &ctx,
                &mut app,
                &mut t,
                &sheet,
                zoom,
                room,
                3,
                vec![],
            ));
            let before = cursor_rect(&shapes);
            assert!(region.contains_rect(before), "zoom {zoom}: {before:?}");
            // the wheel: 10 rows' worth of points, over the grid
            let over = before.center();
            let wheel = vec![
                egui::Event::PointerMoved(over),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, -10.0 * ROW_H),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: egui::Modifiers::NONE,
                },
            ];
            zoom_frames(&ctx, &mut app, &mut t, &sheet, zoom, room, 1, wheel);
            let shapes = flat(zoom_frames(
                &ctx,
                &mut app,
                &mut t,
                &sheet,
                zoom,
                room,
                40,
                vec![],
            ));
            // the wheel's points on the screen, so 10 / zoom rows (within a physical pixel)
            let after = cursor_rect(&shapes);
            let moved = before.min.y - after.min.y;
            assert!(
                (moved - 10.0 * ROW_H).abs() <= 1.0,
                "zoom {zoom}: {moved} points"
            );
            assert_eq!(after.height(), before.height());

            // the cursor sent to row 300: brought into the room
            t.row = 300;
            t.scroll_to_cursor = true;
            let shapes = flat(zoom_frames(
                &ctx,
                &mut app,
                &mut t,
                &sheet,
                zoom,
                room,
                40,
                vec![],
            ));
            let cell = cursor_rect(&shapes);
            assert!(
                region.contains_rect(cell),
                "zoom {zoom}: {cell:?} in {region:?}"
            );

            // playing, followed: row 400 in the middle of the grid's rows
            let playing = full_sheet(32, true, Some(400));
            let shapes = flat(zoom_frames(
                &ctx,
                &mut app,
                &mut t,
                &playing,
                zoom,
                room,
                40,
                vec![],
            ));
            let bands: Vec<Rect> = shapes
                .iter()
                .filter_map(|s| match s {
                    egui::Shape::Rect(r) if r.fill == PLAY_ROW && r.rect.width() > 300.0 => {
                        Some(r.rect)
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(bands.len(), 1, "zoom {zoom}: {bands:?}");
            let band = bands[0];
            assert!((band.height() - ROW_H * zoom).abs() < 0.01, "zoom {zoom}");
            assert!(region.contains_rect(band), "zoom {zoom}: {band:?}");
            // in the middle of the rows under the head, within a row
            let center = (rows_top(&shapes, zoom) + region.max.y) / 2.0;
            assert!(
                (band.center().y - center).abs() <= ROW_H * zoom,
                "zoom {zoom}: the band {band:?}, the middle {center}"
            );
        }
    }

    /// A zoom change keeps the rows in sight: the scroll offset is scaled with the zoom, so the
    /// same rows stay at the top (zooming out, the cursor stays as many rows under the head),
    /// and the cursor is brought back in sight when zooming in would leave it out.
    #[test]
    fn a_zoom_change_keeps_the_same_rows_in_sight() {
        let _look = crate::art::LookGuard::take();
        let room = vec2(900.0, 560.0);
        let region = Rect::from_min_size(AT, room);
        let ctx = egui::Context::default();
        let mut app = test_app();
        let sheet = full_sheet(32, false, None);
        let mut t = Tracker {
            row: 200,
            scroll_to_cursor: true,
            ..Tracker::default()
        };
        let mut rows_down = Vec::new();
        for zoom in [1.0, 1.5, 0.75, 1.0] {
            // the scrolling is animated: a half second of frames
            let shapes = flat(zoom_frames(
                &ctx,
                &mut app,
                &mut t,
                &sheet,
                zoom,
                room,
                30,
                vec![],
            ));
            let cell = cursor_rect(&shapes);
            assert!(region.contains_rect(cell), "zoom {zoom}: {cell:?}");
            rows_down.push((cell.min.y - rows_top(&shapes, zoom)) / (ROW_H * zoom));
        }
        // 1.5x to 0.75x and 0.75x to 1x keep the top row
        assert!((rows_down[2] - rows_down[1]).abs() < 0.1, "{rows_down:?}");
        assert!((rows_down[3] - rows_down[2]).abs() < 0.1, "{rows_down:?}");
    }

    /// The grid's scroll bars show above the rows and take a drag, at 1x and zoomed (task-223
    /// review: the zoomed layer is drawn above the window's, where egui paints the bars): the
    /// bars are solid, in a room of their own at the right and the bottom edge, and nothing
    /// painted after a bar's handle shows in its room; dragging the vertical handle scrolls.
    #[test]
    fn the_scroll_bars_show_above_the_rows_and_take_a_drag() {
        let _look = crate::art::LookGuard::take();
        let style = egui::style::ScrollStyle::solid();
        for zoom in [1.0, 1.5] {
            // the bars' room, at the zoom
            let bar = (style.bar_inner_margin + style.bar_width + style.bar_outer_margin) * zoom;
            let room = vec2(900.0, 560.0) * zoom;
            let region = Rect::from_min_size(AT, room);
            let ctx = egui::Context::default();
            let handle_fill = ctx.global_style().visuals.widgets.inactive.bg_fill;
            let mut app = test_app();
            let sheet = full_sheet(32, false, None);
            let mut t = Tracker::default();
            // the bars open in an animation: a half second of frames
            let all = zoom_frames_clipped(&ctx, &mut app, &mut t, &sheet, zoom, room, 30, vec![]);
            // the shapes with their clip rects, in painting order
            let mut clipped = Vec::new();
            for c in all {
                for s in flat(vec![c.shape]) {
                    clipped.push((c.clip_rect, s));
                }
            }
            let shapes: Vec<egui::Shape> = clipped.iter().map(|(_, s)| s.clone()).collect();
            // the grid's top, within a pixel or two (egui rounds the bars' places)
            let top = rows_top(&shapes, zoom) - HEAD_H * zoom - 2.0;
            let rooms = [
                // the vertical bar's, then the horizontal one's
                Rect::from_min_max(
                    pos2(region.max.x - bar, top),
                    pos2(region.max.x, region.max.y - bar),
                ),
                Rect::from_min_max(
                    pos2(region.min.x, region.max.y - bar),
                    pos2(region.max.x - bar, region.max.y),
                ),
            ];
            let mut handles = Vec::new();
            for strip in rooms {
                // what shows of a shape in the bar's room
                let shown = |(clip, s): &(Rect, egui::Shape)| {
                    let r = s.visual_bounding_rect().intersect(*clip).intersect(strip);
                    r.is_positive().then_some(r)
                };
                let handle = clipped
                    .iter()
                    .rposition(|c| {
                        matches!(&c.1, egui::Shape::Rect(r)
                            if r.fill == handle_fill && strip.contains_rect(r.rect))
                    })
                    .unwrap_or_else(|| panic!("zoom {zoom}: a handle in {strip:?}"));
                for (i, c) in clipped.iter().enumerate().skip(handle + 1) {
                    assert!(
                        shown(c).is_none(),
                        "zoom {zoom}: shape {i} over the bar's room {strip:?}: {:?}",
                        c.1.visual_bounding_rect()
                    );
                }
                let egui::Shape::Rect(r) = &clipped[handle].1 else {
                    unreachable!()
                };
                handles.push(r.rect);
            }
            // drag the vertical handle down: the grid scrolls
            let from = handles[0].center();
            let to = from + vec2(0.0, 100.0);
            let button = |pos, pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            for events in [
                vec![egui::Event::PointerMoved(from)],
                vec![button(from, true)],
                vec![egui::Event::PointerMoved(from + vec2(0.0, 14.0))],
                vec![egui::Event::PointerMoved(to)],
                vec![button(to, false)],
                vec![],
            ] {
                zoom_frames(&ctx, &mut app, &mut t, &sheet, zoom, room, 1, events);
            }
            let offset = t.scrolled.expect("drawn").1;
            assert!(
                offset.y > 100.0,
                "zoom {zoom}: the grid scrolled by {offset:?}"
            );
            assert_eq!(
                t.row, 0,
                "zoom {zoom}: the drag is the bar's, not a click on a row"
            );
        }
    }

    /// The top of the grid's rows on the screen: the bottom of its head (the head's fill,
    /// `HEAD_BG`, `HEAD_H` high at the zoom).
    fn rows_top(shapes: &[egui::Shape], zoom: f32) -> f32 {
        shapes
            .iter()
            .filter_map(|s| match s {
                egui::Shape::Rect(r)
                    if r.fill == HEAD_BG && (r.rect.height() - HEAD_H * zoom).abs() < 0.01 =>
                {
                    Some(r.rect.max.y)
                }
                _ => None,
            })
            .next()
            .expect("the head")
    }

    /// Ctrl + mouse wheel: a notch (egui's zoom delta of e^0.2) is a step, smaller deltas add
    /// up, and the ends hold.
    #[test]
    fn ctrl_wheel_steps_the_zoom() {
        let mut t = Tracker::default();
        wheel_zoom(&mut t, 0.2f32.exp());
        assert_eq!(t.zoom, 1.25);
        wheel_zoom(&mut t, (-0.2f32).exp());
        assert_eq!(t.zoom, 1.0);
        for _ in 0..3 {
            wheel_zoom(&mut t, 0.06f32.exp());
        }
        assert_eq!(t.zoom, 1.25, "three small deltas make a step");
        for _ in 0..10 {
            wheel_zoom(&mut t, 0.2f32.exp());
        }
        assert_eq!(t.zoom, ZOOM_MAX);
        wheel_zoom(&mut t, 1.0);
        wheel_zoom(&mut t, f32::NAN);
        assert_eq!(t.zoom, ZOOM_MAX);
    }

    /// The app starts with the zoom the settings hold (`tracker_zoom`), 1x by default.
    #[test]
    fn the_app_restores_the_tracker_zoom() {
        let settings = crate::settings::Settings {
            tracker_zoom: 1.25,
            ..Default::default()
        };
        let app = App::with_settings(crate::model::Panel::new(), None, settings);
        assert_eq!(app.tracker.zoom, 1.25);
        let app = App::with_settings(crate::model::Panel::new(), None, Default::default());
        assert_eq!(app.tracker.zoom, 1.0);
    }

    /// The app starts with the VU mode the settings hold (`tracker_vu_mode`), peak by default.
    #[test]
    fn the_app_restores_the_tracker_vu_mode() {
        let settings = crate::settings::Settings {
            tracker_vu_mode: VuMode::Avg,
            ..Default::default()
        };
        let app = App::with_settings(crate::model::Panel::new(), None, settings);
        assert_eq!(app.tracker.vu_mode, VuMode::Avg);
        let app = App::with_settings(crate::model::Panel::new(), None, Default::default());
        assert_eq!(app.tracker.vu_mode, VuMode::Peak);
    }
}
