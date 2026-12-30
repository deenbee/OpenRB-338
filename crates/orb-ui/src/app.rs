//! The window: draws the panel from the SVG parts at the displayed size and runs the
//! original's interaction (docs/ui_spec.md section 2) on the [`Panel`] model.
//!
//! Rendering follows decision task-040: every part is an `egui::Image` of its SVG, rasterized as
//! egui_extras' SVG loader does it (usvg + resvg) at the displayed size in physical pixels; a
//! scale change gives a new, crisp raster. The panel keeps its 624 x 510 aspect ratio; the
//! space around it is the desk of `backdrop` (task-179).

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::time::Duration;

use orb_engine::samples::SampleSet;

use eframe::egui::{
    self, Color32, Image, Key, PointerButton, Pos2, Rect, Response, Sense, Ui, Vec2,
    emath::GuiRounding,
};

use crate::art;
use crate::behavior::{self, Mods};
use crate::browser::{Browser, Mode, Poll};
use crate::document::Document;
use crate::keys::{self, Action, KeyMode};
use crate::layout::{self, Ctl, PANEL_H, PANEL_W};
use crate::link::Link;
use crate::logo_anim;
use crate::menu::{Job, MENU_H, ModEntry, Then};
use crate::model::Panel;
use crate::settings::Settings;
use crate::shortcuts;

/// Where the panel is on screen: the point of the panel's origin and points per panel pixel.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub origin: Pos2,
    pub scale: f32,
}

impl View {
    /// The largest panel-shaped area centered in `avail`, snapped to whole pixels.
    pub fn fit(avail: Rect, ppp: f32) -> Self {
        let scale = (avail.width() / PANEL_W).min(avail.height() / PANEL_H);
        let size = Vec2::new(PANEL_W, PANEL_H) * scale;
        Self {
            origin: (avail.center() - size / 2.0).round_to_pixels(ppp),
            scale,
        }
    }

    pub fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(
            self.origin + Vec2::new(x, y) * self.scale,
            Vec2::new(w, h) * self.scale,
        )
    }

    /// Screen point to panel pixels.
    pub fn to_panel(&self, p: Pos2) -> Pos2 {
        ((p - self.origin) / self.scale).to_pos2()
    }
}

/// Per-control gesture state, kept in egui's memory.
#[derive(Clone, Default)]
struct Gesture {
    down: bool,
    p0: i32,
    y0: f32,
    fine: bool,
    t0: f64,
    taken: u32,
    new_value: u8,
    last_step: i32,
}

/// A computer key that is down: it acts as a mouse press on its button.
struct Hold {
    /// The physical key (`keys::position`).
    key: Key,
    /// The layout id of the button shown pressed.
    id: Option<String>,
    /// A repeat or wind button: its id, when the key went down, the steps taken.
    arrow: Option<(&'static str, f64, u32)>,
}

/// The top-left corner that centers a block of `size` (a text galley, wrapped lines included)
/// in `r`, horizontally and vertically (the mod name in the 808's mod window).
pub fn centered_in(r: Rect, size: Vec2) -> Pos2 {
    Pos2::new(r.center().x - size.x / 2.0, r.center().y - size.y / 2.0)
}

/// The time between two frames while the engine's side of the panel moves (task-153): 30 per
/// second, enough for the meters and the running lights (a sixteenth at 200 BPM is 75 ms).
pub const METER_FRAME: Duration = Duration::from_millis(33);

/// Where to save a screenshot and quit (`--screenshot`).
pub struct Shot {
    pub path: PathBuf,
    pub frames: u32,
    requested: bool,
}

/// The work completed by the startup worker before the panel becomes interactive.
pub struct Startup {
    pub link: Link,
    pub samples: Arc<SampleSet>,
    pub audio_health: Option<orb_player::output::Health>,
    pub startup_song: Option<(PathBuf, crate::session::Opened)>,
    pub start_errors: Vec<String>,
    pub audio_start_errors: Vec<String>,
}

/// UI actions requested on the command line, applied after startup finishes.
#[derive(Clone, Copy)]
pub struct StartupUi {
    pub browse: Option<Mode>,
    pub about: bool,
    pub info: bool,
    /// `--ai-song`: the AI Song window open (screenshots).
    pub ai_song: bool,
    pub play: bool,
    /// `--rack` / `--rack-back`: the Master Rack open, on its front or its back (screenshots).
    pub rack: Option<bool>,
    /// `--tracker`: ORB-TKR open (screenshots).
    pub tracker: bool,
}

/// The inner size of the startup splash window, in points.
pub const SPLASH_SIZE: [f32; 2] = [520.0, 230.0];
/// How long the splash stays at least: the wordmark's animation and a short hold on its end.
const SPLASH_MIN_S: f64 = logo_anim::END_S as f64 + 0.4;

/// What the splash window becomes once the panel is ready (`App::splash_until_ready`).
#[derive(Clone, Copy, Debug)]
pub struct MainWindow {
    pub inner_size: Vec2,
    pub min_inner_size: Vec2,
    pub maximized: bool,
}

impl Shot {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            frames: 0,
            requested: false,
        }
    }
}

pub struct App {
    pub panel: Panel,
    /// The player the panel drives (task-045); without one the model's events pile up in
    /// `Panel::events`.
    pub link: Option<Link>,
    /// The drum samples of the kit "Standard ReBirth" (`rbm::standard::builtin_samples`, the
    /// embedded standard mod's; None: silent drum machines). A mod's samples are laid over the
    /// built-in kit.
    pub samples: Option<Arc<SampleSet>>,
    /// The folders of the file browser (task-046).
    pub settings: Settings,
    /// The open file browser, if any (`open_browser`).
    pub(crate) browser: Option<Browser>,
    /// The open song: its file, its mod, whether it has unsaved changes (task-047).
    pub doc: Document,
    /// Whether a song has settled yet; until then the "previous kit" of the startup sound's
    /// rule is none and the first song's mod plays (task-099).
    pub(crate) settled: bool,
    /// The errors not closed yet: the first is in the message box (`App::error_box_ui`, task-130),
    /// the rest wait for it.
    pub errors: std::collections::VecDeque<String>,
    /// How many times each kind of repeating error was notified (`App::notify`).
    pub(crate) notified: std::collections::HashMap<String, u32>,
    /// The audio stream's health (None: no stream), checked every frame: a lost device or a
    /// stall is reported once (`App::check_audio`), as in `orb play` (task-139).
    pub audio_health: Option<orb_player::output::Health>,
    startup_receiver: Option<Receiver<Startup>>,
    _startup_stop: Option<Sender<()>>,
    startup_ui: Option<StartupUi>,
    startup_logo_start: Option<f64>,
    /// While the window is the startup splash: what it becomes when the panel is ready.
    main_window: Option<MainWindow>,
    /// The WAV sample format of the last export through the Master Rack.
    pub(crate) export_wav_quality: crate::browser::WavQuality,
    audio_reported: bool,
    /// [`Link::sends`] at the last frame's repaint decision.
    seen_sends: u64,
    /// Whether the last frame's repaint decision found the panel moving (task-186).
    was_moving: bool,
    /// Where the box's OK button was drawn last (`App::error_ok_rect`).
    pub(crate) error_ok: Option<Rect>,
    /// The errors of the action running, shown as one box when it ends (`App::action`).
    pub(crate) batch: Option<Vec<String>>,
    /// Where its close button was drawn last (`App::error_close_rect`).
    pub(crate) error_close: Option<Rect>,
    /// Where its Copy button was drawn last (`App::error_copy_rect`).
    pub(crate) error_copy: Option<Rect>,
    /// Where its message text was drawn last (`App::error_text_rect`).
    pub(crate) error_text: Option<Rect>,
    /// What was done, shown at the bottom of the window ("Saved ...").
    pub status: Option<String>,
    /// The `.rbr` files that could not be read: a save keeps a copy of them (task-284).
    pub(crate) unread_rbr: crate::rbr_keep::Unread,
    /// The clipboard holding copied pattern or song track events.
    pub(crate) clipboard: Option<crate::clipboard::Clipboard>,
    /// The Options menu's keyboard mode (Ctrl/Cmd+F / +G).
    pub key_mode: KeyMode,
    /// Whether the window draws the menu bar (the window of OpenRB-338 does; the headless tests
    /// of the panel at 1:1 do not).
    pub menu: bool,
    pub(crate) prompt: Option<Then>,
    pub(crate) after_save: Option<Then>,
    pub(crate) export: Option<Job>,
    pub(crate) mod_list: Option<Result<Vec<ModEntry>, String>>,
    /// Whether a mod file has a `Demo.rbs`, for the file last asked (the Mods menu's item).
    pub(crate) demo_cache: Option<(PathBuf, bool)>,
    /// The splash picture of the kit last shown in the 808's mod window (`App::mod_view`).
    pub(crate) splash: Option<(orb_cli::mods::Kit, Option<egui::TextureHandle>)>,
    /// Whether the File > Info window is open (`App::info_ui`).
    pub(crate) info_open: bool,
    /// The File > AI Song window and its text (task-232, `crate::ai_song`).
    pub ai: crate::ai_song::AiSong,
    /// The number of the info window's opens; it is in the window's id, so that each open
    /// starts with no stored place and egui centers it (`App::info_ui`).
    pub(crate) info_serial: u32,
    /// Whether the Help > About window is open, and the number of its opens (its id, as
    /// `info_serial`; `App::about_ui`).
    pub(crate) about_open: bool,
    pub(crate) about_serial: u32,
    /// Whether the logo plays its startup animation (task-114): the panel once, from the first
    /// frame it is drawn, and the About window at each open. Off by default, so the headless
    /// tests and `--screenshot` see the final state; `enable_logo_anim` turns it on.
    pub logo_anim: bool,
    /// The egui time the panel's animation started at, and the About window's (None until its
    /// first frame after the open).
    pub(crate) logo_start: Option<f64>,
    pub(crate) about_start: Option<f64>,
    pub(crate) about_start_due: bool,
    /// The Mods > Info window (task-106): open, the number of its opens (its id), the file
    /// details of the kit shown and what it drew of the splash last.
    pub(crate) mod_info_open: bool,
    pub(crate) mod_info_serial: u32,
    pub(crate) mod_details: Option<crate::mod_info::Cached>,
    pub(crate) mod_info_shown: Option<crate::mod_info::SplashShown>,
    /// The same for the Help > Keyboard Shortcuts window (`App::key_help_ui`).
    pub(crate) key_help_open: bool,
    pub(crate) key_help_serial: u32,
    /// The open automation curve editor window, if any.
    pub(crate) auto_editor: Option<crate::automation_editor::AutomationEditor>,
    /// The open overview of every active song-automation lane.
    pub(crate) all_auto_editor: Option<crate::automation_editor::AllAutomationEditor>,
    /// One independent pattern automation editor per device, if open.
    pub(crate) pattern_automation: [Option<crate::pattern_automation::PatternAutomationEditor>; 4],
    /// Serial per device, so reopening an editor gets a fresh egui window id.
    pub(crate) pattern_automation_serial: [u32; 4],
    /// The open read-only overview of the four pattern sections, if any.
    pub(crate) patterns_overview: Option<crate::pattern_automation::PatternsOverview>,
    /// One independent TB-303 piano roll note editor per synth (0 or 1), if open.
    pub(crate) tb303_editor: [Option<crate::tb303_editor::Tb303PianoRollEditor>; 2],
    /// Serial per synth, so reopening gets a fresh egui window id.
    pub(crate) tb303_editor_serial: [u32; 2],
    /// One TR-808 / TR-909 step-grid editor per drum machine.
    pub(crate) drum_editor: [Option<crate::drum_editor::DrumStepEditor>; 2],
    pub(crate) drum_editor_serial: [u32; 2],
    /// The visual prototype of the stereo output mastering rack.
    pub(crate) master_rack: crate::masterrack::MasterRack,
    /// The rack as last loaded or saved, to tell an edit of it.
    pub(crate) rack_mark: crate::masterrack::RackMark,
    /// ORB-TKR, the tracker-style editor of the song.
    pub(crate) tracker: crate::tracker::Tracker,
    /// What the info window drew last (`App::info_shown`).
    pub(crate) info_shown: Option<crate::info::SongInfo>,
    pub(crate) events_seen: usize,
    pub(crate) allow_close: bool,
    /// The window title last sent (`App::update_title`).
    pub title: String,
    holds: Vec<Hold>,
    pub(crate) ctls: Vec<Ctl>,
    shot: Option<Shot>,
    /// `ORB_UI_FRAME_STATS=1`: the frame rate and cost, printed (`FrameStats`).
    pub frame_stats: Option<FrameStats>,
    /// The panel's pixels per panel pixel in the last frame, and the egui time until which a
    /// change of it counts as a resize in progress (`RESIZE_SETTLE_S`, task-179).
    last_px_scale: Option<f32>,
    resize_until: f64,
    /// The frames `show` has drawn.
    shown: u64,
}

impl App {
    /// The app with the default settings and no settings file, as the tests want it: nothing
    /// they do reaches the user's. The program reads the file and uses [`App::with_settings`].
    pub fn new(panel: Panel, shot: Option<Shot>) -> Self {
        Self::with_settings(panel, shot, Settings::default())
    }

