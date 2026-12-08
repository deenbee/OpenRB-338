//! Note editor (piano roll) for TB-303 I and TB-303 II.
//!
//! Visualizes and edits 16-step TB-303 patterns across all 37 playable semitones (C1 to C4).
//! Formats are 100% standard RBS 4.2 with Step303 fields (note, slide, accent, up, down, rest).
//! Active notes are Reason-style red (short or extended long slide notes), and slide-only rest
//! steps are shown in gray.

use arboard::Clipboard;
use eframe::egui::{
    self, Color32, Context, Id, PointerButton, Pos2, Rect, RichText, ScrollArea, Sense, Stroke, Ui,
    Vec2, Window,
};

use crate::app::App;
use crate::behavior::pattern_label;
use crate::model::{BAR, Event, Step303};
use crate::palette::INK_DIM;

/// Active editing tool in the piano roll.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolMode {
    /// Arrow / Select tool: double click to add note, double click note to toggle slide,
    /// right-click note to delete, click/drag to place/move.
    Arrow,
    /// Pencil tool: click/drag to write notes.
    Pencil,
    /// Eraser tool: click/drag to delete notes.
    Eraser,
}

/// State of an open TB-303 Piano Roll window.
#[derive(Clone, Debug)]
pub struct Tb303PianoRollEditor {
    /// 0 for TB-303 I, 1 for TB-303 II.
    pub synth: usize,
    /// Unique serial for egui window ID.
    pub serial: u32,
    /// Current tool mode.
    pub tool: ToolMode,
    /// Pattern being edited (0..=31). None follows song position or panel pattern.
    pub pattern_override: Option<u8>,
    /// Last song bar seen for transport tracking.
    pub last_song_bar: i32,
    /// Pitch that was last dragged with Arrow tool: (step, pitch).
    pub drag_start: Option<(usize, u8)>,
    /// Whether edited notes are auditioned.
    pub auto_play: bool,
    /// The last step and pitch auditioned during a drag.
    pub last_auto_play: Option<(usize, u8)>,
    /// Whether this editor has copied a compatible piano roll pattern.
    pub clipboard_has: bool,
    /// The settings of the Random button.
    pub random: RandomSettings,
    /// The state of the Random button's generator.
    pub rng: Rng,
}

impl Tb303PianoRollEditor {
    pub fn new(synth: usize, serial: u32) -> Self {
        Self {
            synth,
            serial,
            tool: ToolMode::Arrow,
            pattern_override: None,
            last_song_bar: 1,
            drag_start: None,
            auto_play: false,
            last_auto_play: None,
            clipboard_has: false,
            random: RandomSettings::default(),
            rng: Rng::from_time(serial as u64 ^ ((synth as u64) << 32)),
        }
    }
}

/// The scales the Random button picks its notes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scale {
    Chromatic,
    Major,
    Minor,
    MinorPentatonic,
    Phrygian,
}

impl Scale {
    pub const ALL: [Scale; 5] = [
        Scale::Chromatic,
        Scale::Major,
        Scale::Minor,
        Scale::MinorPentatonic,
        Scale::Phrygian,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Scale::Chromatic => "Chromatic",
            Scale::Major => "Major",
            Scale::Minor => "Minor",
            Scale::MinorPentatonic => "Minor pent.",
            Scale::Phrygian => "Phrygian",
        }
    }

    /// The semitones above the root that belong to the scale.
    fn degrees(self) -> &'static [u8] {
        match self {
            Scale::Chromatic => &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
            Scale::Major => &[0, 2, 4, 5, 7, 9, 11],
            Scale::Minor => &[0, 2, 3, 5, 7, 8, 10],
            Scale::MinorPentatonic => &[0, 3, 5, 7, 10],
            Scale::Phrygian => &[0, 1, 3, 5, 7, 8, 10],
        }
    }

    /// Whether `pitch` (0..=36) is in the scale built on `root` (0..12, C to B).
    pub fn contains(self, root: u8, pitch: u8) -> bool {
        let degree = (pitch + 12 - root % 12) % 12;
        self.degrees().contains(&degree)
    }
}

/// What the Random button generates, in the manner of a step sequencer's random function: each
/// step of the pattern's length is drawn as a note, a slide rest or a rest, with its accent and
/// slide, by percentages.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RandomSettings {
    /// The share of steps that play a note (0..=100).
    pub notes: u8,
    /// The share of notes with an accent (0..=100).
    pub accent: u8,
    /// The share of notes with a slide into the next step (0..=100).
    pub slide: u8,
    /// The share of the steps that do not play a note that are slide rests, which hold the
    /// previous note instead of a silence (0..=100).
    pub slide_rest: u8,
    /// The lowest pitch drawn (0..=36, C1 to C4).
    pub low: u8,
    /// The highest pitch drawn (0..=36, at least `low`).
    pub high: u8,
    pub scale: Scale,
    /// The scale's root (0..12, C to B).
    pub root: u8,
}

impl Default for RandomSettings {
    fn default() -> Self {
        Self {
            notes: 75,
            accent: 25,
            slide: 20,
            slide_rest: 15,
            low: 12,
            high: 24,
            scale: Scale::Minor,
            root: 0,
        }
    }
}

/// A small generator (SplitMix64): the Random button needs variety, not quality.
#[derive(Clone, Copy, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    /// Seeded from the clock, mixed with `salt`.
    pub fn from_time(salt: u64) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        Self(nanos ^ salt.wrapping_mul(0x9e37_79b9_7f4a_7c15))
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// A number in `0..n` (`n` > 0).
    pub fn below(&mut self, n: u32) -> u32 {
        (((self.next_u64() >> 32) * n as u64) >> 32) as u32
    }

    /// True `percent` times out of 100.
    pub fn chance(&mut self, percent: u8) -> bool {
        self.below(100) < percent.min(100) as u32
    }
}

/// One generated step: the pitch (0..=36) and the flags `set_tb303_step` takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RandomStep {
    pub pitch: u8,
    pub slide: bool,
    pub accent: bool,
    pub rest: bool,
}

