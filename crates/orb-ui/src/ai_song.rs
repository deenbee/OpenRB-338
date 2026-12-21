//! File > AI Song... (task-232): a window to write an idea, build the prompt for an AI, and
//! import the AI's answer (the AI song format, `docs/ai_song_format.md`). The logic is the
//! `orb song` of `orb-cli` (`ai_prompt`, `ai_song`); this module is the window and what it
//! does to the app: a valid answer opens as a new, never-saved song (the unsaved-changes prompt
//! first, as File > New), an invalid one opens nothing and lists its problems, with the
//! correction prompt for the AI one button away.
//!
//! The window's text lives in the app only while it runs (task-215: `ui.toml` keeps only the
//! visual preferences). Nothing here writes a `.rbr`: a new song's rack is the default one.

use std::path::Path;

use eframe::egui::{
    self, Color32, Context, FontId, RichText, ScrollArea, TextEdit, Ui, Vec2, text::LayoutJob,
};
use orb_cli::ai_prompt::{self, PromptOptions};
use orb_cli::ai_song::{self, Problem, Severity};

use crate::app::App;
use crate::browser::Mode;
use crate::menu::Then;
use crate::palette::{AMBER, INK, INK_DIM};
use crate::session;

/// The red of an error.
const ERROR: Color32 = Color32::from_rgb(0xe2, 0x41, 0x3b);
/// The green of an opened song.
const OK: Color32 = Color32::from_rgb(0x8f, 0xd1, 0x9e);

/// The window's width; the text boxes fill it.
const WIDTH: f32 = 520.0;

/// The id of the window of an open (`AiSong::serial`).
pub fn window_id(serial: u32) -> egui::Id {
    egui::Id::unique(("orb_ai_song_window", serial))
}

/// Where "Copy" puts its text.
#[derive(Debug, Default)]
pub enum Sink {
    /// The system clipboard.
    #[default]
    System,
    /// A list in memory, for the tests, which have no clipboard (`App::capture_clipboard`).
    Memory(Vec<String>),
}

/// What the last import did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing imported yet, or the problems are of an answer that waits for the prompt.
    #[default]
    None,
    /// The answer had an error: nothing was opened.
    Failed,
    /// The song is open as a new song.
    Opened,
    /// The unsaved-changes prompt was cancelled: nothing was opened.
    Cancelled,
}

/// The window's state: its text, the problems of the last import and the prompt built.
#[derive(Debug, Default)]
pub struct AiSong {
    pub open: bool,
    /// The number of opens, in the window's id: each open starts centered.
    pub serial: u32,
    /// The user's idea.
    pub idea: String,
    /// "Start from the open song".
    pub use_current: bool,
    /// The prompt built by Generate; changing the idea or the check clears it.
    pub prompt: Option<String>,
    /// The AI's answer, pasted or read from a file.
    pub answer: String,
    /// The problems of the last import, errors and warnings, as the import found them.
    pub problems: Vec<Problem>,
    pub outcome: Outcome,
    /// The song of a valid answer that waits for the unsaved-changes prompt.
    pub(crate) pending: Option<Vec<u8>>,
    /// The next song that settles is a never-saved song with content: marked modified.
    pub(crate) mark_modified: bool,
    pub(crate) sink: Sink,
    /// `--ai-answer FILE` (screenshots): imported once the window starts.
    pub startup_answer: Option<std::path::PathBuf>,
}

impl AiSong {
    pub fn errors(&self) -> usize {
        self.problems.iter().filter(|p| p.is_error()).count()
    }

    pub fn warnings(&self) -> usize {
        self.problems.len() - self.errors()
    }
}

impl App {
    /// File > AI Song...
    pub fn show_ai_song(&mut self) {
        if !self.ai.open {
            self.ai.serial += 1;
        }
        self.ai.open = true;
    }

    /// The window's id now (for tests).
    pub fn ai_song_id(&self) -> egui::Id {
        window_id(self.ai.serial)
    }

    /// Makes Copy keep its text in memory instead of the system clipboard (tests).
    pub fn capture_clipboard(&mut self) {
        self.ai.sink = Sink::Memory(Vec::new());
    }

    /// What Copy put into the memory clipboard, in order (empty without `capture_clipboard`).
    pub fn copied_texts(&self) -> &[String] {
        match &self.ai.sink {
            Sink::Memory(v) => v,
            Sink::System => &[],
        }
    }

    fn copy_text(&mut self, text: &str, what: &str) {
        match &mut self.ai.sink {
            Sink::Memory(v) => v.push(text.to_string()),
            Sink::System => {
                let done = arboard::Clipboard::new().and_then(|mut c| c.set_text(text));
                if let Err(e) = done {
                    self.fail(format!("Cannot copy to the clipboard: {e}"));
                    return;
                }
            }
        }
        self.status = Some(format!(
            "Copied {what} ({} characters)",
            text.chars().count()
        ));
    }

    /// The open song as the text of the AI song format, for "Start from the open song".
    fn current_song_text(&mut self) -> Result<String, String> {
        let song = self.song_for_save()?;
        let opts = ai_song::export::Options {
            full: false,
            preserve: false,
        };
        ai_song::export::export_rbs(&song, opts).map(|e| e.text)
    }