    /// [`App::new`] with the app settings given (what the settings file held at start). It sets
    /// the look of the art for this thread only (`art.rs`), where the app is to be drawn.
    pub fn with_settings(panel: Panel, shot: Option<Shot>, settings: Settings) -> Self {
        let ctls = layout::controls_for(settings.ui_variant);
        let mut this = Self {
            panel,
            link: None,
            samples: None,
            settings,
            browser: None,
            doc: Document::new(),
            settled: false,
            errors: Default::default(),
            notified: Default::default(),
            audio_health: None,
            startup_receiver: None,
            _startup_stop: None,
            startup_ui: None,
            startup_logo_start: None,
            main_window: None,
            export_wav_quality: Default::default(),
            audio_reported: false,
            error_ok: None,
            batch: None,
            error_close: None,
            error_copy: None,
            error_text: None,
            status: None,
            unread_rbr: Default::default(),
            clipboard: None,
            key_mode: KeyMode::default(),
            menu: false,
            prompt: None,
            after_save: None,
            export: None,
            mod_list: None,
            demo_cache: None,
            splash: None,
            info_open: false,
            ai: crate::ai_song::AiSong::default(),
            info_serial: 0,
            about_open: false,
            about_serial: 0,
            logo_anim: false,
            logo_start: None,
            about_start: None,
            about_start_due: false,
            mod_info_open: false,
            mod_info_serial: 0,
            mod_details: None,
            mod_info_shown: None,
            key_help_open: false,
            key_help_serial: 0,
            auto_editor: None,
            all_auto_editor: None,
            pattern_automation: std::array::from_fn(|_| None),
            pattern_automation_serial: [0; 4],
            patterns_overview: None,
            tb303_editor: [None, None],
            tb303_editor_serial: [0, 0],
            drum_editor: [None, None],
            drum_editor_serial: [0, 0],
            master_rack: crate::masterrack::MasterRack::default(),
            rack_mark: crate::masterrack::RackMark::new(&crate::masterrack::MasterRack::default()),
            tracker: crate::tracker::Tracker::default(),
            info_shown: None,
            events_seen: 0,
            allow_close: false,
            title: String::new(),
            holds: Vec::new(),
            ctls,
            shot,
            frame_stats: FrameStats::from_env(),
            last_px_scale: None,
            resize_until: f64::NEG_INFINITY,
            seen_sends: 0,
            was_moving: false,
            shown: 0,
        };
        // Select the UI variant's art set, the grain tone and the desk texture before any part
        // is requested.
        art::set_ui_variant(this.settings.ui_variant);
        art::set_grain(this.settings.grain_color.transform(this.settings.grain_hue));
        art::set_desk_texture(this.settings.desk_texture);
        art::set_wood_border(this.settings.wood_border);
        this.master_rack.texture = this.settings.rack_texture;
        this.master_rack.zoom = this.settings.rack_zoom;
        this.master_rack.cable_anim = this.settings.rack_cable_anim;
        this.tracker.zoom = this.settings.tracker_zoom;
        this.tracker.vu_mode = this.settings.tracker_vu_mode;
        // the rack starts in its default state, as for a new song (task-215)
        this.reset_rack();
        this
    }

    /// Opens the file browser for `mode` over the panel (the menu calls this). Ctrl/Cmd+O opens it
    /// for a song.
    pub fn open_browser(&mut self, mode: Mode) {
        let mut b = Browser::new(mode, &self.settings);
        // through the Master Rack a WAV export can be 24-bit; without it, the original's 16-bit
        if mode == Mode::Export && self.master_rack.settings.active {
            b.offer_wav_quality(self.export_wav_quality);
        }
        self.browser = Some(b);
    }

    /// Where the open browser drew its part `name` last (for tests; `Browser::hit`).
    pub fn browser_hit(&self, name: &str) -> Option<Rect> {
        self.browser.as_ref().and_then(|b| b.hit(name))
    }

    /// Whether a browser is open (the panel takes no input meanwhile).
    pub fn browsing(&self) -> bool {
        self.browser.is_some()
    }

    /// Runs the browser for a frame and acts on its answer.
    fn browse(&mut self, ctx: &egui::Context) {
        let Some(b) = &mut self.browser else {
            return;
        };
        let mode = b.mode();
        let mods_dir = self.settings.mods_dir.clone();
        let poll = b.show(ctx, &mut self.settings);
        // a failed settings write (the recent-folder note, "Use as ... folder"): the box
        let failures = b.take_failures();
        self.fail_many(failures);
        // the browser's "Use as mods folder" (task-101)
        if self.settings.mods_dir != mods_dir {
            self.refresh_mods();
        }
        match poll {
            Poll::Open => {}
            Poll::Cancelled => {
                self.browser = None;
                // a Save As that the prompt's Save started, and was cancelled, ends that action
                self.after_save = None;
            }
            Poll::Chosen(path) => {
                if let Some(q) = self.browser.as_ref().and_then(Browser::wav_quality) {
                    self.export_wav_quality = q;
                }
                self.browser = None;
                self.chosen(mode, path);
            }
        }
    }

    /// The line at the bottom of the window: what was done. Errors are not here, they are in
    /// the message box (`App::error_box_ui`).
    fn status_bar(&mut self, ui: &Ui) {
        let Some(text) = &self.status else {
            return;
        };
        let avail = ui.ctx().content_rect();
        let bar = Rect::from_min_max(Pos2::new(avail.min.x, avail.max.y - 22.0), avail.max);
        ui.painter()
            .rect_filled(bar, 0.0, Color32::from_rgb(0x1f, 0x2d, 0x24));
        ui.painter().text(
            bar.left_center() + Vec2::new(8.0, 0.0),
            egui::Align2::LEFT_CENTER,
            text,
            egui::FontId::proportional(12.0),
            Color32::from_rgb(0xb8, 0xd8, 0xc0),
        );
        // Clicks in the browser, the prompt or the box over it do not dismiss it.
        let blocked = self.browser.is_some() || self.prompt.is_some() || self.error_open();
        if !blocked && self.export.is_none() && ui.input(|i| i.pointer.any_click()) {
            self.status = None;
        }
    }

    /// Turns the logo's startup animation on (task-114), except with `--screenshot`, which
    /// captures the final state.
    pub fn enable_logo_anim(&mut self) {
        self.logo_anim = self.shot.is_none();
    }

    /// Shows the animated startup screen until the worker has loaded the player and song.
    pub fn wait_for_startup(
        &mut self,
        receiver: Receiver<Startup>,
        stop: Sender<()>,
        ui: StartupUi,
    ) {
        self.startup_receiver = Some(receiver);
        self._startup_stop = Some(stop);
        self.startup_ui = Some(ui);
    }

    /// The window is the startup splash (borderless, centered, `SPLASH_SIZE`): it shows the
    /// animated wordmark at least `SPLASH_MIN_S` and becomes `main` when the panel is ready.
    pub fn splash_until_ready(&mut self, main: MainWindow) {
        self.main_window = Some(main);
    }

    /// Turns the splash window into the main window: decorations, sizes, and maximized or
    /// centered where the splash was (so it stays on the same monitor).
    fn leave_splash(&mut self, ctx: &egui::Context) {
        let Some(main) = self.main_window.take() else {
            return;
        };
        let splash = ctx.input(|i| i.viewport().outer_rect);
        ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Resizable(true));
        // Clear the splash's locked max size before raising min_inner_size (winit Wayland
        // `set_resizable(false)` sets max_inner_size to the splash size and `set_resizable(true)`
        // does not clear it, so raising min_inner_size without this triggers Wayland
        // `Invalid min/max size`).
        ctx.send_viewport_cmd(egui::ViewportCommand::MaxInnerSize(egui::Vec2::INFINITY));
        ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(main.min_inner_size));
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(main.inner_size));
        if main.maximized {
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
        } else if let Some(splash) = splash {
            let pos = splash.center() - main.inner_size / 2.0;
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(
                pos.max(egui::Pos2::ZERO),
            ));
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    fn poll_startup(&mut self, ui: &mut Ui) {
        // the splash plays the whole animation even when the worker is done sooner
        let now = ui.input(|input| input.time);
        let start = *self.startup_logo_start.get_or_insert(now);
        if self.main_window.is_some() && now - start < SPLASH_MIN_S {
            self.startup_screen(ui);
            return;
        }
        let result = self.startup_receiver.as_ref().map(Receiver::try_recv);
        match result {
            Some(Ok(startup)) => {
                self.startup_receiver = None;
                self.samples = Some(startup.samples);
                self.link = Some(startup.link);
                self.audio_health = startup.audio_health;
                self.logo_start = None;
                self.action(|app| {
                    app.start(startup.startup_song);
                    for error in startup.start_errors {
                        app.fail(error);
                    }
                    for error in startup.audio_start_errors {
                        app.notify("audio", error);
                    }
                });
                if let Some(ui) = self.startup_ui.take() {
                    self.apply_startup_ui(ui);
                }
            }
            Some(Err(TryRecvError::Empty)) => {}
            Some(Err(TryRecvError::Disconnected)) => {
                self.startup_receiver = None;
                self.fail("Startup worker stopped before the panel was ready");
            }
            None => return,
        }
        if self.startup_receiver.is_some() {
            self.startup_screen(ui);
        } else {
            self.leave_splash(&ui.ctx().clone());
        }
    }

    pub fn apply_startup_ui(&mut self, ui: StartupUi) {
        if let Some(mode) = ui.browse {
            self.open_browser(mode);
        }
        if ui.about {
            self.show_about();
        }
        if ui.info {
            self.show_info();
        }
        if ui.ai_song {
            self.show_ai_song();
            if !self.ai.idea.is_empty() {
                self.ai_generate();
            }
            if let Some(path) = self.ai.startup_answer.take() {
                self.action(|s| s.ai_load_answer(&path));
            }
        }
        if ui.play {
            self.panel.press("transport.play", 0.0);
        }
        if let Some(back) = ui.rack {
            self.master_rack.open = true;
            self.master_rack.flipped = back;
        }
        if ui.tracker {
            self.open_tracker();
        }
    }

    fn startup_screen(&mut self, ui: &mut Ui) {
        let now = ui.input(|input| input.time);
        let start = *self.startup_logo_start.get_or_insert(now);
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(Color32::from_rgb(14, 17, 22)))
            .show(ui, |ui| {
                let area = ui.max_rect();
                let splash = self.main_window.is_some();
                // the splash window is mostly logo; the maximized window keeps it moderate
                let (fw, fh) = if splash { (0.78, 0.72) } else { (0.62, 0.30) };
                let scale = (area.width() * fw / logo_anim::LOGO_W)
                    .min(area.height() * fh / logo_anim::LOGO_H)
                    .min(4.0);
                let size = Vec2::new(logo_anim::LOGO_W, logo_anim::LOGO_H) * scale;
                let logo = Rect::from_center_size(area.center(), size);
                logo_anim::paint_logo(ui, logo, logo_anim::time_now(now, Some(start)));
                if splash {
                    // a thin edge, as the borderless window has no frame of its own
                    ui.painter().rect_stroke(
                        ui.ctx().content_rect().shrink(0.5),
                        0.0,
                        egui::Stroke::new(1.0, Color32::from_rgb(0x2a, 0x30, 0x3a)),
                        egui::StrokeKind::Inside,
                    );
                }
            });
        // the logo's parts this frame drew as placeholders: `show`, which rasterizes them at
        // the end of its frames, does not run while the splash is up
        flush_part_textures(ui.ctx());
        ui.ctx().request_repaint_after(Duration::from_millis(33));
    }

    /// An app whose panel drives `link`.
    pub fn with_link(panel: Panel, link: Link, shot: Option<Shot>) -> Self {
        let mut app = Self::new(panel, shot);
        app.link = Some(link);
        app
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        egui_extras::install_image_loaders(ui.ctx());
        self.close_check(&ui.ctx().clone());
        if self.startup_receiver.is_some() {
            self.poll_startup(ui);
            if self.startup_receiver.is_some() {
                return;
            }
        }
        self.show(ui);
        self.screenshot(ui.ctx());
        if let Some(s) = &mut self.frame_stats
            && let Some(line) = s.frame(ui.input(|i| i.time), frame.info().cpu_usage)
        {
            eprintln!("{line}");
        }
    }
}

/// `ORB_UI_FRAME_STATS=1` (task-153): every 2 s, the frames drawn per second and the mean CPU
/// time of a frame (eframe's `cpu_usage`: `App::ui`, tessellation and rendering, without the
/// vsync wait), on the standard error.
#[derive(Default)]
pub struct FrameStats {
    since: Option<f64>,
    frames: u32,
    cpu: f64,
}

impl FrameStats {
    /// On when `ORB_UI_FRAME_STATS` is `1`.
    pub fn from_env() -> Option<Self> {
        std::env::var_os("ORB_UI_FRAME_STATS")
            .is_some_and(|v| v == "1")
            .then(Self::default)
    }

    /// One frame at egui time `now`; `cpu` is eframe's measure of the previous frame.
    /// Returns the line to print when 2 s of frames are counted.
    pub fn frame(&mut self, now: f64, cpu: Option<f32>) -> Option<String> {
        let since = *self.since.get_or_insert(now);
        self.frames += 1;
        self.cpu += cpu.unwrap_or(0.0) as f64;
        let dt = now - since;
        if dt < 2.0 {
            return None;
        }
        let line = format!(
            "frame stats: {:.1} frames/s, {:.2} ms CPU per frame",
            self.frames as f64 / dt,
            self.cpu * 1000.0 / self.frames as f64
        );
        *self = Self {
            since: Some(now),
            ..Self::default()
        };
        Some(line)
    }
}

#[cfg(test)]
mod frame_stats_tests {
    use super::FrameStats;

    #[test]
    fn a_line_every_two_seconds_of_frames() {
        let mut s = FrameStats::default();
        // 30 frames a second, 2 ms each
        let mut lines = vec![];
        for i in 0..=120 {
            lines.extend(s.frame(i as f64 / 30.0, Some(0.002)));
        }
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert_eq!(
            lines[0],
            "frame stats: 30.5 frames/s, 2.00 ms CPU per frame"
        );
    }
}

/// An image of the part `name` painted into `rect`.
pub(crate) fn paint_part(ui: &Ui, name: &str, rect: Rect) {
    paint_part_rotated(ui, name, rect, None);
}

/// `paint_part` multiplied by `tint` (the logo's fades, task-114).
pub(crate) fn paint_part_tinted(ui: &Ui, name: &str, rect: Rect, tint: Color32) {
    paint_part_with(ui, name, rect, None, tint);
}

/// The size to rasterize an image of `pixels` at when a side may be at most `max`: None when it
/// fits, else the size scaled down (both sides by the same factor) to fit.
fn capped_hint(pixels: Vec2, max: usize) -> Option<egui::load::SizeHint> {
    let max = max as f32;
    let big = pixels.x.max(pixels.y);
    if big <= max {
        return None;
    }
    let k = max / big;
    Some(egui::load::SizeHint::Size {
        width: (pixels.x * k).floor().max(1.0) as u32,
        height: (pixels.y * k).floor().max(1.0) as u32,
        maintain_aspect_ratio: false,
    })
}

fn missing_part(name: &str) {
    if art::report_missing(name) {
        eprintln!("OpenRB-338: no art part {name}; drawn as nothing");
    }
}