/// Draws the first `len` steps (1..=16) of a pattern. The pitches stay in 0..=36 and in the
/// scale; a rest is a cleared step (pitch C2, no flags); a slide rest has no accent and slides on,
/// as the editor draws it in gray; a step that does not play a note never carries an accent.
pub fn random_steps(settings: &RandomSettings, len: usize, rng: &mut Rng) -> Vec<RandomStep> {
    let top = TOTAL_PITCHES - 1;
    let low = settings.low.min(top);
    let high = settings.high.clamp(low, top);
    let mut pitches: Vec<u8> = (low..=high)
        .filter(|&p| settings.scale.contains(settings.root, p))
        .collect();
    if pitches.is_empty() {
        // a range too narrow for the scale: every pitch of the range
        pitches = (low..=high).collect();
    }
    let pitch = |rng: &mut Rng| pitches[rng.below(pitches.len() as u32) as usize];
    (0..len.clamp(1, 16))
        .map(|_| {
            if rng.chance(settings.notes) {
                RandomStep {
                    pitch: pitch(rng),
                    slide: rng.chance(settings.slide),
                    accent: rng.chance(settings.accent),
                    rest: false,
                }
            } else if rng.chance(settings.slide_rest) {
                RandomStep {
                    pitch: pitch(rng),
                    slide: true,
                    accent: false,
                    rest: true,
                }
            } else {
                RandomStep {
                    pitch: 12,
                    slide: false,
                    accent: false,
                    rest: true,
                }
            }
        })
        .collect()
}

/// Total playable semitones on TB-303: 0 (C1, down) to 36 (C4, up).
pub const TOTAL_PITCHES: u8 = 37;

/// Reason-style red for active notes.
pub const NOTE_RED: Color32 = Color32::from_rgb(0xdc, 0x35, 0x45);
pub const NOTE_RED_ACCENT: Color32 = Color32::from_rgb(0xff, 0x4d, 0x5a);
pub const NOTE_RED_BORDER: Color32 = Color32::from_rgb(0xff, 0x85, 0x90);

/// Gray for slide-only inactive notes (slide=true, rest=true).
pub const NOTE_GRAY: Color32 = Color32::from_rgb(0x6c, 0x75, 0x7d);
pub const NOTE_GRAY_BORDER: Color32 = Color32::from_rgb(0x9a, 0xa0, 0xa6);

/// Converts a Step303 note & octave flags to pitch index (0..=36).
pub fn step_to_pitch(step: &Step303) -> u8 {
    let semis = step.note as i32 + if step.up { 12 } else { 0 } - if step.down { 12 } else { 0 };
    (semis + 12).clamp(0, (TOTAL_PITCHES - 1) as i32) as u8
}

/// Converts a pitch index (0..=36) to (note 0..12, down, up).
pub fn pitch_to_step(pitch: u8) -> (u8, bool, bool) {
    let p = pitch.min(TOTAL_PITCHES - 1);
    if p < 12 {
        (p, true, false)
    } else if p <= 24 {
        (p - 12, false, false)
    } else {
        (p - 24, false, true)
    }
}

/// Musical note label for pitch 0..=36.
pub fn pitch_name(pitch: u8) -> &'static str {
    const NAMES: [&str; 37] = [
        "C1", "C#1", "D1", "D#1", "E1", "F1", "F#1", "G1", "G#1", "A1", "A#1", "B1", "C2", "C#2",
        "D2", "D#2", "E2", "F2", "F#2", "G2", "G#2", "A2", "A#2", "B2", "C3", "C#3", "D3", "D#3",
        "E3", "F3", "F#3", "G3", "G#3", "A3", "A#3", "B3", "C4",
    ];
    NAMES.get(pitch as usize).copied().unwrap_or("?")
}

/// A drop-down list of the pitches of `range` (0..=36) by name.
fn pitch_combo(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    pitch: &mut u8,
    range: std::ops::RangeInclusive<u8>,
) {
    egui::ComboBox::from_id_salt(id)
        .width(48.0)
        .selected_text(pitch_name(*pitch))
        .show_ui(ui, |ui| {
            for p in range {
                ui.selectable_value(pitch, p, pitch_name(p));
            }
        });
}

/// True if pitch is a black key (sharp / accidental).
pub fn is_black_key(pitch: u8) -> bool {
    const BLACK: [bool; 12] = [
        false, true, false, true, false, false, true, false, true, false, true, false,
    ];
    BLACK[(pitch % 12) as usize]
}

impl App {
    /// Opens the TB-303 Piano Roll editor window for `synth` (0 or 1).
    pub(crate) fn open_tb303_editor(&mut self, synth: usize) {
        if synth >= 2 {
            return;
        }
        self.tb303_editor_serial[synth] += 1;
        let mut editor = Tb303PianoRollEditor::new(synth, self.tb303_editor_serial[synth]);
        editor.auto_play = if synth == 0 {
            self.settings.tb303_auto_play_1
        } else {
            self.settings.tb303_auto_play_2
        };
        self.tb303_editor[synth] = Some(editor);
    }

    /// Renders open TB-303 piano roll editor windows.
    pub(crate) fn tb303_editor_ui(&mut self, ctx: &Context) {
        for synth in 0..2 {
            let Some(mut editor) = self.tb303_editor[synth].clone() else {
                continue;
            };
            let mut open = true;
            let title = if synth == 0 {
                "TB-303 I - Note Editor (Piano Roll)"
            } else {
                "TB-303 II - Note Editor (Piano Roll)"
            };

            // 540: the Random row under the top bar
            let win_size = Vec2::new(760.0, 540.0);
            let win_pos = egui::Pos2::new(
                ctx.content_rect().center().x - win_size.x / 2.0 - 120.0,
                ctx.content_rect().center().y - win_size.y / 2.0,
            );
            Window::new(title)
                .id(Id::unique(("tb303_editor_window", synth, editor.serial)))
                .open(&mut open)
                .default_pos(win_pos)
                .default_size(win_size)
                .min_size(Vec2::new(580.0, 400.0))
                .max_size(egui::vec2(ctx.content_rect().size().x - 16.0, 540.0))
                .resizable(true)
                .show(ctx, |ui| {
                    crate::wood::cheeks(ui, |ui| self.tb303_editor_content(ui, &mut editor));
                });

            if !open {
                self.tb303_editor[synth] = None;
            } else {
                self.tb303_editor[synth] = Some(editor);
            }
        }
    }

    /// Resolves the pattern (0..31) currently displayed in the piano roll editor.
    fn resolve_editor_pattern(&self, editor: &Tb303PianoRollEditor) -> u8 {
        if let Some(p) = editor.pattern_override {
            return p.min(31);
        }
        let song_mode = self.panel.transport.song_mode;
        let synth = editor.synth;
        if song_mode {
            let bar = self.panel.transport.position / BAR + 1;
            let default_pat = self.panel.pattern_automation[synth]
                .get(&1)
                .copied()
                .unwrap_or(1);
            let mut best: Option<(i32, u8)> = None;
            for (&b, &p) in &self.panel.pattern_automation[synth] {
                if b <= bar {
                    if let Some((best_b, _)) = best {
                        if b > best_b {
                            best = Some((b, p));
                        }
                    } else {
                        best = Some((b, p));
                    }
                }
            }
            let pat_1based = best.map(|(_, p)| p).unwrap_or(default_pat);
            pat_1based.saturating_sub(1).min(31)
        } else {
            self.panel.rows[synth].pattern.min(31)
        }
    }