    /// Generate: the default prompt with the idea (and the open song). An error of exporting
    /// the open song goes to the message box and builds nothing.
    pub fn ai_generate(&mut self) {
        let current = if self.ai.use_current {
            match self.current_song_text() {
                Ok(t) => Some(t),
                Err(e) => {
                    self.fail(format!("Cannot export the open song: {e}"));
                    return;
                }
            }
        } else {
            None
        };
        let opts = PromptOptions {
            idea: Some(self.ai.idea.as_str()),
            current: current.as_deref(),
        };
        self.ai.prompt = Some(ai_prompt::default_prompt(&opts));
    }

    /// Copy: the prompt to the clipboard.
    pub fn ai_copy_prompt(&mut self) {
        if let Some(p) = self.ai.prompt.clone() {
            self.copy_text(&p, "the prompt");
        }
    }

    /// Save...: writes the prompt as a text file.
    pub fn ai_save_prompt(&mut self, path: &Path) {
        let Some(p) = self.ai.prompt.clone() else {
            return;
        };
        match session::write_file(path, p.as_bytes()) {
            Ok(()) => self.status = Some(format!("Saved {}", path.display())),
            Err(e) => self.fail(e),
        }
    }

    /// Open...: reads an answer file into the box and imports it.
    pub fn ai_load_answer(&mut self, path: &Path) {
        match std::fs::read(path) {
            Ok(bytes) => match String::from_utf8(bytes) {
                Ok(text) => {
                    self.ai.answer = text;
                    self.ai_import();
                }
                Err(_) => self.fail(format!("{}: not a UTF-8 text file.", path.display())),
            },
            Err(e) => self.fail(format!("{}: cannot read: {e}", path.display())),
        }
        self.show_ai_song();
    }

    /// Import: reads the answer. A valid song opens as a new song (the unsaved-changes prompt
    /// first); with an error nothing opens and the problems are listed.
    pub fn ai_import(&mut self) {
        let report = ai_song::import_text(&self.ai.answer);
        self.ai.problems = report.problems.clone();
        self.ai.pending = None;
        let song = match (report.has_errors(), &report.song) {
            (false, Some(song)) => song,
            _ => {
                self.ai.outcome = Outcome::Failed;
                return;
            }
        };
        match song.write() {
            Ok(bytes) => {
                self.ai.outcome = Outcome::None;
                self.ai.pending = Some(bytes);
                if self.doc.modified && self.link.is_some() {
                    self.prompt = Some(Then::Import);
                } else {
                    self.import_now();
                }
            }
            Err(e) => {
                self.ai.outcome = Outcome::Failed;
                self.fail(format!("Cannot write the song: {e}"));
            }
        }
    }

    /// Opens the pending song as a new, never-saved song. Called straight or after the
    /// unsaved-changes prompt.
    pub fn import_now(&mut self) {
        let Some(bytes) = self.ai.pending.take() else {
            return;
        };
        if self.link.is_none() {
            // the load needs the player: say so instead of silently opening nothing
            self.ai.outcome = Outcome::Failed;
            self.fail("There is no player to open the song in.");
            return;
        }
        self.action(|s| match session::open_bytes(&bytes, "the AI song") {
            Ok(opened) => {
                s.ai.mark_modified = true;
                s.adopt_new(opened);
                // the song's settling takes the flag; a refused load leaves it and the song
                // as they were
                s.ai.outcome = if s.ai.mark_modified {
                    Outcome::Failed
                } else {
                    Outcome::Opened
                };
                s.ai.mark_modified = false;
            }
            Err(e) => {
                s.ai.outcome = Outcome::Failed;
                s.fail(e);
            }
        });
    }

    /// Copy correction for the AI: the correction prompt with the answer and its problems.
    pub fn ai_copy_correction(&mut self) {
        if self.ai.problems.is_empty() {
            return;
        }
        let problems: Vec<ai_prompt::Problem> = self
            .ai
            .problems
            .iter()
            .map(ai_prompt::Problem::from)
            .collect();
        let text = ai_prompt::correction_prompt(&self.ai.answer, &problems, false);
        self.copy_text(&text, "the correction");
    }

    /// File > Open of an `.orb.json`: the same import; on an error the window opens with the
    /// problems.
    pub fn open_ai_file(&mut self, path: &Path) {
        self.ai_load_answer(path);
    }