/// The textures of the art's parts by (part URI, pixel width, pixel height), kept in the
/// context's memory (`paint_part_with`, task-153). The map owns each texture (its handle:
/// egui frees a texture when its last handle drops) and drops the ones not drawn for
/// [`PART_TEXTURE_FRAMES`] frames, the sizes of a window size left behind.
///
/// A texture missing in a frame is not rasterized where it is drawn: the frame draws a
/// placeholder handle, and `flush_part_textures` rasterizes every missing part of the frame
/// at once, on all the CPU's cores, and sets the handles before the frame goes to the GPU
/// (task-179: the redesign's filters made the one-by-one rasterizing too slow). During a
/// resize a part is drawn from the texture of its last size, scaled, until the size settles.
#[derive(Clone, Default)]
pub struct PartTextures {
    map: std::collections::HashMap<(usize, u32, u32, u16), PartTexture>,
    /// The size each part (by URI) was last rasterized at: the texture a resize draws.
    latest: std::collections::HashMap<usize, (u32, u32)>,
    /// The pass of the last sweep.
    swept: u64,
    /// The textures drawn as placeholders in this frame, to rasterize (`flush_part_textures`).
    pending: Vec<PendingTexture>,
}

#[derive(Clone)]
struct PendingTexture {
    svg: &'static [u8],
    size: [u32; 2],
    /// A smaller size to rasterize first, when the full size is dense (`PREVIEW_DENSITY`): the
    /// full size follows on a background thread.
    preview: Option<[u32; 2]>,
    handle: egui::TextureHandle,
    options: egui::TextureOptions,
    /// The grain transform to apply after rasterizing; `None` keeps the original.
    grain: art::GrainTransform,
}

/// When a frame misses more than `PREVIEW_MIN_PARTS` parts and a part is denser than 1.25
/// times this many pixels per panel pixel, the part is first rasterized at this density and
/// then, on a background thread, at its full size (task-179): the window shows the whole panel
/// at once, a little soft, and sharp a moment later, instead of waiting for the filters at the
/// full size.
pub const PREVIEW_DENSITY: f32 = 1.0;
pub const PREVIEW_MIN_PARTS: usize = 8;

/// The process's start, for `ORB_UI_START_STATS` (set by `main`).
pub static PROCESS_START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

/// `ORB_UI_START_STATS=1` (task-179): prints when the first complete frame was drawn and when
/// the last part reached its full resolution, in ms since the process started.
fn start_stats(what: &str) {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *ON.get_or_init(|| std::env::var_os("ORB_UI_START_STATS").is_some_and(|v| v == "1"))
        && let Some(t0) = PROCESS_START.get()
    {
        eprintln!(
            "start stats: {what} at {:.0} ms",
            t0.elapsed().as_secs_f64() * 1000.0
        );
    }
}

/// The id under which a frame notes that its parts must be rasterized at their full size at
/// once (`--screenshot` takes no preview).
fn no_preview_id() -> egui::Id {
    egui::Id::unique("orb-ui no preview")
}

/// Rasterizes `svg` at `size` pixels as egui_extras' SVG loader does, then applies the grain
/// transform.
fn raster(svg: &[u8], size: [u32; 2], grain: art::GrainTransform) -> Option<egui::ColorImage> {
    let hint = egui::load::SizeHint::Size {
        width: size[0],
        height: size[1],
        maintain_aspect_ratio: false,
    };
    let options = resvg::usvg::Options::default();
    let mut image = egui_extras::image::load_svg_bytes_with_size(svg, hint, &options).ok()?;
    apply_grain(&mut image, grain);
    Some(image)
}

/// Applies a grain transform to an image in place.
fn apply_grain(image: &mut egui::ColorImage, grain: art::GrainTransform) {
    match grain {
        art::GrainTransform::None => {}
        art::GrainTransform::Hue(degrees) => rotate_hue(image, degrees),
        art::GrainTransform::Gray => desaturate(image, 1.0),
        art::GrainTransform::Black => desaturate(image, 0.4),
    }
}

/// Rotates every pixel's hue by `degrees` (in place), preserving lightness and saturation so the
/// metal keeps its dark, grainy look. Neutral pixels (gray/black/white) are unchanged.
fn rotate_hue(image: &mut egui::ColorImage, degrees: f32) {
    let cos = (degrees.to_radians()).cos();
    let sin = (degrees.to_radians()).sin();
    // The hue-rotate matrix of the SVG filter, applied per pixel.
    let m: [[f32; 3]; 3] = [
        [
            0.213 + cos * 0.787 - sin * 0.213,
            0.715 - cos * 0.715 - sin * 0.715,
            0.072 - cos * 0.072 + sin * 0.928,
        ],
        [
            0.213 - cos * 0.213 + sin * 0.143,
            0.715 + cos * 0.285 + sin * 0.140,
            0.072 - cos * 0.072 - sin * 0.283,
        ],
        [
            0.213 - cos * 0.213 - sin * 0.787,
            0.715 - cos * 0.715 + sin * 0.715,
            0.072 + cos * 0.928 + sin * 0.072,
        ],
    ];
    for p in &mut image.pixels {
        let (r, g, b) = (p.r() as f32, p.g() as f32, p.b() as f32);
        if is_grain_detail(r, g, b) {
            continue;
        }
        let out = [
            m[0][0] * r + m[0][1] * g + m[0][2] * b,
            m[1][0] * r + m[1][1] * g + m[1][2] * b,
            m[2][0] * r + m[2][1] * g + m[2][2] * b,
        ];
        *p = egui::Color32::from_rgb(
            out[0].round().clamp(0.0, 255.0) as u8,
            out[1].round().clamp(0.0, 255.0) as u8,
            out[2].round().clamp(0.0, 255.0) as u8,
        );
    }
}

/// Desaturates every pixel to its luminance (in place) scaled by `scale`, so the panels become a
/// neutral gray while keeping their grain.
fn desaturate(image: &mut egui::ColorImage, scale: f32) {
    for p in &mut image.pixels {
        let (r, g, b) = (p.r() as f32, p.g() as f32, p.b() as f32);
        let luma = scale * (0.213 * r + 0.715 * g + 0.072 * b);
        let l = luma.round().clamp(0.0, 255.0) as u8;
        *p = egui::Color32::from_rgb(l, l, l);
    }
}

/// The colored module plates/lights and bright lettering are part of the background SVGs;
/// keep them in their authored colors while recoloring the surrounding gray metal grain.
fn is_grain_detail(r: f32, g: f32, b: f32) -> bool {
    let high = r.max(g).max(b);
    let low = r.min(g).min(b);
    let chroma = high - low;
    let luma = 0.213 * r + 0.715 * g + 0.072 * b;
    (chroma >= 36.0 && high >= 64.0) || (luma >= 150.0 && chroma <= 28.0)
}

/// Rasterizes the jobs (svg, size, grain) on `threads` threads, the biggest first.
fn raster_all(
    jobs: &[(&'static [u8], [u32; 2], art::GrainTransform)],
    threads: usize,
) -> Vec<Option<egui::ColorImage>> {
    let mut order: Vec<usize> = (0..jobs.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(jobs[i].1[0] * jobs[i].1[1]));
    let images: Vec<std::sync::Mutex<Option<egui::ColorImage>>> =
        jobs.iter().map(|_| Default::default()).collect();
    if threads <= 1 {
        for &i in &order {
            *images[i].lock().unwrap() = raster(jobs[i].0, jobs[i].1, jobs[i].2);
        }
    } else {
        let next = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..threads.min(jobs.len()) {
                s.spawn(|| {
                    loop {
                        let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(&i) = order.get(k) else {
                            break;
                        };
                        let image = raster(jobs[i].0, jobs[i].1, jobs[i].2);
                        *images[i].lock().unwrap() = image;
                    }
                });
            }
        });
    }
    images
        .into_iter()
        .map(|m| m.into_inner().unwrap())
        .collect()
}

/// How long after the last change of the panel's pixel size a resize counts as going on: the
/// parts are drawn from the textures of their old size until then (task-179).
pub const RESIZE_SETTLE_S: f64 = 0.3;

#[derive(Clone)]
struct PartTexture {
    handle: egui::TextureHandle,
    source_size: Vec2,
    /// The egui pass it was last drawn in.
    used: u64,
}

/// A part texture not drawn for this many frames is dropped.
pub const PART_TEXTURE_FRAMES: u64 = 120;

impl PartTextures {
    fn id() -> egui::Id {
        egui::Id::unique("orb-ui part textures")
    }

    /// How many part textures the context's map holds (tests).
    pub fn count(ctx: &egui::Context) -> usize {
        ctx.data_mut(|d| {
            d.get_temp_mut_or_default::<PartTextures>(Self::id())
                .map
                .len()
        })
    }

    /// The texture of `key` drawn in pass `pass`, if the map has it. Once per
    /// [`PART_TEXTURE_FRAMES`] passes the textures unused that long are dropped.
    fn get(&mut self, key: &(usize, u32, u32, u16), pass: u64) -> Option<egui::load::SizedTexture> {
        if pass >= self.swept + PART_TEXTURE_FRAMES {
            self.swept = pass;
            self.map.retain(|_, t| t.used + PART_TEXTURE_FRAMES > pass);
        }
        let t = self.map.get_mut(key)?;
        t.used = pass;
        Some(egui::load::SizedTexture::new(t.handle.id(), t.source_size))
    }

    /// The texture of the part `uri` at the size it was last rasterized at, if it is kept.
    fn last_size(&mut self, uri: usize, hue: u16, pass: u64) -> Option<egui::load::SizedTexture> {
        let &(w, h) = self.latest.get(&uri)?;
        self.get(&(uri, w, h, hue), pass)
    }
}

/// Rasterizes the part textures the frame drew as placeholders, on all the CPU's cores (one
/// thread where there are no threads, as in a browser), and sets their images. `App::show`
/// calls it at the end of every frame; a frame drawn outside it calls it before its next part.
pub fn flush_part_textures(ctx: &egui::Context) {
    let pending = ctx.data_mut(|d| {
        std::mem::take(
            &mut d
                .get_temp_mut_or_default::<PartTextures>(PartTextures::id())
                .pending,
        )
    });
    if pending.is_empty() {
        return;
    }
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    // Previews when many parts are missing at once (the start, the end of a resize), not for
    // a part or two (a piece of the logo fading in). Where there are no threads (a browser)
    // there is no background refinement either.
    let preview = threads > 1
        && pending.len() > PREVIEW_MIN_PARTS
        && !ctx.data(|d| d.get_temp(no_preview_id()).unwrap_or(false));
    let now: Vec<_> = pending
        .iter()
        .map(|p| {
            (
                p.svg,
                p.preview.filter(|_| preview).unwrap_or(p.size),
                p.grain,
            )
        })
        .collect();
    let images = raster_all(&now, threads);
    let mut later = Vec::new();
    for (mut p, image) in pending.into_iter().zip(images) {
        if let Some(image) = image {
            p.handle.set(image, p.options);
        }
        if preview && p.preview.is_some() {
            later.push(p);
        }
    }
    if later.is_empty() {
        return;
    }
    // the full sizes, on a background thread; a texture dropped meanwhile is set for nothing
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let jobs: Vec<_> = later.iter().map(|p| (p.svg, p.size, p.grain)).collect();
        let images = raster_all(&jobs, threads);
        for (mut p, image) in later.into_iter().zip(images) {
            if let Some(image) = image {
                p.handle.set(image, p.options);
            }
        }
        start_stats("all parts at full resolution");
        ctx.request_repaint();
    });
}

pub(crate) fn paint_part_rotated(ui: &Ui, name: &str, rect: Rect, rot: Option<(f32, Vec2)>) {
    paint_part_with(ui, name, rect, rot, Color32::WHITE);
}

/// The cache tag of a grain transform: 0 for none, 1 for gray, 2 for black, and hue + 3 for a
/// hue shift.
fn grain_key(grain: art::GrainTransform) -> u16 {
    match grain {
        art::GrainTransform::None => 0,
        art::GrainTransform::Gray => 1,
        art::GrainTransform::Black => 2,
        art::GrainTransform::Hue(h) => (h.rem_euclid(360.0) as u16).wrapping_add(3),
    }
}

/// The texture of `svg` (whose URI is `uri`) at `pixels`, from the context's map, or a new
/// placeholder whose image `flush_part_textures` rasterizes at the end of the frame. While the
/// window is being resized a missing size is drawn from the part's last texture instead.
pub(crate) fn part_texture(
    ctx: &egui::Context,
    uri: &'static str,
    svg: &'static [u8],
    pixels: Vec2,
    units: Vec2,
    options: egui::TextureOptions,
    grain: art::GrainTransform,
) -> Option<egui::load::SizedTexture> {
    let pass = ctx.cumulative_pass_nr();
    let (now, max) = ctx.input(|i| (i.time, i.max_texture_side));
    let (until, first) = ctx.data(|d| {
        (
            d.get_temp(resize_id()).unwrap_or(f64::NEG_INFINITY),
            d.get_temp(first_frame_id()).unwrap_or(false),
        )
    });
    let resizing = now < until;
    let grain_key = grain_key(grain);
    let key = (
        uri.as_ptr() as usize,
        pixels.x as u32,
        pixels.y as u32,
        grain_key,
    );
    let found = ctx.data_mut(|d| {
        let t = d.get_temp_mut_or_default::<PartTextures>(PartTextures::id());
        t.get(&key, pass).or_else(|| {
            resizing
                .then(|| t.last_size(key.0, grain_key, pass))
                .flatten()
        })
    });
    if found.is_some() || first {
        return found;
    }
    // A rect too big (a frame drawn before the window settles, a huge window, a high density)
    // would make a texture wider than the GPU allows, which wgpu refuses with a panic.
    // Rasterize it smaller then and let egui scale the texture up: a part this big is mostly
    // plain fill.
    let size = match capped_hint(pixels, max) {
        Some(egui::load::SizeHint::Size { width, height, .. }) => [width, height],
        _ => [pixels.x.max(1.0) as u32, pixels.y.max(1.0) as u32],
    };
    // dense: a preview at PREVIEW_DENSITY first (`flush_part_textures`)
    let preview = (size[0] as f32 > 1.25 * PREVIEW_DENSITY * units.x).then(|| {
        let p = (units * PREVIEW_DENSITY).round();
        [p.x.max(1.0) as u32, p.y.max(1.0) as u32]
    });
    let blank = egui::ColorImage::filled([1, 1], Color32::TRANSPARENT);
    let handle = ctx.load_texture(uri, blank, options);
    let texture = egui::load::SizedTexture::new(handle.id(), pixels);
    ctx.data_mut(|d| {
        let t = d.get_temp_mut_or_default::<PartTextures>(PartTextures::id());
        t.pending.push(PendingTexture {
            svg,
            size,
            preview,
            handle: handle.clone(),
            options,
            grain,
        });
        t.map.insert(
            key,
            PartTexture {
                handle,
                source_size: pixels,
                used: pass,
            },
        );
        t.latest.insert(key.0, (key.1, key.2));
    });
    Some(texture)
}

