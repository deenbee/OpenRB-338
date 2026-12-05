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
const SLIDE: Color32 = Color32::from_rgb(0x4c, 0xa8, 0xe8);
const HIT: Color32 = Color32::from_rgb(0xd8, 0x72, 0x35);
const FLAM: Color32 = Color32::from_rgb(0x42, 0xb5, 0x78);
const VALUE: Color32 = Color32::from_rgb(0x6c, 0xd8, 0xc8);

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
    /// Columns opened by a click on their name although they hold nothing.
    pub pinned: HashSet<ColKey>,
    /// The grid has the keyboard: the panel's keys are off.
    pub has_keys: bool,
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
            pinned: HashSet::new(),
            has_keys: false,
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
    view_pats: [u8; 4],
    init_pat: [u8; 4],
    pat_changes: [Vec<(i32, u8)>; 4],
    init_on: [bool; 4],
    on_changes: [Vec<(i32, bool)>; 4],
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
        groups.push(Group {
            name: Device::from_id(track as u8).map_or("?", |d| d.name()),
            color: group_color(track),
            x0,
            x1: x,
            first,
        });
        x += GROUP_GAP;
    }
    (cols, groups, x)
}

impl App {
    /// Opens ORB-TKR (the View follows the transport: song mode shows the song).
    pub(crate) fn open_tracker(&mut self) {
        if !self.tracker.open {
            self.tracker.serial += 1;
            self.tracker.view = if self.panel.transport.song_mode {
                TrackerView::Song
            } else {
                TrackerView::Pattern
            };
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
        Some(Sheet {
            song,
            rows: if song { bars * 16 } else { 16 },
            playing,
            play_row: (song && t.song_mode).then_some(t.position / STEP_TICKS),
            play_steps: if playing && !song {
                [
                    self.panel.playing_step303[0],
                    self.panel.playing_step303[1],
                    self.panel.playing_step808,
                    self.panel.playing_step909,
                ]
            } else {
                [None; 4]
            },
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
        let Some(sheet) = self.tracker_sheet(t.view) else {
            self.tracker = t;
            return;
        };
        let mut edits = Vec::new();
        let mut open = true;
        let shown = egui::Window::new("ORB-TKR")
            .id(Id::unique(("orb_tkr", t.serial)))
            .open(&mut open)
            .default_pos(ctx.content_rect().center() - vec2(560.0, 330.0))
            .default_size(vec2(1120.0, 660.0))
            .min_size(vec2(640.0, 360.0))
            .resizable(true)
            .show(ctx, |ui| {
                crate::wood::cheeks(ui, |ui| {
                    toolbar(ui, &mut t, &sheet);
                    grid(ui, &mut t, &sheet, &mut edits);
                })
            });
        // a press outside the window takes the keyboard back to the panel
        if let Some(shown) = shown {
            let r = shown.response.rect;
            let outside = ctx.input(|i| {
                i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !r.contains(p))
            });
            if outside {
                ctx.memory_mut(|m| m.surrender_focus(t.grid_id()));
                t.has_keys = false;
            }
        }
        if !open {
            t.open = false;
            t.has_keys = false;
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

// ---- the window's parts ---------------------------------------------------------------------

fn toolbar(ui: &mut Ui, t: &mut Tracker, sheet: &Sheet) {
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("ORB-TKR")
                .monospace()
                .strong()
                .size(18.0)
                .color(AMBER),
        );
        ui.separator();
        let before = t.view;
        ui.selectable_value(&mut t.view, TrackerView::Song, "Song");
        ui.selectable_value(&mut t.view, TrackerView::Pattern, "Pattern");
        if t.view != before {
            t.row = 0;
            t.typed = None;
            if t.view == TrackerView::Pattern && matches!(t.col, ColKey::Auto(..)) {
                t.col = ColKey::Synth(0);
                t.sub = 0;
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
    });
    if sheet.song {
        page_bar(ui, t, sheet);
    }
    let pos = if sheet.song {
        format!("Bar {} step {:02}", t.row / 16 + 1, t.row % 16 + 1)
    } else {
        format!("Step {:02}", t.row + 1)
    };
    let what = match t.col {
        ColKey::Pat(r) | ColKey::Drum(r, _) => format!(
            "{} pattern {}",
            ROW_DEVICES[r].name(),
            behavior::pattern_label(sheet.pattern(r, t.row))
        ),
        ColKey::Synth(s) => format!(
            "{} pattern {}",
            ROW_DEVICES[s].name(),
            behavior::pattern_label(sheet.pattern(s, t.row))
        ),
        ColKey::Auto(track, ctrl) => format!(
            "{} {} (0..{})",
            Device::from_id(track as u8).map_or("?", |d| d.name()),
            rbs::controller_name(track, ctrl).unwrap_or_else(|| format!("controller {ctrl}")),
            value_max(track, ctrl)
        ),
    };
    ui.label(
        RichText::new(format!(
            "{pos}  ·  {what}   —   notes Z..M / Q..I, [ ] octave, . or Del clears, Space \
             toggles, 0..9 values, A..D + 1..8 patterns, +/- steps, Tab next device"
        ))
        .size(11.0)
        .color(INK_DIM),
    );
    ui.add_space(2.0);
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

fn grid(ui: &mut Ui, t: &mut Tracker, sheet: &Sheet, edits: &mut Vec<Edit>) {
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
    egui::ScrollArea::both()
        .id_salt(("orb_tkr_scroll", t.serial))
        .auto_shrink([false, false])
        .show_viewport(ui, |ui, viewport| {
            let (rect, _) = ui.allocate_exact_size(total, Sense::hover());
            let resp = ui.interact(rect, t.grid_id(), Sense::click());
            let vis = viewport.translate(rect.min.to_vec2());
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
            if t.scroll_to_cursor {
                t.scroll_to_cursor = false;
                if let Some(c) = cols.iter().find(|c| c.key == t.col) {
                    let r = row_rect(t.row);
                    let cell = Rect::from_min_max(
                        pos2(o.x + c.x - ROWNUM_W - 4.0, r.min.y - HEAD_H),
                        pos2(o.x + c.x + c.w + 4.0, r.max.y + ROW_H),
                    );
                    ui.scroll_to_rect(cell, None);
                }
            }
            if let Some(play) = sheet.play_row.filter(|_| t.follow && sheet.playing) {
                if t.followed_row != Some(play) {
                    t.followed_row = Some(play);
                    let r = row_rect(play);
                    let r = Rect::from_min_max(
                        pos2(vis.min.x, r.min.y - HEAD_H),
                        pos2(vis.min.x + 1.0, r.max.y),
                    );
                    ui.scroll_to_rect(r, Some(Align::Center));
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
        });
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
        let tx = band.min.x.max(vis.min.x + ROWNUM_W) + 5.0;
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
            view_pats: [0; 4],
            init_pat: [0; 4],
            pat_changes: Default::default(),
            init_on: [true; 4],
            on_changes: Default::default(),
            synth: [Vec::new(), Vec::new()],
            lens: [[16; 32]; 4],
            drums: [Vec::new(), Vec::new()],
            auto: HashMap::new(),
        }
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
}