    /// Draws the window when it is open.
    pub fn ai_song_ui(&mut self, ctx: &Context) {
        if !self.ai.open {
            return;
        }
        // Escape closes it, as the other windows (About, File > Info); the text stays
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.ai.open = false;
            return;
        }
        let mut open = true;
        let mut act = Act::None;
        egui::Window::new("AI Song")
            .id(self.ai_song_id())
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .default_width(WIDTH)
            .max_size(ctx.content_rect().size() - Vec2::splat(16.0))
            .show(ctx, |ui| {
                act = self.ai_song_contents(ui);
            });
        if !open {
            self.ai.open = false;
        }
        match act {
            Act::None => {}
            Act::Generate => self.ai_generate(),
            Act::Copy => self.ai_copy_prompt(),
            Act::Save => {
                self.open_browser(Mode::SavePrompt);
                if let Some(b) = &mut self.browser {
                    b.set_name("ai-song-prompt.txt");
                }
            }
            Act::Import => self.ai_import(),
            Act::OpenAnswer => self.open_browser(Mode::OpenAnswer),
            Act::Correction => self.ai_copy_correction(),
        }
    }

    fn ai_song_contents(&mut self, ui: &mut Ui) -> Act {
        let mut act = Act::None;
        let ai = &mut self.ai;
        ui.label(RichText::new("Your idea").color(INK_DIM));
        let idea = ui.add(
            TextEdit::multiline(&mut ai.idea)
                .desired_rows(4)
                .desired_width(f32::INFINITY)
                .hint_text("Style, tempo, machines, bars, filter sweeps, mood"),
        );
        let check = ui.checkbox(&mut ai.use_current, "Start from the open song");
        if idea.changed() || check.changed() {
            ai.prompt = None;
        }
        ui.horizontal(|ui| {
            if ui.button("Generate").clicked() {
                act = Act::Generate;
            }
            let ready = ai.prompt.is_some();
            if ui.add_enabled(ready, egui::Button::new("Copy")).clicked() {
                act = Act::Copy;
            }
            if ui
                .add_enabled(ready, egui::Button::new("Save..."))
                .clicked()
            {
                act = Act::Save;
            }
            if let Some(p) = &ai.prompt {
                ui.label(RichText::new(format!("{} characters", p.chars().count())).color(INK_DIM));
            }
        });
        ui.separator();
        ui.label(RichText::new("The AI's answer").color(INK_DIM));
        ScrollArea::vertical()
            .id_salt("orb_ai_answer")
            .max_height(150.0)
            .show(ui, |ui| {
                ui.add(
                    TextEdit::multiline(&mut ai.answer)
                        .font(FontId::monospace(12.0))
                        .desired_rows(5)
                        .desired_width(f32::INFINITY)
                        .hint_text("Paste the answer here"),
                );
            });
        ui.horizontal(|ui| {
            let filled = !ai.answer.trim().is_empty();
            if ui
                .add_enabled(filled, egui::Button::new("Import"))
                .clicked()
            {
                act = Act::Import;
            }
            if ui.button("Open...").clicked() {
                act = Act::OpenAnswer;
            }
            if ai.outcome == Outcome::Failed
                && !ai.problems.is_empty()
                && ui.button("Copy correction for the AI").clicked()
            {
                act = Act::Correction;
            }
        });
        result_ui(ui, ai);
        act
    }
}

/// What a click asks the app for, after the window's closure is done with the borrow.
enum Act {
    None,
    Generate,
    Copy,
    Save,
    Import,
    OpenAnswer,
    Correction,
}

/// The line that says what the import did, and the problems.
fn result_ui(ui: &mut Ui, ai: &AiSong) {
    let (text, color) = match ai.outcome {
        Outcome::None => return,
        Outcome::Opened => ("Opened as a new song.".to_string(), OK),
        Outcome::Cancelled => ("Not opened.".to_string(), INK_DIM),
        Outcome::Failed => (
            format!(
                "Nothing opened: {} error{}.",
                ai.errors(),
                if ai.errors() == 1 { "" } else { "s" }
            ),
            ERROR,
        ),
    };
    ui.add_space(2.0);
    let w = ai.warnings();
    let text = if w > 0 && ai.outcome != Outcome::Cancelled {
        format!("{text} {w} warning{}.", if w == 1 { "" } else { "s" })
    } else {
        text
    };
    ui.label(RichText::new(text).color(color));
    if ai.outcome == Outcome::Cancelled || ai.problems.is_empty() {
        return;
    }
    ScrollArea::vertical()
        .id_salt("orb_ai_problems")
        .max_height(170.0)
        .show(ui, |ui| {
            // errors first, then warnings
            for sev in [Severity::Error, Severity::Warning] {
                for p in ai.problems.iter().filter(|p| p.severity == sev) {
                    problem_ui(ui, p);
                }
            }
        });
}

/// One problem: the path in the color of its severity, then what was found and expected.
fn problem_ui(ui: &mut Ui, p: &Problem) {
    let color = if p.is_error() { ERROR } else { AMBER };
    let mut job = LayoutJob::default();
    let font = FontId::monospace(12.0);
    job.append(&p.path, 0.0, text_format(&font, color));
    let mut detail = String::new();
    if !p.found.is_empty() {
        detail.push_str(&format!("  found {}", p.found));
    }
    if !p.expected.is_empty() {
        detail.push_str(&format!(
            "{} expected {}",
            if detail.is_empty() { " " } else { ";" },
            p.expected
        ));
    }
    job.append(&detail, 0.0, text_format(&FontId::proportional(12.0), INK));
    job.wrap.max_width = ui.available_width();
    ui.label(job);
}

fn text_format(font: &FontId, color: Color32) -> egui::TextFormat {
    egui::TextFormat {
        font_id: font.clone(),
        color,
        ..Default::default()
    }
}