/// Whether the frame's parts are drawn from textures of their own size: not in the window's
/// first frame (a missing part is not drawn) nor during a resize (the last size's is).
pub(crate) fn parts_settled(ctx: &egui::Context) -> bool {
    let now = ctx.input(|i| i.time);
    ctx.data(|d| {
        now >= d.get_temp(resize_id()).unwrap_or(f64::NEG_INFINITY)
            && !d.get_temp(first_frame_id()).unwrap_or(false)
    })
}

/// The physical pixels per point of what `ui` paints: the window's density times the scale of
/// its layer's transform (the zoomed Master Rack's, task-209), so a part drawn in a scaled
/// layer is rasterized at its size on the screen. The window's density in a layer without one.
pub(crate) fn layer_pixels_per_point(ui: &Ui) -> f32 {
    ui.pixels_per_point() * layer_scale(ui)
}

/// The scale of the transform of `ui`'s layer (the zoomed Master Rack's zoom); 1 without one.
pub(crate) fn layer_scale(ui: &Ui) -> f32 {
    ui.ctx()
        .layer_transform_to_global(ui.layer_id())
        .map_or(1.0, |t| t.scaling)
}

/// The textures of the part `uri` the context's map holds, with the size each was asked for
/// (tests).
#[cfg(test)]
pub(crate) fn part_texture_ids(
    ctx: &egui::Context,
    uri: &'static str,
) -> Vec<(egui::TextureId, [u32; 2])> {
    ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<PartTextures>(PartTextures::id())
            .map
            .iter()
            .filter(|(k, _)| k.0 == uri.as_ptr() as usize)
            .map(|(k, t)| (t.handle.id(), [k.1, k.2]))
            .collect()
    })
}

/// Makes `ctx`'s parts rasterize at their full size at once, without previews (as
/// `--screenshot` does), so a test reads the final textures (tests).
#[cfg(test)]
pub(crate) fn no_previews(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(no_preview_id(), true));
}

#[cfg(test)]
mod part_texture_tests {
    use super::*;

    /// A part asked for at a new size (a zoom change of the Master Rack, a resize) is
    /// rasterized once at it, and the texture of the size no longer drawn goes with the sweep
    /// after `PART_TEXTURE_FRAMES` frames: a zoom change leaks nothing (task-209).
    #[test]
    fn a_size_no_longer_drawn_is_dropped_by_the_sweep() {
        let part = art::part("knob_303_body").expect("the knob");
        let ctx = egui::Context::default();
        let frame = |side: f32| {
            let mut out = ctx.run_ui(Default::default(), |ui| {
                let units = Vec2::new(part.w, part.h);
                let linear = egui::TextureOptions::LINEAR;
                let pixels = Vec2::splat(side);
                let none = art::GrainTransform::None;
                part_texture(ui.ctx(), part.uri, part.svg, pixels, units, linear, none);
            });
            out.textures_delta.clear();
            flush_part_textures(&ctx);
        };
        let sizes = || {
            let mut s: Vec<[u32; 2]> = part_texture_ids(&ctx, part.uri)
                .into_iter()
                .map(|(_, s)| s)
                .collect();
            s.sort_unstable();
            s
        };
        // the frames the sweep (once per PART_TEXTURE_FRAMES) takes to drop a texture
        let settle = |side: f32| {
            for _ in 0..2 * PART_TEXTURE_FRAMES + 2 {
                frame(side);
            }
        };
        for _ in 0..3 {
            frame(42.0);
        }
        assert_eq!(sizes(), [[42, 42]]);
        // 1x to 1.5x: the new size is added, the old one goes
        frame(63.0);
        assert_eq!(sizes(), [[42, 42], [63, 63]]);
        settle(63.0);
        assert_eq!(sizes(), [[63, 63]]);
        assert_eq!(PartTextures::count(&ctx), 1);
        // and back
        frame(42.0);
        assert_eq!(sizes(), [[42, 42], [63, 63]]);
        settle(42.0);
        assert_eq!(sizes(), [[42, 42]]);
    }
}

/// The id under which `App::show` keeps the egui time a resize counts as going on until.
fn resize_id() -> egui::Id {
    egui::Id::unique("orb-ui resize until")
}

/// The id under which `App::show` notes that this is the window's first frame.
fn first_frame_id() -> egui::Id {
    egui::Id::unique("orb-ui first frame")
}

/// Whether `name` is one of the classic skin's grainy panel backgrounds, whose hue the grain
/// setting changes. The wood sides and the controls stay as they are.
fn is_grain_part(name: &str) -> bool {
    name == "bg_transport"
        || name == "bg_tb303"
        || name == "bg_tr808"
        || name == "bg_tr909"
        || name.starts_with("bg_pattern_")
        || name.starts_with("bg_mixer_")
        || matches!(
            name,
            "bg_master" | "bg_pcf" | "bg_delay" | "bg_dist" | "bg_comp"
        )
}

/// The grain transform for `name`. The TB-303 and TR-909 plates keep their brightness under the
/// black preset: they desaturate to gray without darkening.
fn grain_for_part(name: &str) -> art::GrainTransform {
    match art::grain() {
        art::GrainTransform::Black if matches!(name, "bg_tb303" | "bg_tr909") => {
            art::GrainTransform::Gray
        }
        g => g,
    }
}

fn paint_part_with(ui: &Ui, name: &str, rect: Rect, rot: Option<(f32, Vec2)>, tint: Color32) {
    // A part name no art has (a state the panel does not foresee) draws nothing: it must not
    // close the app (task-156). It is reported once per name.
    let Some(part) = art::part(name) else {
        missing_part(name);
        return;
    };
    paint_art(ui, part, rect, rot, tint);
}

/// Paints the art of `part` for the control's rectangle `rect`, turned by `rot` (an angle and
/// the pivot in the control's rectangle) and multiplied by `tint`.
pub(crate) fn paint_art(
    ui: &Ui,
    part: art::Part,
    rect: Rect,
    rot: Option<(f32, Vec2)>,
    tint: Color32,
) {
    // The classic skin's grainy panels take the chosen tone; everything else is untouched.
    let grain =
        if art::ui_variant() == crate::settings::UiVariant::Classic && is_grain_part(part.name) {
            grain_for_part(part.name)
        } else {
            art::GrainTransform::None
        };
    // `rect` is the control's rectangle; the art reaches `bleed` panel pixels beyond it.
    let k = rect.width() / part.w.max(f32::EPSILON);
    let art = rect.expand(part.bleed * k);
    // The SVG is rasterized at the art's size in pixels, once per size, as egui_extras' SVG
    // loader does it (`load_svg_bytes_with_size` with the default options); the texture is
    // then found here, not through the loaders (task-153: their lookup and `include_bytes`
    // were most of a part's cost per frame).
    let ctx = ui.ctx();
    let ppp = layer_pixels_per_point(ui);
    let pixels = (art.round_to_pixels(ppp).size() * ppp).round();
    let units = Vec2::new(part.w, part.h) + Vec2::splat(2.0 * part.bleed);
    let linear = egui::TextureOptions::LINEAR;
    let Some(texture) = part_texture(ctx, part.uri, part.svg, pixels, units, linear, grain) else {
        return;
    };
    let mut options = egui::ImageOptions {
        tint,
        ..Default::default()
    };
    if let Some((angle, origin)) = rot {
        // the pivot is given in the control's rectangle; the image is the art's
        let b = part.bleed;
        let pivot = Vec2::new(
            (origin.x * part.w + b) / (part.w + 2.0 * b),
            (origin.y * part.h + b) / (part.h + 2.0 * b),
        );
        options.rotation = Some((egui::emath::Rot2::from_angle(angle), pivot));
    }
    // the art's rectangle on the pixels it was rasterized for: `Image::paint_at` would round it
    // to the window's pixels, which in the zoomed Master Rack's layer are not the screen's and
    // stretch the texture by up to a pixel (task-209); without a zoom it is the same rectangle
    egui::paint_texture_at(ui.painter(), art.round_to_pixels(ppp), &options, &texture);
}

/// The audio failure message: the reason, and on Linux a hint to change the audio configuration.
fn audio_error_text(why: &str) -> String {
    let mut text = format!("Audio output: {why}");
    if cfg!(target_os = "linux") {
        text.push_str(concat!(
            "\n\nLinux: the audio output stopped. Check Options > Audio Output (host, device ",
            "and sample rate; a change applies after restart), and that ALSA, PipeWire or ",
            "PulseAudio is running on the system."
        ));
    }
    text
}

impl App {
    /// Reports once, in the message box, that the sound has stopped for good (the rule of
    /// `orb_player::output::Health`); a transient stream error that the sound survives is only
    /// logged by the stream. It runs on every frame, so a device lost while the UI is idle is
    /// reported on the next frame it repaints.
    fn check_audio(&mut self) {
        if self.audio_reported {
            return;
        }
        if let Some(why) = self.audio_health.as_ref().and_then(|h| h.failure()) {
            self.audio_reported = true;
            self.fail(audio_error_text(&why));
        }
    }

    /// Draws the whole panel in the free area of `ui` and handles the input.
    pub fn show(&mut self, ui: &mut Ui) {
        self.check_audio();
        // The theme is always dark (task-127): the colors of the windows assume it. Set on
        // every frame, so a system theme that changes at run time cannot switch it back.
        if ui.ctx().options(|o| o.theme_preference) != egui::ThemePreference::Dark {
            ui.ctx().set_theme(egui::ThemePreference::Dark);
        }
        // a frame drawn outside `show` may have left part textures to rasterize
        flush_part_textures(ui.ctx());
        let mut avail = ui.ctx().content_rect();
        if self.menu {
            // the panel takes the window below the menu bar
            avail.min.y += MENU_H;
        }
        let ppp = ui.ctx().pixels_per_point();
        let view = View::fit(avail, ppp);
        let now = ui.input(|i| i.time);
        self.track_resize(ui.ctx(), view.scale * ppp, now);
        crate::backdrop::paint(ui, avail, &view);
        // a control of the panel held on the rack's machine plates (drawn after the panel) stays
        // held in the next frame's sync
        self.panel.held = self.master_rack.machines.held();

        // While the file browser, the prompt or the error box is open the panel takes no keys
        // and no clicks of its own.
        if self.browser.is_none() && self.prompt.is_none() && !self.error_open() {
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

            if shortcuts::consume(ui, &shortcuts::NEW) {
                self.new_song();
            } else if shortcuts::consume(ui, &shortcuts::OPEN) {
                self.open_browser(Mode::OpenSong);
            } else if shortcuts::consume(ui, &shortcuts::SAVE) {
                self.save();
            } else if shortcuts::consume(ui, &sc_copy_pat) {
                if self.panel.transport.song_mode {
                    self.copy_song_mode(
                        crate::clipboard::CopyFilter::MachinePattern(self.panel.focus),
                        false,
                    );
                }
            } else if shortcuts::consume(ui, &sc_copy_knobs) {
                if self.panel.transport.song_mode {
                    self.copy_song_mode(
                        crate::clipboard::CopyFilter::MachineKnobs(self.panel.focus),
                        false,
                    );
                }
            } else if shortcuts::consume(ui, &sc_copy_all) {
                if self.panel.transport.song_mode {
                    self.copy_song_mode(crate::clipboard::CopyFilter::AllPatterns, false);
                }
            } else if shortcuts::consume(ui, &sc_copy_fx) {
                if self.panel.transport.song_mode {
                    self.copy_song_mode(crate::clipboard::CopyFilter::MixerFx, false);
                }
            } else if !ui.ctx().text_edit_focused() && shortcuts::consume(ui, &sc_copy) {
                // (in a text box, Copy and Paste are the box's: the AI Song window, task-232)
                if self.panel.transport.song_mode {
                    self.copy_song_mode(
                        crate::clipboard::CopyFilter::MachineAll(self.panel.focus),
                        false,
                    );
                } else {
                    self.copy_pattern_mode();
                }
            } else if !ui.ctx().text_edit_focused() && shortcuts::consume(ui, &sc_paste) {
                self.paste();
            } else {
                // Ctrl/Cmd+F and +G: the Options menu's two keyboard modes.
                if shortcuts::consume(ui, &shortcuts::KEYS_SYNTH) {
                    self.key_mode = KeyMode::Synth;
                }
                if shortcuts::consume(ui, &shortcuts::KEYS_PATTERNS) {
                    self.key_mode = KeyMode::Patterns;
                }
                if ui.ctx().text_edit_focused() || self.tracker.wants_keys() {
                    // typing in a text field (File > Info, task-117) or in ORB-TKR's grid: the
                    // other keys are the field's, not the panel's
                    self.holds.clear();
                } else {
                    self.keyboard(ui);
                }
                self.focus_click(ui, &view);
            }
        } else {
            self.holds.clear();
        }

        for (name, x, y) in layout::backgrounds() {
            let (w, h) = part_size(name);
            if name == logo_anim::LOGO_PART {
                // once per app start, from the first frame the logo is drawn
                if self.logo_anim && self.logo_start.is_none() {
                    self.logo_start = Some(now);
                }
                let t = logo_anim::time_now(now, self.logo_start.filter(|_| self.logo_anim));
                logo_anim::paint_logo(ui, view.rect(x, y, w, h), t);
                continue;
            }
            paint_part(ui, name, view.rect(x, y, w, h));
        }
        for r in 0..4 {
            let (x, y, w, h) = layout::focus_bar(r);
            let name = if self.panel.focus == r {
                "focus_on"
            } else {
                "focus_off"
            };
            paint_part(ui, name, view.rect(x, y, w, h));
        }

        let ctls = std::mem::take(&mut self.ctls);
        for c in &ctls {
            self.control(ui, &view, c, now);
        }
        self.ctls = ctls;
        for (name, x, y, w, h) in layout::foregrounds_for(self.settings.ui_variant) {
            paint_part(ui, name, view.rect(x, y, w, h));
        }
        self.drum_strips(ui, &view);
        self.instrument_selection(ui, &view);
        // once a frame: the rack's plates below take the same
        let automated = self.automated_controls();
        self.automated_frames(ui, &view, &automated);

        // Send what was done, take what the engine did (the panel follows playback).
        self.note_edits();
        if let Some(link) = &mut self.link {
            let before = link.recorded_revision();
            link.sync(&mut self.panel);
            // a merge of the recording changed the song's tracks: an edit
            self.doc.modified |= link.recorded_revision() != before;
        }
        // the 303's lit note in pitch mode goes out by itself
        if let Some(t) = self.panel.next_change(now) {
            ui.ctx()
                .request_repaint_after(Duration::from_secs_f64(t - now));
        }
        self.status_bar(ui);
        let ctx = ui.ctx().clone();
        // before everything that takes keys, which it takes away (the box is drawn above all)
        self.error_box_ui(&ctx);
        if self.menu {
            self.menu_bar(ui);
        }
        self.browse(&ctx);
        self.prompt_ui(&ctx);
        self.info_ui(&ctx);
        self.ai_song_ui(&ctx);
        self.about_ui(&ctx);
        self.key_help_ui(&ctx);
        self.mod_info_ui(&ctx);
        self.automation_editor_ui(&ctx);
        self.all_automation_ui(&ctx);
        self.pattern_automation_ui(&ctx);
        self.patterns_overview_ui(&ctx);
        self.tb303_editor_ui(&ctx);
        self.drum_editor_ui(&ctx);
        self.tracker_ui(&ctx);
        if let Some(link) = &mut self.link {
            self.master_rack.meters = link.player().snapshot().master_rack_meters;
        }
        // where the panel is drawn: the window below the menu bar (as in `ui`)
        let mut panel_area = ctx.content_rect();
        if self.menu {
            panel_area.min.y += MENU_H;
        }
        let panel = View::fit(panel_area, ctx.pixels_per_point()).rect(0.0, 0.0, PANEL_W, PANEL_H);
        let mut machines = std::mem::take(&mut self.master_rack.machines);
        machines.follow(&self.panel, |id| self.is_automated(&automated, id));
        self.master_rack.machines = machines;
        if crate::masterrack::show(&ctx, &mut self.master_rack, panel) {
            self.send_rack();
        }
        self.machine_moves(ui);
        self.note_rack_edit();
        if let Some(text) = self.master_rack.notice.take() {
            self.status = Some(text);
        }
        // the rack's top bar: its skin, zoom and cable animation (the zoom once the slider is
        // let go, so a drag writes the file once)
        // and ORB-TKR's zoom (task-223)
        let rack = &self.master_rack;
        let tracker_zoom = self.tracker.zoom;
        if rack.texture != self.settings.rack_texture
            || rack.cable_anim != self.settings.rack_cable_anim
            || (rack.zoom != self.settings.rack_zoom && !ctx.input(|i| i.pointer.any_down()))
            || tracker_zoom != self.settings.tracker_zoom
            || self.tracker.vu_mode != self.settings.tracker_vu_mode
        {
            self.settings.tracker_vu_mode = self.tracker.vu_mode;
            self.settings.rack_texture = rack.texture;
            self.settings.rack_cable_anim = rack.cable_anim;
            self.settings.rack_zoom = rack.zoom;
            self.settings.tracker_zoom = tracker_zoom;
            if let Err(e) = self.settings.save() {
                self.fail(e);
            }
        }
        if let Some(request) = self.master_rack.request.take() {
            self.rack_request(request);
        }
        self.poll_export(&ctx);
        self.update_title(&ctx);
        self.close_if_allowed(&ctx);
        // last, after everything that may have replaced the song or sent a command
        self.repaint_for_engine(&ctx);
        // the part textures this frame drew as placeholders, rasterized together
        flush_part_textures(&ctx);
        self.shown += 1;
        if self.shown == 2 {
            // the first frame draws no part (`track_resize`): the second is the first complete
            start_stats("first complete frame");
        }
    }