    /// Sets all fields of a single TB-303 step.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn set_tb303_step(
        &mut self,
        synth: usize,
        pattern: usize,
        step: usize,
        pitch: u8,
        slide: bool,
        accent: bool,
        rest: bool,
    ) {
        if synth >= 2 || pattern >= 32 || step >= 16 {
            return;
        }
        let (note, down, up) = pitch_to_step(pitch);
        let s = &mut self.panel.synth[synth].patterns[pattern][step];
        let note_diff = s.note != note;
        let down_diff = s.down != down;
        let up_diff = s.up != up;
        let slide_diff = s.slide != slide;
        let accent_diff = s.accent != accent;
        let rest_diff = s.rest != rest;

        s.note = note;
        s.down = down;
        s.up = up;
        s.slide = slide;
        s.accent = accent;
        s.rest = rest;

        let p = pattern as u8;
        if note_diff {
            self.panel.emit(Event::Step303 {
                synth,
                pattern: p,
                step,
                field: 0,
                value: note,
            });
        }
        if slide_diff {
            self.panel.emit(Event::Step303 {
                synth,
                pattern: p,
                step,
                field: 1,
                value: slide as u8,
            });
        }
        if accent_diff {
            self.panel.emit(Event::Step303 {
                synth,
                pattern: p,
                step,
                field: 2,
                value: accent as u8,
            });
        }
        if up_diff {
            self.panel.emit(Event::Step303 {
                synth,
                pattern: p,
                step,
                field: 3,
                value: up as u8,
            });
        }
        if down_diff {
            self.panel.emit(Event::Step303 {
                synth,
                pattern: p,
                step,
                field: 4,
                value: down as u8,
            });
        }
        if rest_diff {
            self.panel.emit(Event::Step303 {
                synth,
                pattern: p,
                step,
                field: 5,
                value: rest as u8,
            });
        }
        self.doc.modified = true;
    }

    /// Sets slide flag on a TB-303 step.
    pub(crate) fn set_tb303_step_slide(
        &mut self,
        synth: usize,
        pattern: usize,
        step: usize,
        slide: bool,
    ) {
        if synth >= 2 || pattern >= 32 || step >= 16 {
            return;
        }
        let s = &mut self.panel.synth[synth].patterns[pattern][step];
        if s.slide != slide {
            s.slide = slide;
            self.panel.emit(Event::Step303 {
                synth,
                pattern: pattern as u8,
                step,
                field: 1,
                value: slide as u8,
            });
            self.doc.modified = true;
        }
    }

    /// Sets accent flag on a TB-303 step.
    pub(crate) fn set_tb303_step_accent(
        &mut self,
        synth: usize,
        pattern: usize,
        step: usize,
        accent: bool,
    ) {
        if synth >= 2 || pattern >= 32 || step >= 16 {
            return;
        }
        let s = &mut self.panel.synth[synth].patterns[pattern][step];
        if s.accent != accent {
            s.accent = accent;
            self.panel.emit(Event::Step303 {
                synth,
                pattern: pattern as u8,
                step,
                field: 2,
                value: accent as u8,
            });
            self.doc.modified = true;
        }
    }

    /// Sets rest flag on a TB-303 step.
    pub(crate) fn set_tb303_step_rest(
        &mut self,
        synth: usize,
        pattern: usize,
        step: usize,
        rest: bool,
    ) {
        if synth >= 2 || pattern >= 32 || step >= 16 {
            return;
        }
        let s = &mut self.panel.synth[synth].patterns[pattern][step];
        if s.rest != rest {
            s.rest = rest;
            self.panel.emit(Event::Step303 {
                synth,
                pattern: pattern as u8,
                step,
                field: 5,
                value: rest as u8,
            });
            self.doc.modified = true;
        }
    }

    /// Clears all 16 steps of a pattern to rest.
    pub(crate) fn clear_tb303_pattern(&mut self, synth: usize, pattern: usize) {
        if synth >= 2 || pattern >= 32 {
            return;
        }
        for s in 0..16 {
            self.set_tb303_step(synth, pattern, s, 12, false, false, true);
        }
    }

    /// Fills the steps of a pattern's length with random notes, accents, slides and slide rests;
    /// the steps past the length keep what they hold.
    pub(crate) fn randomize_tb303_pattern(
        &mut self,
        synth: usize,
        pattern: usize,
        settings: &RandomSettings,
        rng: &mut Rng,
    ) {
        if synth >= 2 || pattern >= 32 {
            return;
        }
        let len = self.panel.rows[synth].len[pattern].clamp(1, 16) as usize;
        for (s, st) in random_steps(settings, len, rng).into_iter().enumerate() {
            self.set_tb303_step(synth, pattern, s, st.pitch, st.slide, st.accent, st.rest);
        }
    }

    /// Transposes all active notes in a pattern by `octaves` (-1 or +1).
    pub(crate) fn transpose_tb303_pattern(&mut self, synth: usize, pattern: usize, octaves: i32) {
        if synth >= 2 || pattern >= 32 {
            return;
        }
        for s in 0..16 {
            let st = self.panel.synth[synth].patterns[pattern][s];
            if !st.rest || st.slide {
                let current_pitch = step_to_pitch(&st);
                let new_pitch = (current_pitch as i32 + octaves * 12).clamp(0, 36) as u8;
                self.set_tb303_step(synth, pattern, s, new_pitch, st.slide, st.accent, st.rest);
            }
        }
    }

    /// Draws the content inside the piano roll window.
    fn tb303_editor_content(&mut self, ui: &mut Ui, editor: &mut Tb303PianoRollEditor) {
        let synth = editor.synth;
        let song_mode = self.panel.transport.song_mode;
        let current_bar = self.panel.transport.position / BAR + 1;
        if song_mode && current_bar != editor.last_song_bar {
            editor.last_song_bar = current_bar;
        }

        let pattern = self.resolve_editor_pattern(editor) as usize;

        // --- Top Bar ---
        let mut auto_play_changed = false;
        ui.horizontal(|ui| {
            let synth_label = if synth == 0 { "TB-303 I" } else { "TB-303 II" };
            ui.heading(RichText::new(synth_label).color(Color32::from_rgb(0xe0, 0xe5, 0xec)));

            ui.separator();

            // Pattern indicator and selector
            ui.label(RichText::new("Pattern:").color(INK_DIM));
            let pat_str = pattern_label(pattern as u8);
            egui::ComboBox::from_id_salt(("tb303_editor_pat_combo", synth, editor.serial))
                .selected_text(RichText::new(&pat_str).strong())
                .show_ui(ui, |ui| {
                    for p in 0..32u8 {
                        let label = pattern_label(p);
                        let is_sel = pattern == p as usize;
                        if ui.selectable_label(is_sel, label).clicked() {
                            editor.pattern_override = Some(p);
                            if !song_mode {
                                self.panel.rows[synth].pattern = p;
                                self.panel.emit(Event::Pattern {
                                    row: synth,
                                    pattern: p,
                                });
                            }
                        }
                    }
                });

            if editor.pattern_override.is_some() && song_mode && ui.button("Sync to Song").clicked()
            {
                editor.pattern_override = None;
            }

            ui.separator();
            ui.label(RichText::new("Steps:").color(INK_DIM));
            self.pattern_steps_control(
                ui,
                ("tb303_editor", synth, editor.serial),
                synth,
                pattern as u8,
            );
            let mut shuffle = self.panel.rows[synth].shuffle[pattern];
            if ui.checkbox(&mut shuffle, "Shuffle").changed() {
                self.panel
                    .set_pattern_shuffle(synth, pattern as u8, shuffle);
            }

            // Song position display and arrows (only in Song mode)
            if song_mode {
                ui.separator();
                ui.label(RichText::new("Song position:").color(INK_DIM));
                self.transport_bar_control(ui, ("tb303_editor", synth, editor.serial));
                ui.label(format!("(Bar {current_bar})"));
            }

            ui.separator();

            if ui.button("Copy").clicked() {
                self.tb303_copy(synth, pattern as u8, editor);
            }
            let paste = ui.add_enabled(editor.clipboard_has, egui::Button::new("Paste"));
            if paste.clicked() {
                self.tb303_paste(synth, pattern as u8);
            }

            ui.separator();

            // Tools: Arrow, Pencil, Eraser
            ui.label(RichText::new("Tools:").color(INK_DIM));
            let arrow_sel = editor.tool == ToolMode::Arrow;
            if ui
                .selectable_label(arrow_sel, "⬈ Arrow")
                .on_hover_text(
                    "Arrow tool: double-click to add note / toggle slide, right-click to delete",
                )
                .clicked()
            {
                editor.tool = ToolMode::Arrow;
            }

            let pencil_sel = editor.tool == ToolMode::Pencil;
            if ui
                .selectable_label(pencil_sel, "✎ Pencil")
                .on_hover_text("Pencil tool: click/drag to write notes")
                .clicked()
            {
                editor.tool = ToolMode::Pencil;
            }

            let eraser_sel = editor.tool == ToolMode::Eraser;
            if ui
                .selectable_label(eraser_sel, "⌫ Eraser")
                .on_hover_text("Eraser tool: click/drag to delete notes")
                .clicked()
            {
                editor.tool = ToolMode::Eraser;
            }

            ui.separator();

            // Utility buttons
            if ui
                .button("-1 Oct")
                .on_hover_text("Transpose pattern down 1 octave")
                .clicked()
            {
                self.transpose_tb303_pattern(synth, pattern, -1);
            }
            if ui
                .button("+1 Oct")
                .on_hover_text("Transpose pattern up 1 octave")
                .clicked()
            {
                self.transpose_tb303_pattern(synth, pattern, 1);
            }
            if ui
                .button("Clear")
                .on_hover_text("Clear all steps in pattern")
                .clicked()
            {
                self.clear_tb303_pattern(synth, pattern);
            }

            ui.separator();
            auto_play_changed = ui.checkbox(&mut editor.auto_play, "Auto play").changed();
        });
        if auto_play_changed {
            if synth == 0 {
                self.settings.tb303_auto_play_1 = editor.auto_play;
            } else {
                self.settings.tb303_auto_play_2 = editor.auto_play;
            }
            if let Err(e) = self.settings.save() {
                self.fail(e);
            }
        }

        // --- Random: the pattern's steps drawn by percentages, in a range and a scale ---
        let mut randomize = false;
        ui.horizontal(|ui| {
            let r = &mut editor.random;
            if ui
                .button("🎲 Random")
                .on_hover_text(format!(
                    "Fill the pattern's {} steps with random notes, accents and slides",
                    self.panel.rows[synth].len[pattern].clamp(1, 16)
                ))
                .clicked()
            {
                randomize = true;
            }
            for (label, value, hover) in [
                ("Notes", &mut r.notes, "Share of steps that play a note"),
                ("Accent", &mut r.accent, "Share of notes with an accent"),
                (
                    "Slide",
                    &mut r.slide,
                    "Share of notes that slide into the next step",
                ),
                (
                    "Slide rest",
                    &mut r.slide_rest,
                    "Share of the silent steps that are slide rests (gray), holding the note",
                ),
            ] {
                ui.label(RichText::new(label).color(INK_DIM));
                ui.add(
                    egui::DragValue::new(value)
                        .range(0..=100)
                        .suffix("%")
                        .speed(0.5),
                )
                .on_hover_text(hover);
            }
            ui.separator();
            ui.label(RichText::new("Range").color(INK_DIM));
            let (low, high) = (r.low, r.high);
            pitch_combo(
                ui,
                ("tb303_random_low", synth, editor.serial),
                &mut r.low,
                0..=high,
            );
            ui.label(RichText::new("to").color(INK_DIM));
            pitch_combo(
                ui,
                ("tb303_random_high", synth, editor.serial),
                &mut r.high,
                low..=TOTAL_PITCHES - 1,
            );
            ui.separator();
            ui.label(RichText::new("Scale").color(INK_DIM));
            egui::ComboBox::from_id_salt(("tb303_random_root", synth, editor.serial))
                .width(44.0)
                .selected_text(pitch_name(r.root).trim_end_matches('1'))
                .show_ui(ui, |ui| {
                    for root in 0..12u8 {
                        let name = pitch_name(root).trim_end_matches('1');
                        ui.selectable_value(&mut r.root, root, name);
                    }
                });
            egui::ComboBox::from_id_salt(("tb303_random_scale", synth, editor.serial))
                .width(90.0)
                .selected_text(r.scale.name())
                .show_ui(ui, |ui| {
                    for scale in Scale::ALL {
                        ui.selectable_value(&mut r.scale, scale, scale.name());
                    }
                });
        });
        if randomize {
            let settings = editor.random;
            self.randomize_tb303_pattern(synth, pattern, &settings, &mut editor.rng);
        }

        ui.add_space(4.0);

        // --- Instructions banner / status line ---
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(concat!(
                    "Double-click: Add note / toggle slide | Right-click: Delete note | ",
                    "Red: Note | Gray: Slide rest",
                ))
                .size(11.0)
                .color(Color32::from_rgb(0x90, 0x9a, 0xa8)),
            );
        });

        ui.separator();

        // --- Main Piano Roll Grid ---
        let piano_w = 48.0f32;
        let row_h = 13.0f32;
        let total_grid_h = TOTAL_PITCHES as f32 * row_h;

        // Read current pattern step data snapshot
        let steps_data: [Step303; 16] = self.panel.synth[synth].patterns[pattern];
        let playing_step = self.panel.playing_step303[synth];
        let pat_len = self.panel.rows[synth].len[pattern].clamp(1, 16) as usize;

        // Pattern length is configured independently for each TB-303 pattern.
        let pattern_len = self.panel.rows[synth].len[pattern].clamp(1, 16) as usize;

        // We capture any pending step edit commands to apply after drawing
        let mut edit_step_action: Option<(usize, u8, bool, bool, bool)> = None;
        let mut toggle_slide_action: Option<(usize, bool)> = None;
        let mut set_rest_action: Option<(usize, bool)> = None;

        ScrollArea::vertical()
            .auto_shrink([false, false])
            .max_height(ui.available_height().max(0.0))
            .show(ui, |ui| {
                let avail_w = ui.available_width().max(520.0);
                let (rect, response) = ui
                    .allocate_exact_size(Vec2::new(avail_w, total_grid_h), Sense::click_and_drag());

                let painter = ui.painter_at(rect);
                let grid_x = rect.min.x + piano_w;
                let grid_w = rect.width() - piano_w;
                let step_w = grid_w / 16.0;

                // 1. Draw piano keys column on the left (pitches 36 down to 0)
                for pitch in (0..TOTAL_PITCHES).rev() {
                    let row_idx = (TOTAL_PITCHES - 1 - pitch) as f32;
                    let y_top = rect.min.y + row_idx * row_h;
                    let key_rect = Rect::from_min_size(
                        Pos2::new(rect.min.x, y_top),
                        Vec2::new(piano_w, row_h),
                    );

                    let black = is_black_key(pitch);
                    let key_color = if black {
                        Color32::from_rgb(0x28, 0x2b, 0x32)
                    } else {
                        Color32::from_rgb(0xdc, 0xe0, 0xe8)
                    };
                    let text_color = if black {
                        Color32::from_rgb(0xa0, 0xa6, 0xb2)
                    } else {
                        Color32::from_rgb(0x18, 0x1a, 0x1f)
                    };

                    painter.rect_filled(key_rect, 0.0, key_color);
                    painter.rect_stroke(
                        key_rect,
                        0.0,
                        Stroke::new(0.5, Color32::from_rgb(0x3a, 0x3e, 0x48)),
                        egui::StrokeKind::Inside,
                    );

                    // Key label: mark C notes and black keys clearly
                    let is_c = pitch % 12 == 0;
                    let name = pitch_name(pitch);
                    let font_size = if is_c { 11.0 } else { 9.0 };
                    let text_style = if is_c {
                        RichText::new(name)
                            .size(font_size)
                            .strong()
                            .color(text_color)
                    } else {
                        RichText::new(name).size(font_size).color(text_color)
                    };
                    painter.text(
                        Pos2::new(key_rect.min.x + 4.0, key_rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        text_style.text(),
                        egui::FontId::proportional(font_size),
                        text_color,
                    );
                }

                // 2. Draw grid background lines and cells
                for pitch in (0..TOTAL_PITCHES).rev() {
                    let row_idx = (TOTAL_PITCHES - 1 - pitch) as f32;
                    let y_top = rect.min.y + row_idx * row_h;
                    let black = is_black_key(pitch);

                    // Row background
                    let row_rect =
                        Rect::from_min_size(Pos2::new(grid_x, y_top), Vec2::new(grid_w, row_h));
                    let bg_color = if black {
                        Color32::from_rgb(0x18, 0x1b, 0x20)
                    } else {
                        Color32::from_rgb(0x20, 0x24, 0x2b)
                    };
                    painter.rect_filled(row_rect, 0.0, bg_color);

                    // Horizontal divider
                    let border_color = if pitch % 12 == 0 {
                        Color32::from_rgb(0x48, 0x52, 0x62)
                    } else {
                        Color32::from_rgb(0x28, 0x2d, 0x36)
                    };
                    painter.line_segment(
                        [
                            Pos2::new(grid_x, y_top + row_h),
                            Pos2::new(rect.max.x, y_top + row_h),
                        ],
                        Stroke::new(0.5, border_color),
                    );
                }

                // Vertical step columns (0..16)
                for s in 0..16 {
                    let col_x = grid_x + s as f32 * step_w;
                    let is_beat = s % 4 == 0;

                    // Beat alternate shading
                    if (s / 4) % 2 == 1 {
                        let beat_rect = Rect::from_min_size(
                            Pos2::new(col_x, rect.min.y),
                            Vec2::new(step_w, total_grid_h),
                        );
                        painter.rect_filled(
                            beat_rect,
                            0.0,
                            Color32::from_rgba_unmultiplied(255, 255, 255, 4),
                        );
                    }

                    // Playing step highlight
                    if playing_step == Some(s) {
                        let play_rect = Rect::from_min_size(
                            Pos2::new(col_x, rect.min.y),
                            Vec2::new(step_w, total_grid_h),
                        );
                        painter.rect_filled(
                            play_rect,
                            0.0,
                            Color32::from_rgba_unmultiplied(255, 170, 0, 45),
                        );
                    }

                    // Dim steps beyond the pattern's step length
                    if s >= pat_len {
                        let dim_rect = Rect::from_min_size(
                            Pos2::new(col_x, rect.min.y),
                            Vec2::new(step_w, total_grid_h),
                        );
                        painter.rect_filled(
                            dim_rect,
                            0.0,
                            Color32::from_rgba_unmultiplied(0, 0, 0, 80),
                        );
                    }

                    // Vertical grid line
                    let is_end = pat_len < 16 && s == pat_len;
                    let v_color = if is_end {
                        Color32::from_rgb(0xe8, 0x90, 0x35)
                    } else if is_beat {
                        Color32::from_rgb(0x4a, 0x54, 0x64)
                    } else {
                        Color32::from_rgb(0x2a, 0x30, 0x3a)
                    };
                    painter.line_segment(
                        [Pos2::new(col_x, rect.min.y), Pos2::new(col_x, rect.max.y)],
                        Stroke::new(if is_end || is_beat { 1.0 } else { 0.5 }, v_color),
                    );
                }

                // Tint steps outside the configured pattern length to mark the boundary.
                // Draw over the grid before notes so any stored notes remain visible.
                if pattern_len < 16 {
                    let boundary_x = grid_x + pattern_len as f32 * step_w;
                    let fade_rect = Rect::from_min_size(
                        Pos2::new(boundary_x, rect.min.y),
                        Vec2::new(grid_w - pattern_len as f32 * step_w, total_grid_h),
                    );
                    painter.rect_filled(
                        fade_rect,
                        0.0,
                        Color32::from_rgba_unmultiplied(64, 104, 156, 58),
                    );
                    painter.line_segment(
                        [
                            Pos2::new(boundary_x, rect.min.y),
                            Pos2::new(boundary_x, rect.max.y),
                        ],
                        Stroke::new(1.5, Color32::from_rgb(105, 158, 220)),
                    );
                }

                // 3. Render Notes for all 16 steps
                for (s, st) in steps_data.iter().enumerate() {
                    let pitch = step_to_pitch(st);
                    let row_idx = (TOTAL_PITCHES - 1 - pitch) as f32;
                    let y_top = rect.min.y + row_idx * row_h;
                    let col_x = grid_x + s as f32 * step_w;

                    // Check if note is active or slide-only rest
                    let is_active = !st.rest;
                    let is_slide_rest = st.rest && st.slide;

                    if is_active || is_slide_rest {
                        // Note width: long note if slide is active, extending into next step
                        let note_w = if st.slide && s < 15 {
                            step_w * 1.85
                        } else {
                            step_w - 2.0
                        };

                        let note_rect = Rect::from_min_size(
                            Pos2::new(col_x + 1.0, y_top + 1.0),
                            Vec2::new(note_w, row_h - 2.0),
                        );

                        // Colors: Reason-style Red for active notes, Gray for slide rest
                        let (fill_color, border_color) = if is_active {
                            if st.accent {
                                (NOTE_RED_ACCENT, NOTE_RED_BORDER)
                            } else {
                                (NOTE_RED, NOTE_RED_BORDER)
                            }
                        } else {
                            (NOTE_GRAY, NOTE_GRAY_BORDER)
                        };

                        painter.rect_filled(note_rect, 2.0, fill_color);
                        painter.rect_stroke(
                            note_rect,
                            2.0,
                            Stroke::new(1.0, border_color),
                            egui::StrokeKind::Inside,
                        );

                        // Text label inside the note block
                        let mut label = String::new();
                        if is_slide_rest {
                            label.push_str("SLIDE");
                        } else {
                            label.push_str(pitch_name(pitch));
                            if st.slide {
                                label.push_str(" ⤻");
                            }
                            if st.accent {
                                label.push_str(" ★");
                            }
                        }

                        let font_color = Color32::from_rgb(0xff, 0xff, 0xff);
                        painter.text(
                            Pos2::new(note_rect.min.x + 3.0, note_rect.center().y),
                            egui::Align2::LEFT_CENTER,
                            &label,
                            egui::FontId::proportional(9.0),
                            font_color,
                        );
                    }
                }

                // 4. Handle Mouse Interactions over the Note Grid
                if let Some(pos) = response.interact_pointer_pos() {
                    let in_grid = pos.x >= grid_x
                        && pos.x <= rect.max.x
                        && pos.y >= rect.min.y
                        && pos.y <= rect.max.y;
                    if in_grid {
                        let hover_step =
                            ((pos.x - grid_x) / step_w).floor().clamp(0.0, 15.0) as usize;
                        let hover_row = ((pos.y - rect.min.y) / row_h)
                            .floor()
                            .clamp(0.0, (TOTAL_PITCHES - 1) as f32)
                            as usize;
                        let hover_pitch = (TOTAL_PITCHES - 1 - hover_row as u8).min(36);
                        let st = &steps_data[hover_step];

                        // Right click: delete note on this step
                        if response.secondary_clicked() {
                            set_rest_action = Some((hover_step, true));
                        }
                        // Double click
                        else if response.double_clicked() {
                            if editor.tool == ToolMode::Arrow {
                                if !st.rest {
                                    // Double click on active note toggles slide
                                    toggle_slide_action = Some((hover_step, !st.slide));
                                } else {
                                    // Double click on empty/rest cell adds note
                                    edit_step_action =
                                        Some((hover_step, hover_pitch, false, false, false));
                                }
                            }
                        }
                        // Single click or Drag
                        else if response.clicked() || response.dragged() {
                            match editor.tool {
                                ToolMode::Pencil => {
                                    edit_step_action =
                                        Some((hover_step, hover_pitch, st.slide, st.accent, false));
                                }
                                ToolMode::Eraser => {
                                    set_rest_action = Some((hover_step, true));
                                }
                                ToolMode::Arrow => {
                                    if response.clicked() {
                                        if !st.rest || st.slide {
                                            // Move active notes and slide rests without changing
                                            // whether the step is gated on or remains a rest.
                                            edit_step_action = Some((
                                                hover_step,
                                                hover_pitch,
                                                st.slide,
                                                st.accent,
                                                st.rest,
                                            ));
                                        }
                                    } else if response.dragged() {
                                        // Drag moves active notes and slide rests.
                                        if !st.rest || st.slide {
                                            edit_step_action = Some((
                                                hover_step,
                                                hover_pitch,
                                                st.slide,
                                                st.accent,
                                                st.rest,
                                            ));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            });

        // Apply any pending step edits from user interactions
        if let Some((s, p, sl, ac, r)) = edit_step_action {
            self.set_tb303_step(synth, pattern, s, p, sl, ac, r);
            if editor.auto_play && !r && editor.last_auto_play != Some((s, p)) {
                let step = self.panel.synth[synth].patterns[pattern][s];
                self.preview_tb303_note(synth, step);
                editor.last_auto_play = Some((s, p));
            }
        }
        if let Some((s, sl)) = toggle_slide_action {
            self.set_tb303_step_slide(synth, pattern, s, sl);
        }
        if let Some((s, r)) = set_rest_action {
            self.set_tb303_step_rest(synth, pattern, s, r);
            if r {
                self.set_tb303_step_slide(synth, pattern, s, false);
            }
        }
        if !ui.input(|i| i.pointer.button_down(PointerButton::Primary)) {
            editor.last_auto_play = None;
        }

        ui.add_space(4.0);

        // --- Bottom Lanes: Step Numbers, Accent, Slide ---
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Step:")
                    .strong()
                    .color(Color32::from_rgb(0xa0, 0xaa, 0xb8)),
            );
            ui.add_space(piano_w - 38.0);
            for s in 0..16 {
                let is_play = playing_step == Some(s);
                let text = format!("{:02}", s + 1);
                let num_color = if is_play {
                    Color32::from_rgb(0xff, 0xaa, 0x00)
                } else {
                    Color32::from_rgb(0x80, 0x8a, 0x98)
                };
                ui.label(RichText::new(text).size(11.0).color(num_color));
                ui.add_space(ui.available_width() / (16 - s) as f32 - 16.0);
            }
        });

        // Accent toggle buttons
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Accent:")
                    .strong()
                    .color(Color32::from_rgb(0xa0, 0xaa, 0xb8)),
            );
            ui.add_space(piano_w - 46.0);
            for (s, st) in steps_data.iter().enumerate() {
                let on = st.accent;
                let btn_text = if on { "★" } else { "·" };
                let btn_color = if on {
                    Color32::from_rgb(0xff, 0x4d, 0x5a)
                } else {
                    Color32::from_rgb(0x50, 0x55, 0x60)
                };
                if ui
                    .selectable_label(on, RichText::new(btn_text).color(btn_color))
                    .clicked()
                {
                    self.set_tb303_step_accent(synth, pattern, s, !on);
                }
                ui.add_space(ui.available_width() / (16 - s) as f32 - 20.0);
            }
        });

        // Slide toggle buttons
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Slide:")
                    .strong()
                    .color(Color32::from_rgb(0xa0, 0xaa, 0xb8)),
            );
            ui.add_space(piano_w - 36.0);
            for (s, st) in steps_data.iter().enumerate() {
                let on = st.slide;
                let btn_text = if on { "⤻" } else { "·" };
                let btn_color = if on {
                    Color32::from_rgb(0x00, 0xc0, 0xff)
                } else {
                    Color32::from_rgb(0x50, 0x55, 0x60)
                };
                if ui
                    .selectable_label(on, RichText::new(btn_text).color(btn_color))
                    .clicked()
                {
                    self.set_tb303_step_slide(synth, pattern, s, !on);
                }
                ui.add_space(ui.available_width() / (16 - s) as f32 - 20.0);
            }
        });
    }

    fn tb303_copy(&mut self, synth: usize, pattern: u8, editor: &mut Tb303PianoRollEditor) {
        let mut text = String::from("F38-TB303-COPY v2\n");
        let len = self.panel.rows[synth].len[pattern as usize].clamp(1, 16);
        let shuffle = self.panel.rows[synth].shuffle[pattern as usize];
        text.push_str(&format!(
            "synth:{} pattern:{} len:{} shuffle:{}\n",
            synth + 1,
            pattern,
            len,
            u8::from(shuffle)
        ));
        for note in &self.panel.synth[synth].patterns[pattern as usize] {
            text.push_str(&format!(
                "{},{},{},{},{},{}\n",
                note.note,
                note.slide as u8,
                note.accent as u8,
                note.up as u8,
                note.down as u8,
                note.rest as u8
            ));
        }
        if let Ok(mut clipboard) = Clipboard::new()
            && clipboard.set_text(text).is_ok()
        {
            editor.clipboard_has = true;
        }
    }

    fn tb303_paste(&mut self, synth: usize, pattern: u8) {
        let Ok(mut clipboard) = Clipboard::new() else {
            return;
        };
        let Ok(text) = clipboard.get_text() else {
            return;
        };
        let mut lines = text.lines();
        if lines.next() != Some("F38-TB303-COPY v2") {
            return;
        }
        let Some(meta) = lines.next() else { return };
        if !meta.split_whitespace().any(|field| {
            field
                .strip_prefix("synth:")
                .and_then(|value| value.parse::<usize>().ok())
                == Some(synth + 1)
        }) {
            return;
        }
        let Some(len) = meta
            .split_whitespace()
            .find_map(|field| field.strip_prefix("len:")?.parse::<u8>().ok())
        else {
            return;
        };
        let Some(shuffle) = meta
            .split_whitespace()
            .find_map(|field| field.strip_prefix("shuffle:")?.parse::<u8>().ok())
        else {
            return;
        };
        self.panel.set_pattern_shuffle(synth, pattern, shuffle != 0);
        let current_len = self.panel.rows[synth].len[pattern as usize];
        for _ in 0..current_len.abs_diff(len.clamp(1, 16)) {
            let delta = if len > current_len { 1 } else { -1 };
            self.panel.step_pattern_len(synth, pattern, delta);
        }
        for (step, line) in lines.take(16).enumerate() {
            let values: Vec<u8> = line.split(',').filter_map(|v| v.parse().ok()).collect();
            if values.len() != 6 {
                continue;
            }
            let pitch = step_to_pitch(&Step303 {
                note: values[0],
                slide: values[1] != 0,
                accent: values[2] != 0,
                up: values[3] != 0,
                down: values[4] != 0,
                rest: values[5] != 0,
            });
            self.set_tb303_step(
                synth,
                pattern as usize,
                step,
                pitch,
                values[1] != 0,
                values[2] != 0,
                values[5] != 0,
            );
        }
    }

    pub(crate) fn preview_tb303_note(&mut self, synth: usize, step: Step303) {
        let mut params = orb_engine::tb303::DEFAULT_PARAMS;
        for (offset, name) in [
            "tune", "cutoff", "reso", "envmod", "decay", "accent", "wave",
        ]
        .iter()
        .enumerate()
        {
            if let Some(value) = self.panel.value(&format!("tb303_{}.{}", synth + 1, name)) {
                params[offset + 2] = value;
            }
        }
        let step_bytes = [
            step.note,
            step.slide as u8,
            step.accent as u8,
            step.up as u8,
            step.down as u8,
            0,
        ];
        if let Some(link) = &mut self.link {
            link.preview_tb303_note(params, step_bytes, self.panel.vintage);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Panel;

    #[test]
    fn test_pitch_conversions_bijection() {
        for pitch in 0..TOTAL_PITCHES {
            let (note, down, up) = pitch_to_step(pitch);
            let step = Step303 {
                note,
                down,
                up,
                slide: false,
                accent: false,
                rest: false,
            };
            let back = step_to_pitch(&step);
            assert_eq!(back, pitch, "Pitch {pitch} round-trip mismatch");
        }
    }

    #[test]
    fn test_specific_pitches_and_names() {
        // C1 is pitch 0
        assert_eq!(pitch_name(0), "C1");
        let (note, down, up) = pitch_to_step(0);
        assert_eq!((note, down, up), (0, true, false));

        // C2 is pitch 12
        assert_eq!(pitch_name(12), "C2");
        let (note, down, up) = pitch_to_step(12);
        assert_eq!((note, down, up), (0, false, false));

        // C3 is pitch 24
        assert_eq!(pitch_name(24), "C3");
        let (note, down, up) = pitch_to_step(24);
        assert_eq!((note, down, up), (12, false, false));

        // C4 is pitch 36
        assert_eq!(pitch_name(36), "C4");
        let (note, down, up) = pitch_to_step(36);
        assert_eq!((note, down, up), (12, false, true));
    }

    #[test]
    fn test_is_black_key() {
        // C is white
        assert!(!is_black_key(0));
        assert!(!is_black_key(12));
        assert!(!is_black_key(24));
        assert!(!is_black_key(36));

        // C# is black
        assert!(is_black_key(1));
        assert!(is_black_key(13));
        assert!(is_black_key(25));

        // F# is black
        assert!(is_black_key(6));
        assert!(is_black_key(18));
        assert!(is_black_key(30));
    }

    #[test]
    fn test_app_tb303_editor_edits() {
        let mut app = App::new(Panel::new(), None);
        app.open_tb303_editor(0);
        assert!(app.tb303_editor[0].is_some());
        assert_eq!(app.tb303_editor[0].as_ref().unwrap().synth, 0);

        // Edit step 3 to pitch 15 (D#2), slide=true, accent=true, rest=false
        app.set_tb303_step(0, 0, 3, 15, true, true, false);
        let st = app.panel.synth[0].patterns[0][3];
        assert_eq!(st.note, 3);
        assert!(st.slide);
        assert!(st.accent);
        assert!(!st.rest);
        assert_eq!(step_to_pitch(&st), 15);

        // Toggle slide off
        app.set_tb303_step_slide(0, 0, 3, false);
        assert!(!app.panel.synth[0].patterns[0][3].slide);

        // Toggle accent off
        app.set_tb303_step_accent(0, 0, 3, false);
        assert!(!app.panel.synth[0].patterns[0][3].accent);

        // Set rest on
        app.set_tb303_step_rest(0, 0, 3, true);
        assert!(app.panel.synth[0].patterns[0][3].rest);

        // Clear pattern
        app.clear_tb303_pattern(0, 0);
        for s in 0..16 {
            assert!(app.panel.synth[0].patterns[0][s].rest);
        }
    }

    #[test]
    fn test_random_steps_keep_range_scale_and_flags() {
        let mut rng = Rng::new(7);
        for scale in Scale::ALL {
            for (low, high) in [(0, 36), (12, 24), (30, 36), (5, 5)] {
                let settings = RandomSettings {
                    notes: 60,
                    accent: 50,
                    slide: 50,
                    slide_rest: 50,
                    low,
                    high,
                    scale,
                    root: 9,
                };
                for len in [1, 7, 16] {
                    let steps = random_steps(&settings, len, &mut rng);
                    assert_eq!(steps.len(), len);
                    for st in steps {
                        assert!(st.pitch < TOTAL_PITCHES);
                        if !st.rest {
                            assert!((low..=high).contains(&st.pitch));
                        }
                        if st.rest {
                            assert!(!st.accent, "a silent step carries no accent");
                        }
                        if st.rest && !st.slide {
                            assert_eq!(st.pitch, 12, "a rest is a cleared step");
                        }
                        let in_scale = (low..=high).any(|p| scale.contains(9, p));
                        if (!st.rest || st.slide) && in_scale {
                            assert!(scale.contains(9, st.pitch));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn test_random_steps_percentages() {
        let mut rng = Rng::new(1);
        let all = RandomSettings {
            notes: 100,
            accent: 100,
            slide: 100,
            slide_rest: 0,
            ..RandomSettings::default()
        };
        assert!(
            random_steps(&all, 16, &mut rng)
                .iter()
                .all(|s| !s.rest && s.accent && s.slide)
        );
        let none = RandomSettings {
            notes: 0,
            slide_rest: 0,
            ..all
        };
        assert!(
            random_steps(&none, 16, &mut rng)
                .iter()
                .all(|s| s.rest && !s.slide && !s.accent)
        );
        let held = RandomSettings {
            notes: 0,
            slide_rest: 100,
            ..all
        };
        assert!(
            random_steps(&held, 16, &mut rng)
                .iter()
                .all(|s| s.rest && s.slide && !s.accent)
        );
    }

    #[test]
    fn test_randomize_pattern_fills_only_its_length() {
        let mut app = App::new(Panel::new(), None);
        app.set_tb303_step(0, 2, 12, 30, true, true, false);
        app.panel.step_pattern_len(0, 2, -6);
        assert_eq!(app.panel.rows[0].len[2], 10);
        let settings = RandomSettings {
            notes: 100,
            ..RandomSettings::default()
        };
        app.randomize_tb303_pattern(0, 2, &settings, &mut Rng::new(3));
        let steps = &app.panel.synth[0].patterns[2];
        assert!(steps[..10].iter().all(|s| !s.rest));
        assert_eq!(
            step_to_pitch(&steps[12]),
            30,
            "past the length nothing changes"
        );
        assert!(steps[12].slide && steps[12].accent);
    }

    #[test]
    fn test_step_pattern_len_updates_active_and_other_patterns() {
        let mut p = Panel::new();
        p.step_pattern_len(0, 0, -1);
        assert_eq!(p.rows[0].len[0], 15);
        assert_eq!(
            p.events.last(),
            Some(&Event::Set {
                id: "pattern1.steps".into(),
                value: 15,
            })
        );

        p.step_pattern_len(2, 5, -4);
        assert_eq!(p.rows[2].len[5], 12);
        assert_eq!(
            p.events.last(),
            Some(&Event::PatternSteps {
                row: 2,
                pattern: 5,
                steps: 12,
            })
        );
    }
}