    /// The repaint rule (task-153, task-186, docs/ui_spec.md section 16): at the meter rate
    /// while the engine's side of the panel moves, else not at all (input repaints).
    ///
    /// The panel is drawn before the frame's sync and before the menus and windows that replace
    /// the song, so frames follow each send of commands and each moving frame, with no input to
    /// ask for them: two after the last one, the first of which may be the one whose sync takes
    /// the engine's values and the second draws them. Without a working audio stream the
    /// snapshot never moves, and only a send asks.
    fn repaint_for_engine(&mut self, ctx: &egui::Context) {
        let Some(link) = &mut self.link else {
            return;
        };
        let sound = self.audio_health.is_some() && !self.audio_reported;
        let sent = link.sends() != self.seen_sends;
        self.seen_sends = link.sends();
        // asked in every frame with sound, sent or not: it keeps the LEDs it compares with
        let moves = sound && link.moving(&self.panel);
        let moving = sent || moves;
        if moving || self.was_moving {
            ctx.request_repaint_after(METER_FRAME);
        }
        self.was_moving = moving;
    }

    /// Notes a change of the panel's pixel scale (a resize, a move to another display): until
    /// it has not changed for `RESIZE_SETTLE_S`, a part missing at the new size is drawn from
    /// its texture at the old size, and the frame after the settling rasterizes the new size.
    ///
    /// The window's first frame rasterizes nothing: eframe draws it before the window has its
    /// size (a content area of 20000 x 20000 points was seen on macOS, task-179), and the
    /// filtered parts at that size took seconds. It draws the desk only and asks for the next
    /// frame at once.
    fn track_resize(&mut self, ctx: &egui::Context, px_scale: f32, now: f64) {
        let first = self.last_px_scale.is_none();
        if self
            .last_px_scale
            .is_some_and(|s| (s - px_scale).abs() > 1e-4)
        {
            self.resize_until = now + RESIZE_SETTLE_S;
        }
        self.last_px_scale = Some(px_scale);
        let until = self.resize_until;
        let shot = self.shot.is_some();
        ctx.data_mut(|d| {
            d.insert_temp(resize_id(), until);
            d.insert_temp(first_frame_id(), first);
            // a screenshot takes the parts at their full size, no preview
            d.insert_temp(no_preview_id(), shot);
        });
        if first {
            ctx.request_repaint();
        } else if now < until {
            ctx.request_repaint_after(Duration::from_secs_f64(until - now));
        }
    }

    /// The computer keyboard (`keys`): a key press acts like a mouse press on its button, a
    /// held repeat button keeps repeating, and the button shows pressed while the key is down.
    /// Auto-repeat events and keys with Ctrl or Cmd (the menu's shortcuts) are ignored, as the
    /// original's handlers do.
    fn keyboard(&mut self, ui: &Ui) {
        let (events, now, focused) = ui.input(|i| (i.events.clone(), i.time, i.focused));
        if !focused {
            self.holds.clear();
        }
        for ev in events {
            let egui::Event::Key {
                key,
                physical_key,
                pressed,
                repeat,
                modifiers,
            } = ev
            else {
                continue;
            };
            let k = keys::position(key, physical_key);
            if !pressed {
                self.holds.retain(|h| h.key != k);
                continue;
            }
            if repeat || modifiers.command || modifiers.ctrl {
                continue;
            }
            // with the Master Rack open, Tab turns the rack around (as in Reason); with it
            // closed Tab stays the 303's tap key. A text field with the focus keeps its Tab.
            if k == egui::Key::Tab
                && !modifiers.shift
                && self.master_rack.open
                && !ui.ctx().egui_wants_keyboard_input()
            {
                self.master_rack.flip();
                // the Tab is the rack's: egui would also move the focus to the next widget,
                // and once that is a text field it keeps every later Tab from the rack
                ui.ctx().memory_mut(|m| {
                    m.move_focus(egui::FocusDirection::None);
                    if let Some(id) = m.focused() {
                        m.surrender_focus(id);
                    }
                });
                continue;
            }
            if let Some(a) = keys::map(k, modifiers.shift, self.key_mode, self.panel.focus) {
                self.act(k, a, now);
            }
        }
        // The held repeat buttons: the held-button schedule of the mouse.
        let mut holds = std::mem::take(&mut self.holds);
        for h in &mut holds {
            if let Some((id, t0, taken)) = &mut h.arrow {
                let total = 1 + behavior::repeat_extra_steps(((now - *t0) * 1000.0) as u32);
                while *taken < total {
                    self.panel.arrow(id);
                    *taken += 1;
                }
                ui.ctx().request_repaint_after(Duration::from_millis(16));
            }
        }
        self.holds = holds;
    }

    fn act(&mut self, k: Key, action: Action, now: f64) {
        // (a press without the release before it, e.g. after the window lost the focus)
        self.holds.retain(|h| h.key != k);
        let mut hold = Hold {
            key: k,
            id: None,
            arrow: None,
        };
        match action {
            Action::PlayStop => {
                let id = if self.panel.transport.playing {
                    "transport.stop"
                } else {
                    "transport.play"
                };
                self.panel.press(id, now);
                hold.id = Some(id.into());
            }
            Action::Press(id) => {
                self.panel.press(&id, now);
                hold.id = Some(id);
            }
            Action::Arrow(id) => {
                self.panel.arrow(id);
                hold.id = Some(id.into());
                hold.arrow = Some((id, now, 1));
            }
            Action::Locate(end) => self.panel.locate_loop(end),
            // Up from row 1 goes to row 4 and Down from row 4 to row 1 (`sub_42D1D3`).
            Action::Focus(d) => {
                self.panel.focus = (self.panel.focus as i32 + d).rem_euclid(4) as usize
            }
            Action::Tap303(rest) => self.panel.tap_303(self.panel.focus, rest),
            Action::TapDrum(i) => self.panel.tap_drum(self.panel.focus == 2, i),
        }
        self.holds.push(hold);
    }

    /// Whether a computer key that is down holds the button `id` pressed.
    pub fn key_held(&self, id: &str) -> bool {
        self.holds.iter().any(|h| h.id.as_deref() == Some(id))
    }

    /// A click anywhere inside a row gives the row the focus (`sub_42ADBB`).
    fn focus_click(&mut self, ui: &Ui, view: &View) {
        let pressed = ui.input(|i| {
            i.pointer
                .button_pressed(egui::PointerButton::Primary)
                .then(|| i.pointer.press_origin())
                .flatten()
        });
        if let Some(p) = pressed {
            let p = view.to_panel(p);
            if let Some(r) = layout::row_at(p.x, p.y) {
                self.panel.focus = r;
            }
            // the logo (`sub_42A799`) plays the mod's startup sound, whatever the preference
            // (it sends msg 58 without testing it, 0x42A7D3..0x42A7F1)
            if layout::on_logo(p.x, p.y)
                && let Some(link) = &mut self.link
            {
                link.startup_sound();
            }
        }
    }

    /// Options > Show Automated Controls: what the song automates somewhere, as (track,
    /// controller); nothing with the option off. An event at tick 0 is the song's starting value,
    /// not automation (as ORB-TKR counts it).
    fn automated_controls(&self) -> HashSet<(usize, u8)> {
        let Some(link) = self.link.as_ref().filter(|_| self.settings.show_automation) else {
            return HashSet::new();
        };
        link.loaded_tracks()
            .iter()
            .enumerate()
            .flat_map(|(track, events)| {
                events
                    .iter()
                    .filter(|e| e.tick > 0)
                    .map(move |e| (track, e.ctrl))
            })
            .collect()
    }

    /// Whether the panel's control `id` is one of `automated` ([`Self::automated_controls`]).
    fn is_automated(&self, automated: &HashSet<(usize, u8)>, id: &str) -> bool {
        !automated.is_empty()
            && self
                .link
                .as_ref()
                .and_then(|l| l.resolve_control(id))
                .is_some_and(|(device, ctrl)| automated.contains(&(device.id() as usize, ctrl)))
    }

    /// A green frame on each automated control of the panel. The Master Rack's machine plates
    /// draw theirs ([`automated_frame`]).
    fn automated_frames(&self, ui: &Ui, view: &View, automated: &HashSet<(usize, u8)>) {
        for c in &self.ctls {
            if !matches!(c.kind.as_str(), "area" | "steps" | "modview")
                && self.is_automated(automated, &c.id)
            {
                automated_frame(ui, view.rect(c.x, c.y, c.w, c.h));
            }
        }
    }

    fn control(&mut self, ui: &mut Ui, view: &View, c: &Ctl, now: f64) {
        let rect = view.rect(c.x, c.y, c.w, c.h);
        match c.kind.as_str() {
            "area" | "steps" => {}
            "modview" => {
                paint_part(ui, &c.part, rect);
                self.mod_view(ui, view, c);
            }
            "knob" => self.knob(ui, view, c, rect),
            "fader" => self.fader(ui, view, c, rect),
            "display" => {
                let r = self.hit(ui, c, rect);
                self.automation_gestures(ui, &c.id, &r);
                // n cells of 9 x 16, centered in the display's well
                let n = (c.w / 9.0) as usize;
                let frames = behavior::digit_frames(self.panel.display(&c.id), n);
                let x0 = c.x + (c.w - 9.0 * n as f32) / 2.0;
                for (i, f) in frames.into_iter().enumerate() {
                    let x = x0 + 9.0 * i as f32;
                    paint_part(ui, f, view.rect(x, c.y, 9.0, 16.0));
                }
            }
            "led" | "meter" => {
                let name = self.panel.part_name(c, false, now);
                paint_part(ui, &name, rect);
            }
            kind => {
                let r = self.hit(ui, c, rect);
                self.automation_gestures(ui, &c.id, &r);
                let down = Self::primary_pointer_down(ui, &r) || self.key_held(&c.id);
                match kind {
                    "repeat" | "wind" => self.repeat(ui, c, &r),
                    "switch" | "toggle" | "radio" | "trigger" | "grid" => {
                        if self.first_press(ui, c, &r) {
                            self.panel.press(&c.id, now);
                        }
                    }
                    // A click anywhere on a two-position switch flips the position it shows.
                    "hswitch" | "vswitch" if self.first_press(ui, c, &r) => {
                        let v = 1 - self.panel.switch_position(&c.id);
                        self.panel.set_switch(&c.id, v);
                    }
                    _ => {}
                }
                let name = self.panel.part_name(c, down, now);
                paint_part(ui, &name, rect);
            }
        }
    }

    /// The 808's mod window: the current kit's `splash.jpg` (the embedded standard mod's for the
    /// built-in kit) in the 76 x 76 square at the top under the window's glass, the song's mod
    /// name under it.
    fn mod_view(&mut self, ui: &Ui, view: &View, c: &Ctl) {
        let (px, py, side) = MOD_PICTURE;
        let r = view.rect(c.x + px, c.y + py, side, side);
        if let Some(tex) = self.splash_texture(ui.ctx()) {
            Image::new((tex.id(), r.size())).paint_at(ui, r);
        }
        paint_part(ui, "mod_view_glass", r);
        let top = c.y + MOD_NAME_TOP;
        let r = view.rect(c.x + 2.0, top, c.w - 4.0, c.y + c.h - top - 1.0);
        let galley = ui.painter().layout(
            self.doc.mod_name.clone(),
            egui::FontId::proportional(6.6 * view.scale),
            Color32::from_rgb(0xe8, 0xe2, 0xc2),
            r.width(),
        );
        let pos = centered_in(r, galley.size());
        ui.painter()
            .with_clip_rect(r)
            .galley(pos, galley, Color32::WHITE);
    }

    /// The splash picture of the kit that plays, as a texture (cached per kit, shared by the
    /// 808's mod window and Mods > Info); None when there is none.
    pub(crate) fn splash_texture(&mut self, ctx: &egui::Context) -> Option<egui::TextureHandle> {
        if self.splash.as_ref().is_none_or(|(k, _)| *k != self.doc.kit) {
            let tex = crate::session::splash_image(&self.doc.kit)
                .map(|c| ctx.load_texture("mod-splash", c, egui::TextureOptions::LINEAR));
            self.splash = Some((self.doc.kit.clone(), tex));
        }
        self.splash.as_ref().and_then(|(_, t)| t.clone())
    }

    fn hit(&self, ui: &mut Ui, c: &Ctl, rect: Rect) -> Response {
        // The kind is part of the key: the 303's accent knob and accent flag button share
        // the layout id `tb303_N.accent`.
        ui.interact(
            rect,
            egui::Id::unique(("hit", &c.kind, &c.id)),
            Sense::click_and_drag(),
        )
    }

    /// True when the middle button goes down while hovering `r`, used as a fallback for
    /// `Response::middle_clicked()` under `Sense::click_and_drag()`: egui defers the click-vs-drag
    /// decision and the middle button is often reserved for view panning, so a middle press on a
    /// button (pattern keys, shuffle) would otherwise not open the automation editor.
    fn middle_button_pressed_over(&self, ui: &Ui, r: &Response) -> bool {
        r.hovered() && ui.input(|i| i.pointer.button_pressed(PointerButton::Middle))
    }

    fn gesture(ui: &Ui, c: &Ctl) -> (egui::Id, Gesture) {
        let id = egui::Id::unique(("gesture", &c.kind, &c.id));
        (id, ui.data(|d| d.get_temp(id)).unwrap_or_default())
    }

    /// True on the frame the mouse goes down on the control (the action runs at mouse down).
    fn first_press(&self, ui: &Ui, c: &Ctl, r: &Response) -> bool {
        let (id, mut g) = Self::gesture(ui, c);
        let down = Self::primary_pointer_down(ui, r);
        let first = down && !g.down;
        g.down = down;
        ui.data_mut(|d| d.insert_temp(id, g));
        first
    }

    /// Whether the primary button is held on this response (secondary clicks only open editors).
    fn primary_pointer_down(ui: &Ui, response: &Response) -> bool {
        response.is_pointer_button_down_on()
            && ui.input(|i| {
                i.pointer.button_down(PointerButton::Primary)
                    || i.pointer.button_pressed(PointerButton::Primary)
            })
    }

    /// Repeat and wind buttons: one step at mouse down, then the held-button schedule.
    fn repeat(&mut self, ui: &Ui, c: &Ctl, r: &Response) {
        let gesture_id = Self::gesture(ui, c).0;
        self.repeat_with_id(ui, &c.id, r, gesture_id);
    }

    fn repeat_with_id(
        &mut self,
        ui: &Ui,
        control_id: &str,
        response: &Response,
        gesture_id: egui::Id,
    ) {
        let mut g = ui
            .data(|d| d.get_temp::<Gesture>(gesture_id))
            .unwrap_or_default();
        let down = Self::primary_pointer_down(ui, response);
        let time = ui.input(|i| i.time);
        if down && !g.down {
            g.t0 = time;
            g.taken = 0;
        }
        g.down = down;
        if down {
            let t = ((time - g.t0) * 1000.0) as u32;
            let total = 1 + behavior::repeat_extra_steps(t);
            while g.taken < total {
                self.panel.arrow(control_id);
                g.taken += 1;
            }
            ui.ctx().request_repaint_after(Duration::from_millis(16));
        }
        ui.data_mut(|d| d.insert_temp(gesture_id, g));
    }

    /// The transport's three-digit bar display and its original skin arrows.
    pub(crate) fn transport_bar_control(
        &mut self,
        ui: &mut Ui,
        window: impl std::hash::Hash + std::fmt::Debug,
    ) {
        self.transport_bar_control_lit(ui, window, true);
    }

    /// `transport_bar_control`, its digits off (blank, only unlit segments) when `lit` is false:
    /// the same box and arrows, so the layout does not move.
    pub(crate) fn transport_bar_control_lit(
        &mut self,
        ui: &mut Ui,
        window: impl std::hash::Hash + std::fmt::Debug,
        lit: bool,
    ) {
        let value = lit.then(|| self.panel.transport.bar_display());
        self.display_with_arrows(ui, &window, value, "transport.bar_up", "transport.bar_down");
    }

    /// The transport's Loop start (`which` false) or Loop length (true) display with its two
    /// original skin arrows, as on the panel (`Panel::display`, `Panel::arrow` and the held-
    /// button repeat): blank in pattern mode, where the panel's are off and inert.
    pub(crate) fn transport_loop_control(
        &mut self,
        ui: &mut Ui,
        window: impl std::hash::Hash + std::fmt::Debug,
        length: bool,
    ) {
        let (display, up, down) = if length {
            (
                "transport.loop_length",
                "transport.loop_length_up",
                "transport.loop_length_down",
            )
        } else {
            (
                "transport.loop_start",
                "transport.loop_start_up",
                "transport.loop_start_down",
            )
        };
        let value = self.panel.display(display);
        self.display_with_arrows(ui, &window, value, up, down);
    }

    /// The transport's Loop switch (`transport.loop`) in a window: the panel's own part (the
    /// lever and its LED, at its size), doing what the panel's does at mouse down
    /// (`Panel::press`).
    pub(crate) fn transport_loop_switch(
        &mut self,
        ui: &mut Ui,
        window: impl std::hash::Hash + std::fmt::Debug,
    ) {
        let Some(c) = self.ctls.iter().find(|c| c.id == "transport.loop").cloned() else {
            return;
        };
        let now = ui.input(|i| i.time);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(c.w, c.h), Sense::hover());
        let response = ui.interact(
            rect,
            egui::Id::unique(("window_transport_loop", &window)),
            Sense::click_and_drag(),
        );
        let gesture_id = egui::Id::unique(("window_transport_loop_gesture", &window));
        let down = Self::primary_pointer_down(ui, &response);
        let mut g = ui
            .data(|d| d.get_temp::<Gesture>(gesture_id))
            .unwrap_or_default();
        if down && !g.down {
            self.panel.press(&c.id, now);
        }
        g.down = down;
        ui.data_mut(|d| d.insert_temp(gesture_id, g));
        let name = self.panel.part_name(&c, down, now);
        paint_part(ui, &name, rect);
        response.on_hover_text("Loop on or off");
    }

    /// A three-digit display (`value`, blank when None) with the up and down arrows of the
    /// panel's skin at its right, each acting as the panel's control `up` and `down`.
    fn display_with_arrows(
        &mut self,
        ui: &mut Ui,
        window: &(impl std::hash::Hash + std::fmt::Debug),
        value: Option<i32>,
        up: &str,
        down: &str,
    ) {
        let size = Vec2::new(39.0, 19.0);
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        for (i, frame) in behavior::digit_frames(value, 3).into_iter().enumerate() {
            let digit_rect = Rect::from_min_size(
                rect.min + Vec2::new(i as f32 * 9.0, 1.5),
                Vec2::new(9.0, 16.0),
            );
            paint_part(ui, frame, digit_rect);
        }

        for (control_id, rest, pressed, y) in [
            (up, "arrow_inc_rest", "arrow_inc_pressed", 0.0),
            (down, "arrow_dec_rest", "arrow_dec_pressed", 9.0),
        ] {
            let part = art::part(rest).expect("the transport arrow SVG is embedded");
            let arrow_rect =
                Rect::from_min_size(rect.min + Vec2::new(27.0, y), Vec2::new(part.w, part.h));
            let response = ui.interact(
                arrow_rect,
                egui::Id::unique(("window_transport_bar", window, control_id)),
                Sense::click_and_drag(),
            );
            let gesture_id = egui::Id::unique(("window_transport_bar_repeat", window, control_id));
            self.repeat_with_id(ui, control_id, &response, gesture_id);
            let name = if Self::primary_pointer_down(ui, &response) {
                pressed
            } else {
                rest
            };
            paint_part(ui, name, arrow_rect);
        }
    }

    /// The transport's Play, Stop, Rewind and Fast forward buttons in a window, in the parts of
    /// the active skin at `scale` times the panel's size, doing what the panel's do: Play and
    /// Stop at mouse down (`Panel::press`), the wind buttons one step at mouse down and then the
    /// held-button schedule (`Panel::arrow`, song mode only, as in the original).
    pub(crate) fn transport_buttons(
        &mut self,
        ui: &mut Ui,
        window: impl std::hash::Hash + std::fmt::Debug,
        scale: f32,
    ) {
        let now = ui.input(|i| i.time);
        let mut ids = [
            "transport.play",
            "transport.stop",
            "transport.rewind",
            "transport.ff",
        ];
        // a right-to-left row lays the first one at the right: Play stays at the left
        if ui.layout().main_dir() == egui::Direction::RightToLeft {
            ids.reverse();
        }
        for id in ids {
            let Some(c) = self.ctls.iter().find(|c| c.id == id).cloned() else {
                continue;
            };
            let (rect, _) = ui.allocate_exact_size(Vec2::new(c.w, c.h) * scale, Sense::hover());
            let response = ui.interact(
                rect,
                egui::Id::unique(("window_transport", &window, id)),
                Sense::click_and_drag(),
            );
            let gesture_id = egui::Id::unique(("window_transport_gesture", &window, id));
            let down = Self::primary_pointer_down(ui, &response);
            if c.kind == "wind" {
                self.repeat_with_id(ui, id, &response, gesture_id);
            } else {
                let mut g = ui
                    .data(|d| d.get_temp::<Gesture>(gesture_id))
                    .unwrap_or_default();
                if down && !g.down {
                    self.panel.press(id, now);
                }
                g.down = down;
                ui.data_mut(|d| d.insert_temp(gesture_id, g));
            }
            let name = self.panel.part_name(&c, down, now);
            paint_part(ui, &name, rect);
        }
    }

    /// A pattern's two-digit step-length display (1..=16) and its original skin arrows.
    pub(crate) fn pattern_steps_control(
        &mut self,
        ui: &mut Ui,
        window: impl std::hash::Hash + std::fmt::Debug,
        row: usize,
        pattern: u8,
    ) {
        if row >= 4 || pattern >= 32 {
            return;
        }
        let size = Vec2::new(31.0, 19.0);
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        let value = self.panel.rows[row].len[pattern as usize].clamp(1, 16) as i32;
        for (i, frame) in behavior::digit_frames(Some(value), 2)
            .into_iter()
            .enumerate()
        {
            let digit_rect = Rect::from_min_size(
                rect.min + Vec2::new(i as f32 * 9.0, 1.5),
                Vec2::new(9.0, 16.0),
            );
            paint_part(ui, frame, digit_rect);
        }

        for (delta, rest, pressed, y) in [
            (1, "arrow_inc_rest", "arrow_inc_pressed", 0.0),
            (-1, "arrow_dec_rest", "arrow_dec_pressed", 9.0),
        ] {
            let part = art::part(rest).expect("the steps arrow SVG is embedded");
            let arrow_rect =
                Rect::from_min_size(rect.min + Vec2::new(20.0, y), Vec2::new(part.w, part.h));
            let response = ui.interact(
                arrow_rect,
                egui::Id::unique(("window_pattern_steps", &window, delta)),
                Sense::click_and_drag(),
            );
            let gesture_id = egui::Id::unique(("window_pattern_steps_repeat", &window, delta));
            let mut g = ui
                .data(|d| d.get_temp::<Gesture>(gesture_id))
                .unwrap_or_default();
            let down = Self::primary_pointer_down(ui, &response);
            let time = ui.input(|i| i.time);
            if down && !g.down {
                g.t0 = time;
                g.taken = 0;
            }
            g.down = down;
            if down {
                let t = ((time - g.t0) * 1000.0) as u32;
                let total = 1 + behavior::repeat_extra_steps(t);
                while g.taken < total {
                    self.panel.step_pattern_len(row, pattern, delta);
                    g.taken += 1;
                }
                ui.ctx().request_repaint_after(Duration::from_millis(16));
            }
            ui.data_mut(|d| d.insert_temp(gesture_id, g));
            let name = if down { pressed } else { rest };
            paint_part(ui, name, arrow_rect);
        }
    }

    /// Where the pointer is, in panel pixels.
    fn pointer(ui: &Ui, view: &View) -> Option<Pos2> {
        ui.input(|i| i.pointer.latest_pos())
            .map(|p| view.to_panel(p))
    }

    fn press_origin(ui: &Ui, view: &View) -> Option<Pos2> {
        ui.input(|i| i.pointer.press_origin().or(i.pointer.latest_pos()))
            .map(|p| view.to_panel(p))
    }

    /// Automation gestures: right-click opens an editor, Ctrl/Cmd+right opens the overview,
    /// and middle-click resets this bar (or the whole song with Ctrl/Cmd).
    fn automation_gestures(&mut self, ui: &Ui, id: &str, response: &Response) {
        if response.secondary_clicked() {
            let global = ui.input(|i| i.modifiers.command || i.modifiers.ctrl);
            if global {
                self.open_all_automation();
            } else if id.starts_with("pattern") && (id.contains(".pattern") || id.contains(".bank"))
            {
                self.open_pattern_automation(id);
            } else if id.starts_with("tb303_1.key")
                || id == "tb303_1.step"
                || id == "tb303_1.pitch_button"
                || id == "tb303_1.down"
                || id == "tb303_1.up"
                || id == "tb303_1.note_pause"
                || id == "tb303_1.back"
            {
                self.open_tb303_editor(0);
            } else if id.starts_with("tb303_2.key")
                || id == "tb303_2.step"
                || id == "tb303_2.pitch_button"
                || id == "tb303_2.down"
                || id == "tb303_2.up"
                || id == "tb303_2.note_pause"
                || id == "tb303_2.back"
            {
                self.open_tb303_editor(1);
            } else if id == "master.fader" {
                // the master fader's right click opens the Master Rack (the COMP button keeps
                // its automation editor, like every other control)
                self.master_rack.open = true;
            } else if !(id.starts_with("pattern") && id.ends_with(".shuffle")) {
                self.open_automation_editor(id);
            }
        }
        if self.middle_button_pressed_over(ui, response) {
            if id.starts_with("pattern") && id.contains(".pattern") {
                self.reset_pattern_automation(ui, id);
            } else {
                self.reset_automation(ui, id);
            }
        }
    }

    /// Resets automation for control `id` on middle-click.
    fn reset_automation(&mut self, ui: &Ui, id: &str) {
        if !self.panel.transport.song_mode {
            return;
        }
        let Some(link) = &mut self.link else {
            return;
        };
        let Some((dev, ctrl)) = link.resolve_control(id) else {
            return;
        };
        let ctrl_all = ui.input(|i| i.modifiers.command || i.modifiers.ctrl);
        let track = dev.id() as usize;
        if ctrl_all {
            link.delete_track_events(track, 0, i32::MAX, Some(ctrl));
            self.status = Some(format!("Automation for {id} cleared across entire song"));
        } else {
            let bar = self.panel.transport.position / crate::model::BAR;
            let tick_start = bar * crate::model::BAR;
            let tick_end = (bar + 1) * crate::model::BAR;
            link.delete_track_events(track, tick_start, tick_end, Some(ctrl));
            self.status = Some(format!("Bar {}: Automation for {id} cleared", bar + 1));
        }
        self.doc.modified = true;
    }

    /// Copies the selected pattern of the focused machine in Pattern mode.
    pub fn copy_pattern_mode(&mut self) {
        let focus = self.panel.focus;
        if focus >= 4 {
            return;
        }
        let p = self.panel.rows[focus].pattern;
        let Some(link) = &self.link else {
            return;
        };
        let Some(bytes) = link.pattern_bytes(focus, p) else {
            return;
        };
        let device = crate::link::ROW_DEVICES[focus];
        let p_name = behavior::pattern_label(p);
        self.clipboard = Some(crate::clipboard::Clipboard::Pattern {
            device,
            pattern: p,
            bytes,
        });
        self.status = Some(format!("Copied Pattern {p_name} of {}", device.name()));
    }

    /// Copies events according to `filter` in Song mode.
    pub fn copy_song_mode(&mut self, filter: crate::clipboard::CopyFilter, loop_range: bool) {
        let Some(link) = &self.link else {
            return;
        };
        let t = &self.panel.transport;
        let (start_tick, bars, range_str) = if loop_range {
            if !t.looping {
                return;
            }
            let start = t.loop_start;
            let len = (t.loop_end - start).max(crate::model::BAR);
            let b = len / crate::model::BAR;
            let s_bar = start / crate::model::BAR + 1;
            (start, b, format!("Loop Bars {s_bar}..{}", s_bar + b - 1))
        } else {
            let b_idx = t.position / crate::model::BAR;
            (b_idx * crate::model::BAR, 1, format!("Bar {}", b_idx + 1))
        };
        let end_tick = start_tick + bars * crate::model::BAR;

        let mut tracks: [Vec<crate::clipboard::RelEvent>; 9] = Default::default();
        let loaded = link.loaded_tracks();

        let desc = match filter {
            crate::clipboard::CopyFilter::MachinePattern(r) => {
                let d = crate::link::ROW_DEVICES[r];
                let tid = d.id() as usize;
                for e in &loaded[tid] {
                    if e.tick >= start_tick && e.tick < end_tick && e.ctrl <= 1 {
                        tracks[tid].push(crate::clipboard::RelEvent {
                            rel_tick: e.tick - start_tick,
                            ctrl: e.ctrl,
                            value: e.value,
                        });
                    }
                }
                format!("Pattern of {}", d.name())
            }
            crate::clipboard::CopyFilter::MachineKnobs(r) => {
                let d = crate::link::ROW_DEVICES[r];
                let tid = d.id() as usize;
                for e in &loaded[tid] {
                    if e.tick >= start_tick && e.tick < end_tick && e.ctrl >= 2 {
                        tracks[tid].push(crate::clipboard::RelEvent {
                            rel_tick: e.tick - start_tick,
                            ctrl: e.ctrl,
                            value: e.value,
                        });
                    }
                }
                format!("Knobs of {}", d.name())
            }
            crate::clipboard::CopyFilter::MachineAll(r) => {
                let d = crate::link::ROW_DEVICES[r];
                let tid = d.id() as usize;
                for e in &loaded[tid] {
                    if e.tick >= start_tick && e.tick < end_tick {
                        tracks[tid].push(crate::clipboard::RelEvent {
                            rel_tick: e.tick - start_tick,
                            ctrl: e.ctrl,
                            value: e.value,
                        });
                    }
                }
                format!("Pattern and Knobs of {}", d.name())
            }
            crate::clipboard::CopyFilter::AllPatterns => {
                for r in 0..4 {
                    let d = crate::link::ROW_DEVICES[r];
                    let tid = d.id() as usize;
                    for e in &loaded[tid] {
                        if e.tick >= start_tick && e.tick < end_tick && e.ctrl <= 1 {
                            tracks[tid].push(crate::clipboard::RelEvent {
                                rel_tick: e.tick - start_tick,
                                ctrl: e.ctrl,
                                value: e.value,
                            });
                        }
                    }
                }
                "Patterns of all 4 machines".into()
            }
            crate::clipboard::CopyFilter::MixerFx => {
                for &tid in &[0, 5, 6, 7, 8] {
                    for e in &loaded[tid] {
                        if e.tick >= start_tick && e.tick < end_tick {
                            tracks[tid].push(crate::clipboard::RelEvent {
                                rel_tick: e.tick - start_tick,
                                ctrl: e.ctrl,
                                value: e.value,
                            });
                        }
                    }
                }
                "Mixer & FX automation".into()
            }
        };

        self.status = Some(format!("Copied {desc} ({range_str})"));
        self.clipboard = Some(crate::clipboard::Clipboard::SongEvents {
            bars,
            filter,
            tracks,
            description: desc,
        });
    }

    /// Pastes from the clipboard into the current pattern or current bar.
    pub fn paste(&mut self) {
        let Some(clip) = self.clipboard.clone() else {
            return;
        };
        if self.panel.transport.song_mode {
            let crate::clipboard::Clipboard::SongEvents {
                bars,
                filter,
                tracks,
                description,
            } = clip
            else {
                self.status =
                    Some("Clipboard contains a pattern (switch to Pattern mode to paste)".into());
                return;
            };
            let Some(link) = &mut self.link else {
                return;
            };
            let dest_bar = self.panel.transport.position / crate::model::BAR;
            let dest_start = dest_bar * crate::model::BAR;
            let dest_end = dest_start + bars * crate::model::BAR;

            for (tid, events) in tracks.iter().enumerate() {
                match filter {
                    crate::clipboard::CopyFilter::MachinePattern(_)
                    | crate::clipboard::CopyFilter::AllPatterns => {
                        link.delete_track_events(tid, dest_start, dest_end, Some(0));
                        link.delete_track_events(tid, dest_start, dest_end, Some(1));
                    }
                    crate::clipboard::CopyFilter::MachineKnobs(_) => {
                        for ctrl in 2..=127 {
                            link.delete_track_events(tid, dest_start, dest_end, Some(ctrl));
                        }
                    }
                    crate::clipboard::CopyFilter::MachineAll(_)
                    | crate::clipboard::CopyFilter::MixerFx => {
                        link.delete_track_events(tid, dest_start, dest_end, None);
                    }
                }

                if !events.is_empty() {
                    let insert: Vec<orb_engine::seq::Event> = events
                        .iter()
                        .map(|e| orb_engine::seq::Event {
                            tick: dest_start + e.rel_tick,
                            ctrl: e.ctrl,
                            value: e.value,
                        })
                        .collect();
                    link.insert_track_events(tid, insert);
                }
            }
            self.doc.modified = true;
            self.status = Some(format!("Pasted {description} at Bar {}", dest_bar + 1));
        } else {
            let crate::clipboard::Clipboard::Pattern {
                device: src_dev,
                bytes,
                ..
            } = clip
            else {
                self.status = Some(
                    "Clipboard contains song automation (switch to Song mode to paste)".into(),
                );
                return;
            };
            let focus = self.panel.focus;
            let dst_dev = crate::link::ROW_DEVICES[focus];
            let is_303 = |d: orb_engine::song::Device| {
                d == orb_engine::song::Device::Tb303_1 || d == orb_engine::song::Device::Tb303_2
            };
            let is_drum = |d: orb_engine::song::Device| {
                d == orb_engine::song::Device::Tr808 || d == orb_engine::song::Device::Tr909
            };
            if (is_303(src_dev) && !is_303(dst_dev)) || (is_drum(src_dev) && !is_drum(dst_dev)) {
                self.status = Some(format!(
                    "Cannot paste {} pattern into {}",
                    src_dev.name(),
                    dst_dev.name()
                ));
                return;
            }
            let p = self.panel.rows[focus].pattern;
            let Some(link) = &mut self.link else {
                return;
            };
            link.set_pattern(focus, p, &bytes);
            self.doc.modified = true;
            let p_name = behavior::pattern_label(p);
            self.status = Some(format!("Pasted to Pattern {p_name} of {}", dst_dev.name()));
        }
    }

    /// Does on the panel what the Master Rack's machine plates asked for: their LEVEL and PAN are
    /// the panel's own controls (task-275), so the event, the recording and the automation are
    /// the panel's.
    fn machine_moves(&mut self, ui: &Ui) {
        use crate::masterrack::{Control, Move};
        for (k, control, what) in self.master_rack.machines.take_moves() {
            let id = control.id(k);
            match (what, control) {
                (Move::To(p), Control::Level) => self.panel.set_fader(&id, p),
                (Move::To(p), Control::Pan) => self.panel.set_knob(&id, p),
                (Move::Default, _) => self.knob_to_default(&id),
                (Move::Gesture(r), _) => self.automation_gestures(ui, &id, &r),
            }
            // the panel is drawn and the engine told in the next frame
            ui.ctx().request_repaint();
        }
    }

    /// A knob's double click: its value in a new empty song (docs/ui_spec.md section 2); the demo
    /// panel has no link and no such song.
    fn knob_to_default(&mut self, id: &str) {
        if let Some(v) = self.link.as_ref().and_then(|l| l.knob_default(id)) {
            self.panel
                .set_knob(id, behavior::knob_from_engine(v as i32));
        }
    }

    fn knob(&mut self, ui: &mut Ui, view: &View, c: &Ctl, rect: Rect) {
        let r = self.hit(ui, c, rect);
        self.automation_gestures(ui, &c.id, &r);
        let (id, mut g) = Self::gesture(ui, c);
        let down = Self::primary_pointer_down(ui, &r);
        if r.hovered() || down {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
        }
        if down {
            self.panel.held = Some(c.id.clone());
            if !g.down {
                // Mouse down grabs the knob where it is (no jump); Shift now means fine.
                g.p0 = self.panel.knob(&c.id);
                g.y0 = Self::press_origin(ui, view).map_or(0.0, |p| p.y);
                g.fine = ui.input(|i| i.modifiers.shift);
            }
            if let Some(p) = Self::pointer(ui, view) {
                let v = behavior::knob_drag(g.p0, g.y0, p.y, behavior::knob_span(&c.id), g.fine);
                self.panel.set_knob(&c.id, v);
            }
        }
        g.down = down;
        ui.data_mut(|d| d.insert_temp(id, g));
        if r.double_clicked() {
            self.knob_to_default(&c.id);
        }

        // the static body and the pointer turned to the value (no value arc since task-179)
        let k = art::knob_design(&c.part);
        let p = self.panel.knob(&c.id);
        paint_part(ui, &format!("{}_body", k.name), rect);
        let angle = behavior::knob_angle(p).to_radians();
        let pivot = Vec2::new(k.cx / k.w, k.cy / k.h);
        paint_part_rotated(
            ui,
            &format!("{}_pointer", k.name),
            rect,
            Some((angle, pivot)),
        );
    }

    fn fader(&mut self, ui: &mut Ui, view: &View, c: &Ctl, rect: Rect) {
        let r = self.hit(ui, c, rect);
        self.automation_gestures(ui, &c.id, &r);
        let (id, mut g) = Self::gesture(ui, c);
        let down = Self::primary_pointer_down(ui, &r);
        if down {
            self.panel.held = Some(c.id.clone());
            if !g.down {
                let y = Self::press_origin(ui, view).map_or(0.0, |p| p.y) - c.y;
                let p = self.panel.fader(&c.id);
                if !behavior::fader_on_handle(p, y) {
                    self.panel.set_fader(&c.id, behavior::fader_jump(y));
                }
                g.p0 = self.panel.fader(&c.id);
                g.y0 = y + c.y;
            }
            if let Some(p) = Self::pointer(ui, view) {
                self.panel
                    .set_fader(&c.id, behavior::fader_drag(g.p0, g.y0, p.y));
            }
        }
        g.down = down;
        ui.data_mut(|d| d.insert_temp(id, g));
        paint_part(ui, "fader_track", rect);
        let top = behavior::fader_handle_top(self.panel.fader(&c.id));
        paint_part(ui, "fader_handle", view.rect(c.x, c.y + top, 15.0, 11.0));
    }

    /// The step strips of the two drum machines: press sets the step to the opposite (808)
    /// or the cycled value (909) and a drag paints every crossed step with that value.
    fn drum_strips(&mut self, ui: &mut Ui, view: &View) {
        for is808 in [true, false] {
            // the keys' row: 16 cells of 16 px from x 14 (808) and of 21 px from x 26 (909)
            let (origin, x0, y0, w, h) = if is808 {
                (layout::TR808_ORIGIN, 14.0, 90.0, 256.0, 20.0)
            } else {
                (layout::TR909_ORIGIN, 26.0, 85.0, 336.0, 18.0)
            };
            let rect = view.rect(origin.0 + x0, origin.1 + y0, w, h);
            let name = if is808 { "strip808" } else { "strip909" };
            let r = ui.interact(
                rect,
                egui::Id::unique(("hit", name)),
                Sense::click_and_drag(),
            );
            let gid = egui::Id::unique(("gesture", name));
            let mut g: Gesture = ui.data(|d| d.get_temp(gid)).unwrap_or_default();
            let down = Self::primary_pointer_down(ui, &r);
            if r.secondary_clicked() {
                self.open_drum_editor(if is808 { 2 } else { 3 });
                g.down = down;
                ui.data_mut(|d| d.insert_temp(gid, g));
                continue;
            }
            if !is808 && self.middle_button_pressed_over(ui, &r) {
                if let Some(p) = Self::press_origin(ui, view)
                    && let Some(step) = behavior::tr909_step(p.x - origin.0)
                {
                    self.panel.set_step909(step, 3);
                }
                g.down = down;
                ui.data_mut(|d| d.insert_temp(gid, g));
                continue;
            }
            if down {
                let Some(p) = (if g.down {
                    Self::pointer(ui, view)
                } else {
                    Self::press_origin(ui, view)
                }) else {
                    continue;
                };
                let x = p.x - origin.0;
                let step = if is808 {
                    behavior::tr808_step(x)
                } else {
                    behavior::tr909_step(x)
                };
                if let Some(step) = step {
                    let step = step as i32;
                    if !g.down {
                        g.new_value = if is808 {
                            u8::from(!self.panel.steps808[self.panel.inst808][step as usize])
                        } else {
                            let m = ui.input(|i| Mods {
                                ctrl: i.modifiers.ctrl,
                                alt: i.modifiers.alt,
                            });
                            self.panel.step909_new_value(step as usize, m)
                        };
                        g.last_step = step;
                    }
                    // Every step crossed since the last frame.
                    let (a, b) = (g.last_step.min(step), g.last_step.max(step));
                    for s in a..=b {
                        if is808 {
                            self.panel.set_step808(s as usize, g.new_value != 0);
                        } else {
                            self.panel.set_step909(s as usize, g.new_value);
                        }
                    }
                    g.last_step = step;
                }
            }
            g.down = down;
            ui.data_mut(|d| d.insert_temp(gid, g));
        }
        // The step parts are drawn here, after the hit tests, so a press shows at once.
        let ctls = std::mem::take(&mut self.ctls);
        for c in ctls.iter().filter(|c| c.kind == "steps") {
            let name = self.panel.part_name(c, false, 0.0);
            paint_part(ui, &name, view.rect(c.x, c.y, c.w, c.h));
        }
        self.ctls = ctls;
    }

    /// The legends and name rows select the instrument; dragging keeps selecting.
    /// Also draws the selection frames.
    fn instrument_selection(&mut self, ui: &mut Ui, view: &View) {
        let (o8, o9) = (layout::TR808_ORIGIN, layout::TR909_ORIGIN);
        /// (is the 808, section origin, [x y w h] in the section, name)
        type Area = (bool, (f32, f32), [f32; 4], &'static str);
        let areas: [Area; 4] = [
            (true, o8, [10.0, 71.0, 264.0, 14.0], "legend808"),
            (true, o8, [78.0, 43.0, 106.0, 12.0], "upper808"),
            (false, o9, [4.0, 4.0, 358.0, 14.0], "legend909"),
            (false, o9, [26.0, 74.0, 336.0, 10.0], "names909"),
        ];
        for (is808, o, [x, y, w, h], name) in areas {
            let rect = view.rect(o.0 + x, o.1 + y, w, h);
            let r = ui.interact(
                rect,
                egui::Id::unique(("hit", name)),
                Sense::click_and_drag(),
            );
            if !Self::primary_pointer_down(ui, &r) {
                continue;
            }
            let Some(p) = Self::pointer(ui, view) else {
                continue;
            };
            let (sx, sy) = (p.x - o.0, p.y - o.1);
            let hit = if is808 {
                behavior::tr808_hit(sx, sy)
            } else {
                behavior::tr909_hit(sx, sy)
            };
            if let Some(i) = hit {
                self.panel.select_instrument(is808, i);
            }
        }
        // The marks of the selected instruments (task-179): the 808's chip, lighter with an
        // orange ring (the upper label's chip when the shared slot's switch is up), and the
        // 909's chip label lit with its LED in the AC box or the name row.
        let i = self.panel.inst808.min(11);
        let upper = (3..=7).contains(&i)
            && self.panel.switch_position(&format!("tr808.slot{i}_switch")) == 0;
        let (name, (x, y, w, h)) = if upper {
            let (x, y, w, h) = UPPER_CHIP_808;
            (UPPER_808[i - 3], (x + 22.0 * (i - 3) as f32, y, w, h))
        } else {
            let (x, y, w, h) = LEGEND_808;
            (NAMES_808[i], (x + 22.0 * i as f32, y, w, h))
        };
        paint_part(
            ui,
            &format!("sel808_{name}"),
            view.rect(o8.0 + x, o8.1 + y, w, h),
        );
        let i = self.panel.inst909.min(11);
        let (x, w) = chip_909(i);
        let r = view.rect(o9.0 + x, o9.1 + 4.6, w, 9.2);
        paint_part(ui, &format!("sel909_{}", NAMES_909[i]), r);
        let (cx, cy) = led_909(i);
        let led = if i == 0 { "led909ac_on" } else { "led909_on" };
        paint_part(
            ui,
            led,
            view.rect(o9.0 + cx - 2.5, o9.1 + cy - 2.5, 5.0, 5.0),
        );
    }

    /// With `--screenshot`: after a few frames (the SVGs are loaded and rasterized) save the
    /// window to the file and quit.
    fn screenshot(&mut self, ctx: &egui::Context) {
        let Some(shot) = &mut self.shot else {
            return;
        };
        shot.frames += 1;
        ctx.request_repaint();
        if shot.frames == 8 && !shot.requested {
            shot.requested = true;
            let path = shot.path.clone();
            ctx.request_screenshot(Box::new(move |image: std::sync::Arc<egui::ColorImage>| {
                save_png(&path, &image).expect("writing the screenshot");
                std::process::exit(0);
            }));
        }
    }
}

/// The color of the frame on an automated control.
pub(crate) const AUTOMATED: Color32 = Color32::from_rgb(0x3c, 0xe8, 0x4a);

/// The frame on an automated control that takes `r`, just outside it.
pub(crate) fn automated_frame(ui: &Ui, r: Rect) {
    let stroke = egui::Stroke::new(1.5, AUTOMATED);
    ui.painter()
        .rect_stroke(r.expand(1.5), 2.0, stroke, egui::StrokeKind::Outside);
}

/// The size of a background part: its rectangle (a missing part has none and draws nothing).
fn part_size(name: &str) -> (f32, f32) {
    art::part(name).map_or((0.0, 0.0), |p| (p.w, p.h))
}

/// The 808's legend chips (the first's x, y, w, h; 22 px apart), its upper labels' chips, and
/// its instruments' and upper labels' names: the parts `sel808_<name>` (task-179).
const LEGEND_808: (f32, f32, f32, f32) = (11.6, 72.6, 17.8, 9.2);
const UPPER_CHIP_808: (f32, f32, f32, f32) = (78.6, 44.4, 17.8, 8.8);
const NAMES_808: [&str; 12] = [
    "AC", "BD", "SD", "LT", "MT", "HT", "RS", "CP", "CB", "CY", "OH", "CH",
];
const UPPER_808: [&str; 5] = ["LC", "MC", "HC", "CL", "MA"];
/// The 909's instruments: the parts `sel909_<name>`.
const NAMES_909: [&str; 12] = [
    "AC", "BD", "SD", "LT", "MT", "HT", "RS", "CP", "CH", "OH", "CC", "RC",
];
/// The mod window's picture square (x, y, side) and the top of its name, in the window.
const MOD_PICTURE: (f32, f32, f32) = (4.2, 3.7, 76.0);
const MOD_NAME_TOP: f32 = 86.0;

/// A 909 instrument's label on the chips at the top (y 4.6, 9.2 high): (x, w) in the section.
fn chip_909(i: usize) -> (f32, f32) {
    match i {
        0 => (6.4, 18.4),
        1..=5 => (26.8 + 42.0 * (i - 1) as f32, 39.6),
        _ => (
            236.8 + 42.0 * ((i - 6) / 2) as f32 + 19.8 * (i % 2) as f32,
            19.8,
        ),
    }
}

/// A 909 instrument's selection LED: its center in the section (the AC box's for AC, the name
/// row's for the others).
fn led_909(i: usize) -> (f32, f32) {
    match i {
        0 => (10.0, 53.8),
        1..=5 => (32.0 + 42.0 * (i - 1) as f32, 78.3),
        _ => (
            238.4 + 42.0 * ((i - 6) / 2) as f32 + if i.is_multiple_of(2) { 3.6 } else { 32.8 },
            78.3,
        ),
    }
}

#[cfg(test)]
mod geometry_tests {
    use super::*;

    /// The selection marks' places are the art generator's.
    #[test]
    fn the_selection_marks_match_the_art() {
        use orb_ui_art::parts as art;
        assert_eq!(LEGEND_808, art::LEGEND_808);
        assert_eq!(UPPER_CHIP_808, art::UPPER_CHIP_808);
        assert_eq!(NAMES_808, art::NAMES_808);
        assert_eq!(UPPER_808, art::UPPER_808);
        assert_eq!(NAMES_909, art::NAMES_909);
        assert_eq!(MOD_PICTURE, art::MOD_PICTURE);
        for (i, name) in NAMES_909.into_iter().enumerate() {
            let (x, w, _) = art::chip_909(i);
            let close =
                |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3;
            assert!(close(chip_909(i), (x, w)), "chip {i}");
            assert!(close(led_909(i), art::led_909(i)), "led {i}");
            let sel = crate::art::part(&format!("sel909_{name}")).unwrap();
            assert!((sel.w - w).abs() < 1e-3, "sel909 {i}");
        }
        assert_eq!(crate::model::GR_OFF, art::GR_OFF);
    }

    /// The grain hue rotate keeps neutral pixels unchanged and rotates a pure hue.
    #[test]
    fn grain_hue_rotate_preserves_neutrals_and_shifts_hues() {
        let mut image = egui::ColorImage {
            size: [4, 1],
            source_size: egui::Vec2::new(4.0, 1.0),
            pixels: vec![
                egui::Color32::from_gray(120),
                egui::Color32::BLACK,
                egui::Color32::from_rgb(0x40, 0x48, 0x58),
                egui::Color32::from_rgb(0x21, 0x3a, 0x80),
            ],
        };
        rotate_hue(&mut image, 120.0);
        assert_eq!(image.pixels[0], egui::Color32::from_gray(120));
        assert_eq!(image.pixels[1], egui::Color32::BLACK);
        // The blue-gray grain shifts away from blue; its channels change.
        assert_ne!(image.pixels[2], egui::Color32::from_rgb(0x40, 0x48, 0x58));
        // A saturated plate color is detail (`is_grain_detail`): it keeps its authored color.
        assert_eq!(image.pixels[3], egui::Color32::from_rgb(0x21, 0x3a, 0x80));
    }

    /// The gray grain desaturates to equal channels while keeping the lightness.
    #[test]
    fn grain_gray_desaturates_to_equal_channels() {
        let mut image = egui::ColorImage {
            size: [2, 1],
            source_size: egui::Vec2::new(2.0, 1.0),
            pixels: vec![
                egui::Color32::from_rgb(0x21, 0x3a, 0x80),
                egui::Color32::from_rgb(0x80, 0x40, 0x20),
            ],
        };
        desaturate(&mut image, 1.0);
        for p in image.pixels {
            assert_eq!(p.r(), p.g(), "the gray grain has equal channels");
            assert_eq!(p.g(), p.b(), "the gray grain has equal channels");
        }
    }

    /// The black grain desaturates and darkens toward an almost-black gray.
    #[test]
    fn grain_black_darkens_to_almost_black() {
        let mut image = egui::ColorImage {
            size: [1, 1],
            source_size: egui::Vec2::new(1.0, 1.0),
            pixels: vec![egui::Color32::from_rgb(0x21, 0x3a, 0x80)],
        };
        desaturate(&mut image, 0.4);
        let p = image.pixels[0];
        assert_eq!(p.r(), p.g());
        assert_eq!(p.g(), p.b());
        assert!(
            p.r() < 0x20,
            "the black grain is almost black, got {}",
            p.r()
        );
        assert!(p.r() > 0x00, "still distinguishable from pure black");
    }
}

fn save_png(path: &PathBuf, image: &egui::ColorImage) -> Result<(), image::ImageError> {
    let [w, h] = image.size;
    let mut raw = Vec::with_capacity(w * h * 4);
    for p in &image.pixels {
        raw.extend_from_slice(&p.to_array());
    }
    image::save_buffer(path, &raw, w as u32, h as u32, image::ColorType::Rgba8)
}
