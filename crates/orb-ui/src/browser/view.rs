//! How the file browser draws: the search row, the places and recent files at the left, the
//! table with its headings, the facts of the selected song and the resize grip.

use eframe::egui::{
    self, Align, Align2, Color32, FontId, Id, Layout, Pos2, Rect, RichText, Sense, Stroke,
    TextEdit, TextFormat, Ui, Vec2,
    text::{LayoutJob, TextWrapping},
};

use super::facts::{Facts, RackLine, SongLine};
use super::query::{DateFilter, RackFilter, SortKey};
use super::scan::Entry;
use super::{Browser, GOLD, ModStatus, Mode, ORANGE, RED, ROW_H, SLATE, human_size};
use crate::palette::{AMBER, BG, INK, INK_DIM, SLATE_DARK, SLATE_LINE};
use crate::rack_file::{MissingModule, Why};
use crate::settings::{self, Settings};
use crate::shortcuts;

/// The height of the table's headings.
pub(super) const HEAD_H: f32 = 18.0;
/// The width of the column of places.
const SIDE_W: f32 = 130.0;
/// Narrower dialogs have no column of places, to keep the list.
pub(super) const SIDE_FROM: f32 = 440.0;
const LINE_H: f32 = 15.0;
/// The widths of the columns Date modified (in full, and the day alone), Size and Rack.
const DATE_W: f32 = 108.0;
const DAY_W: f32 = 72.0;
const SIZE_W: f32 = 56.0;
const RACK_W: f32 = 38.0;
/// The space at the right of the last column, under the scroll bar.
const PAD: f32 = 8.0;

/// Draws `text` on one line, cut with an ellipsis at `width`; `at` is where `align` puts it,
/// centered vertically. Returns the drawn width and whether it was cut.
fn line(
    ui: &Ui,
    at: Pos2,
    align: Align,
    width: f32,
    text: &str,
    size: f32,
    color: Color32,
) -> (f32, bool) {
    let mut job = LayoutJob::single_section(
        text.to_string(),
        TextFormat::simple(FontId::proportional(size), color),
    );
    job.wrap = TextWrapping {
        max_width: width.max(0.0),
        max_rows: 1,
        break_anywhere: true,
        ..Default::default()
    };
    let galley = ui.painter().layout_job(job);
    let (size, cut) = (galley.size(), galley.elided);
    let x = match align {
        Align::Min => at.x,
        Align::Center => at.x - size.x / 2.0,
        Align::Max => at.x - size.x,
    };
    ui.painter()
        .galley(Pos2::new(x, at.y - size.y / 2.0), galley, color);
    (size.x, cut)
}

/// Where the columns of a table `width` wide are.
#[derive(Clone, Copy)]
struct Columns {
    name: f32,
    date: f32,
    size: f32,
    rack: f32,
}

impl Columns {
    fn of(width: f32, rack: bool) -> Self {
        let date = if width < 420.0 { DAY_W } else { DATE_W };
        let size = SIZE_W;
        let rack = if rack { RACK_W } else { 0.0 };
        Self {
            name: (width - date - size - rack - PAD).max(40.0),
            date,
            size,
            rack,
        }
    }
}

impl Browser {
    /// Whether the mode has the Rack column, its filter and the facts of the selected song.
    pub(super) fn song_mode(&self) -> bool {
        matches!(self.mode, Mode::OpenSong | Mode::SaveSong)
    }

    pub(super) fn filter_row(&mut self, ui: &mut Ui, search_id: Id, width: f32) {
        let before = (self.search.clone(), self.include_sub, self.date, self.rack);
        let narrow = width < 520.0;
        let combo = if narrow { 86.0 } else { 100.0 };
        let below = !self.mode.writes();
        let songs = self.song_mode();
        let others = combo
            + 8.0
            + if songs { combo + 8.0 } else { 0.0 }
            + if below {
                if narrow { 96.0 } else { 140.0 }
            } else {
                0.0
            };
        let search_w = if width - others < 140.0 {
            width - 8.0
        } else {
            width - others - 8.0
        };
        ui.horizontal_wrapped(|ui| {
            let hint = format!(
                "Search by name ({})",
                shortcuts::text(ui.ctx(), &shortcuts::FIND)
            );
            let r = ui.add(
                TextEdit::singleline(&mut self.search)
                    .id(search_id)
                    .hint_text(hint)
                    .desired_width(search_w - 8.0),
            );
            self.hits.push(("search".into(), r.rect));
            if below {
                let label = if narrow {
                    "Subfolders"
                } else {
                    "Include subfolders"
                };
                let r = ui
                    .checkbox(&mut self.include_sub, label)
                    .on_hover_text("Search and filters also cover the folders below this one");
                self.hits.push(("subfolders".into(), r.rect));
            }
            let r = egui::ComboBox::from_id_salt("orb_browser_date")
                .width(combo)
                .selected_text(self.date.label())
                .show_ui(ui, |ui| {
                    for d in DateFilter::ALL {
                        ui.selectable_value(&mut self.date, d, d.label());
                    }
                });
            self.hits.push(("date".into(), r.response.rect));
            r.response.on_hover_text("Date modified");
            if songs {
                let r = egui::ComboBox::from_id_salt("orb_browser_rack")
                    .width(combo)
                    .selected_text(self.rack.label())
                    .show_ui(ui, |ui| {
                        for f in RackFilter::ALL {
                            ui.selectable_value(&mut self.rack, f, f.label());
                        }
                    });
                self.hits.push(("rack".into(), r.response.rect));
                r.response.on_hover_text("Master Rack");
            }
        });
        if before != (self.search.clone(), self.include_sub, self.date, self.rack) {
            self.refresh();
        }
    }

    /// The places, the recent files (to open a song) and the recent folders, with the two
    /// folder buttons under them. True when a recent file was double clicked.
    pub(super) fn sidebar(&mut self, ui: &mut Ui, settings: &mut Settings, height: f32) -> bool {
        let mut activated = false;
        let size = Vec2::new(SIDE_W, height);
        ui.allocate_ui_with_layout(size, Layout::top_down(Align::Min), |ui| {
            ui.set_width(SIDE_W);
            ui.set_height(height);
            let buttons = 46.0;
            egui::ScrollArea::vertical()
                .id_salt("orb_browser_side")
                .max_height((height - buttons).max(20.0))
                .auto_shrink([false, false])
                .show(ui, |ui| activated = self.places(ui, settings));
            let b = ui.button("Use as songs folder");
            self.hits
                .push(("button:Use as songs folder".into(), b.rect));
            if b.clicked() {
                settings.songs_dir = Some(self.dir.clone());
                self.save_settings(settings);
            }
            let b = ui.button("Use as mods folder");
            self.hits.push(("button:Use as mods folder".into(), b.rect));
            if b.clicked() {
                settings.mods_dir = Some(self.dir.clone());
                self.save_settings(settings);
            }
        });
        activated
    }

    fn places(&mut self, ui: &mut Ui, settings: &Settings) -> bool {
        let mut activated = false;
        let songs = settings
            .songs_dir
            .clone()
            .unwrap_or_else(settings::documents_dir);
        let mods = settings
            .mods_dir
            .clone()
            .unwrap_or_else(settings::documents_dir);
        let mut places = vec![
            ("Songs".to_string(), songs),
            ("Mods".to_string(), mods),
            ("Documents".to_string(), settings::documents_dir()),
        ];
        if let Some(h) = settings::home_dir() {
            places.push(("Home".into(), h));
        }
        ui.label(RichText::new("Places").color(INK_DIM));
        for (label, p) in places {
            let r = ui
                .selectable_label(self.dir == p, label.as_str())
                .on_hover_text(p.display().to_string());
            self.hits.push((format!("place:{label}"), r.rect));
            if r.clicked() {
                self.go(p);
            }
        }
        let name_of = |p: &std::path::Path| {
            p.file_name().map_or_else(
                || p.display().to_string(),
                |n| n.to_string_lossy().into_owned(),
            )
        };
        let files = self.recent_files.clone();
        if !files.is_empty() {
            ui.add_space(4.0);
            ui.label(RichText::new("Recent files").color(INK_DIM));
            for p in files {
                let label = name_of(&p);
                let on = self.selected_path() == Some(p.as_path());
                let r = ui
                    .add(egui::Button::selectable(on, label.as_str()).truncate())
                    .on_hover_text(p.display().to_string());
                self.hits.push((format!("recent_file:{label}"), r.rect));
                if r.clicked() {
                    self.show_file(&p);
                }
                if r.double_clicked() && self.selected_path() == Some(p.as_path()) {
                    activated = true;
                }
            }
        }
        ui.add_space(4.0);
        ui.label(RichText::new("Recent folders").color(INK_DIM));
        if settings.recent.is_empty() {
            ui.label(RichText::new("none yet").color(INK_DIM));
        }
        for p in settings.recent.clone() {
            let label = name_of(&p);
            let r = ui
                .add(egui::Button::selectable(self.dir == p, label.as_str()).truncate())
                .on_hover_text(p.display().to_string());
            self.hits.push((format!("recent:{label}"), r.rect));
            if r.clicked() {
                self.go(p);
            }
        }
        activated
    }

    /// The headings; a click sorts.
    fn headings(&mut self, ui: &mut Ui, cols: Columns, settings: &mut Settings) {
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), HEAD_H), Sense::hover());
        ui.painter().rect_filled(rect, 0.0, SLATE);
        let mut x = rect.left();
        let date = if cols.date < DATE_W {
            "Date"
        } else {
            "Date modified"
        };
        for (key, label, w) in [
            (Some(SortKey::Name), "Name", cols.name),
            (Some(SortKey::Date), date, cols.date),
            (Some(SortKey::Size), "Size", cols.size),
            (None, "Rack", cols.rack),
        ] {
            if w == 0.0 {
                continue;
            }
            let cell = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(w, HEAD_H));
            x += w;
            let mut color = INK_DIM;
            let mut arrow = false;
            if let Some(key) = key {
                let id = Id::unique(("orb_browser_heading", label));
                let r = ui.interact(cell, id, Sense::click());
                self.hits.push((format!("sort:{}", key.key()), cell));
                if self.sort == key {
                    color = INK;
                    arrow = true;
                } else if r.hovered() {
                    color = INK;
                }
                if r.clicked() {
                    self.click_heading(key, settings);
                }
            }
            let (at, align) = match key {
                Some(SortKey::Size) => (cell.right() - 6.0, Align::Max),
                None => (cell.center().x, Align::Center),
                _ => (cell.left() + 6.0, Align::Min),
            };
            let at = Pos2::new(at, cell.center().y);
            let (drawn, _) = line(ui, at, align, w - 14.0, label, 11.0, color);
            if arrow {
                // beside the label: after it, or before a right aligned one
                let x = match align {
                    Align::Max => at.x - drawn - 8.0,
                    _ => at.x + drawn + 8.0,
                };
                let up = if self.descending { -3.0 } else { 3.0 };
                ui.painter().add(egui::Shape::convex_polygon(
                    vec![
                        Pos2::new(x - 3.5, at.y + up / 2.0),
                        Pos2::new(x + 3.5, at.y + up / 2.0),
                        Pos2::new(x, at.y - up / 2.0 - up / 3.0),
                    ],
                    color,
                    Stroke::NONE,
                ));
            }
        }
    }

    fn row(
        &self,
        ui: &Ui,
        rect: Rect,
        cols: Columns,
        e: &Entry,
        status: Option<&ModStatus>,
    ) -> bool {
        let y = rect.center().y;
        let color = match status {
            _ if e.dir => GOLD,
            Some(ModStatus::NeedsRecrypt) => AMBER,
            Some(ModStatus::Invalid(_)) => RED,
            _ => INK,
        };
        let name = if e.dir {
            format!("{}/", e.name)
        } else {
            e.name.clone()
        };
        // a mod that cannot be chosen says so over the date and size columns
        let problem = match status {
            Some(ModStatus::NeedsRecrypt) => Some(("needs orb mod recrypt", AMBER)),
            Some(ModStatus::Invalid(_)) => Some(("not a mod", RED)),
            _ => None,
        };
        let left = rect.left() + 6.0;
        let name_w = cols.name - 10.0;
        // the folder of a search result keeps a third of the column at least
        let folder_w = if e.folder.is_empty() {
            0.0
        } else {
            name_w / 3.0
        };
        let (used, mut cut) = line(
            ui,
            Pos2::new(left, y),
            Align::Min,
            name_w - folder_w,
            &name,
            13.0,
            color,
        );
        if !e.folder.is_empty() {
            let at = Pos2::new(left + used + 8.0, y);
            let folder = format!("in {}", e.folder);
            cut |= line(
                ui,
                at,
                Align::Min,
                name_w - used - 8.0,
                &folder,
                11.0,
                INK_DIM,
            )
            .1;
        }
        let date_left = rect.left() + cols.name;
        if let Some((text, color)) = problem {
            let at = Pos2::new(date_left + cols.date + cols.size - 6.0, y);
            line(ui, at, Align::Max, cols.date + cols.size, text, 11.0, color);
            return cut;
        }
        let date = if cols.date < DATE_W {
            e.date_text.get(..10).unwrap_or(&e.date_text)
        } else {
            &e.date_text
        };
        let at = Pos2::new(date_left + 6.0, y);
        line(ui, at, Align::Min, cols.date - 6.0, date, 11.0, INK_DIM);
        if !e.dir {
            let at = Pos2::new(date_left + cols.date + cols.size - 6.0, y);
            line(
                ui,
                at,
                Align::Max,
                cols.size - 6.0,
                &human_size(e.size),
                11.0,
                INK_DIM,
            );
        }
        if e.rack && cols.rack > 0.0 {
            let center = Pos2::new(date_left + cols.date + cols.size + cols.rack / 2.0, y);
            let badge = Rect::from_center_size(center, Vec2::new(30.0, 13.0));
            ui.painter().rect_stroke(
                badge,
                3.0,
                Stroke::new(1.0, ORANGE),
                egui::StrokeKind::Inside,
            );
            line(ui, center, Align::Center, 30.0, "RBR", 9.0, ORANGE);
        }
        cut
    }

    /// Draws the headings and the list; true when a row was double clicked.
    pub(super) fn table(&mut self, ui: &mut Ui, height: f32, settings: &mut Settings) -> bool {
        let mut activated = false;
        let mut clicked = None;
        let n = self.view.len();
        let width = ui.available_width();
        let cols = Columns::of(width, self.song_mode());
        ui.spacing_mut().item_spacing.y = 0.0;
        self.headings(ui, cols, settings);
        // a click on a heading may have changed the order, not the number
        ui.allocate_ui(Vec2::new(width, height), |ui| {
            egui::Frame::new().fill(BG).show(ui, |ui| {
                ui.set_min_size(Vec2::new(ui.available_width(), height));
                let mut area = egui::ScrollArea::vertical()
                    .id_salt("orb_browser_list")
                    .auto_shrink([false, false])
                    .max_height(height);
                if self.scroll_to_selected {
                    if let Some(i) = self.selected {
                        let top = i as f32 * ROW_H;
                        let mut off = self.scroll;
                        if top < off {
                            off = top;
                        } else if top + ROW_H > off + self.view_h {
                            off = top + ROW_H - self.view_h;
                        }
                        area = area.vertical_scroll_offset(off.max(0.0));
                    }
                    self.scroll_to_selected = false;
                }
                let out = area.show_rows(ui, ROW_H, n, |ui, range| {
                    for i in range {
                        let e = self.entry(i).clone();
                        let is_mod = self.mode == Mode::ChooseMod && !e.dir;
                        let status = is_mod.then(|| self.mod_status(&e.path));
                        let (rect, r) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), ROW_H),
                            Sense::click(),
                        );
                        self.hits.push((format!("row:{}", e.name), rect));
                        if self.selected == Some(i) {
                            ui.painter().rect_filled(rect, 2.0, SLATE);
                            ui.painter().rect_stroke(
                                rect,
                                2.0,
                                Stroke::new(1.0, ORANGE),
                                egui::StrokeKind::Inside,
                            );
                        } else if r.hovered() {
                            ui.painter().rect_filled(rect, 2.0, SLATE_DARK);
                        }
                        let cut = self.row(ui, rect, cols, &e, status.as_ref());
                        if r.clicked() {
                            clicked = Some(i);
                        }
                        if r.double_clicked() {
                            activated = true;
                        }
                        if cut {
                            r.on_hover_text(e.path.display().to_string());
                        }
                    }
                });
                self.scroll = out.state.clamped_offset().y;
                self.view_h = out.inner_rect.height();
                if n == 0 {
                    let text = if self.searching_below() && !self.search_state().done {
                        "searching..."
                    } else {
                        "no matching files"
                    };
                    ui.painter().text(
                        out.inner_rect.center(),
                        Align2::CENTER_CENTER,
                        text,
                        FontId::proportional(12.0),
                        INK_DIM,
                    );
                }
            });
        });
        ui.painter().hline(
            ui.min_rect().x_range(),
            ui.min_rect().top() + HEAD_H,
            Stroke::new(1.0, SLATE_LINE),
        );
        if let Some(i) = clicked {
            // A click does not move the view: the row is under the pointer already.
            self.select(i);
            self.scroll_to_selected = false;
        }
        activated
    }

    /// How the search of the subfolders stands, while one is on.
    pub(super) fn search_line(&self, ui: &mut Ui) {
        if !self.searching_below() {
            return;
        }
        let state = self.search_state();
        let n = self.view.len();
        let s = if n == 1 { "" } else { "s" };
        let mut text = if !state.done {
            format!("Searching this folder and below... {n} found")
        } else {
            format!("{n} file{s} in this folder and below")
        };
        if state.limited {
            text = format!(
                "Stopped at the limit of the search: {n} shown. Choose a folder further down."
            );
        }
        if state.unreadable > 0 {
            text += &format!(" ({} folders could not be read)", state.unreadable);
        }
        let color = if state.limited { AMBER } else { INK_DIM };
        block(ui, &[(text, color)], 1);
    }

    /// The facts of the selected song, in `rows` lines that are there with or without one.
    pub(super) fn facts_lines(&mut self, ui: &mut Ui, rows: usize) {
        let lines = match (&self.facts_for, &self.facts) {
            (None, _) => Vec::new(),
            (Some(_), None) => vec![("Reading the song...".to_string(), INK_DIM)],
            (Some(_), Some(f)) => describe(f),
        };
        let rect = block(ui, &lines, rows);
        self.hits.push(("facts".into(), rect));
    }

    /// The grip in the lower right corner; `size` is what the dialog has now (width, list).
    pub(super) fn grip(&mut self, ui: &mut Ui, settings: &mut Settings, size: (f32, f32)) {
        let (rect, r) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::drag());
        let color = if r.hovered() || r.dragged() {
            INK
        } else {
            INK_DIM
        };
        for k in [3.0, 7.0, 11.0] {
            ui.painter().line_segment(
                [
                    rect.right_bottom() - Vec2::new(k, 0.0),
                    rect.right_bottom() - Vec2::new(0.0, k),
                ],
                Stroke::new(1.0, color),
            );
        }
        self.hits.push(("grip".into(), rect));
        if r.dragged() {
            // the dialog stays centered: each side moves half
            let d = r.drag_delta() * 2.0;
            settings.browser_width = Some((size.0 + d.x).max(300.0));
            settings.browser_height = Some((size.1 + d.y).max(60.0));
        }
        if r.drag_stopped() {
            self.save_settings(settings);
        }
        r.on_hover_cursor(egui::CursorIcon::ResizeNwSe);
    }
}

/// The sentences about the selected song.
fn describe(f: &Facts) -> Vec<(String, Color32)> {
    let mut out = Vec::new();
    out.push(match &f.song {
        SongLine::Song {
            title,
            bpm,
            mod_name,
        } => {
            let title = if title.trim().is_empty() {
                "No title".to_string()
            } else {
                format!("\"{}\"", title.trim())
            };
            (format!("{title}  ·  {bpm:.0} BPM  ·  Mod: {mod_name}"), INK)
        }
        SongLine::AiSong => ("AI song: opens in File > AI Song".to_string(), INK),
        SongLine::Unreadable(e) => (format!("Cannot read the song: {e}"), RED),
        // nothing is known of its rack either
        SongLine::Failed => return vec![("Reading this song failed".to_string(), RED)],
    });
    match &f.rack {
        RackLine::None => {
            if f.song != SongLine::AiSong {
                out.push(("No rack: a plain ReBirth song".to_string(), INK_DIM));
            }
        }
        RackLine::Unreadable(e) => {
            out.push((format!("The rack file cannot be read: {e}"), RED));
        }
        RackLine::Rack {
            on,
            modules,
            unknown,
            missing,
            folder_error,
            note,
        } => {
            let power = if *on { "POWER on" } else { "in bypass" };
            let count = match modules.len() {
                0 => "no modules".to_string(),
                1 => format!("1 module: {}", modules[0]),
                n => format!("{n} modules: {}", modules.join(", ")),
            };
            out.push((format!("Rack {power}  ·  {count}"), INK));
            if let Some(e) = folder_error {
                let text = format!("Warning: third-party modules could not be checked: {e}");
                out.push((text, AMBER));
            }
            out.extend(missing_lines(missing).into_iter().map(|t| (t, AMBER)));
            if !unknown.is_empty() {
                let text = format!(
                    "Warning: this app does not have {}; the song opens without {}",
                    unknown.join(", "),
                    if unknown.len() == 1 { "it" } else { "them" }
                );
                out.push((text, AMBER));
            }
            if !note.is_empty() {
                out.push((format!("Rack file: {note}"), AMBER));
            }
        }
    }
    out
}

/// The most modules a warning names; the rest are counted.
const MAX_NAMED: usize = 3;

/// A warning for each of the reader's reasons for a third-party module of the rack not to run.
fn missing_lines(missing: &[(String, MissingModule)]) -> Vec<String> {
    let reasons = [
        (Why::NotInstalled, "not installed"),
        (Why::OtherVersion, "another version installed"),
        (Why::Broken, "installed but broken"),
        (Why::Ports, "installed version lacks a cabled port"),
        (Why::Latency, "installed version's latency does not fit"),
    ];
    let mut out = Vec::new();
    for (why, head) in reasons {
        let these: Vec<_> = missing.iter().filter(|(_, m)| m.why == why).collect();
        let named: Vec<String> = these
            .iter()
            .take(MAX_NAMED)
            .map(|(name, m)| {
                let mut wants = m.id.clone();
                if !m.version.is_empty() {
                    wants = format!("{wants} {}", m.version);
                }
                // which one is there, where that says more than "it has an error"
                if let Some((a, b, c)) = m.installed.filter(|_| why != Why::Broken) {
                    wants = format!("{wants}; you have {a}.{b}.{c}");
                }
                format!("{name} ({wants})")
            })
            .collect();
        if named.is_empty() {
            continue;
        }
        let more = match these.len() - named.len() {
            0 => String::new(),
            n => format!(" and {n} more"),
        };
        out.push(format!("Warning: {head}: {}{more}", named.join(", ")));
    }
    out
}

/// `lines` in a block of `rows` rows of a fixed height. A long line wraps into the rows that
/// the lines after it leave free, and is cut there; with more lines than rows the last ones join
/// the last row. The whole text shows on hover when something is cut.
fn block(ui: &mut Ui, lines: &[(String, Color32)], rows: usize) -> Rect {
    let width = ui.available_width();
    let (rect, r) = ui.allocate_exact_size(Vec2::new(width, rows as f32 * LINE_H), Sense::hover());
    let mut shown: Vec<(String, Color32)> = lines.to_vec();
    let mut cut = false;
    while shown.len() > rows.max(1) {
        let (text, color) = shown.pop().expect("more lines than rows");
        let last = shown.last_mut().expect("a row");
        last.0 = format!("{}  ·  {text}", last.0);
        if color == AMBER || color == RED {
            last.1 = color;
        }
        cut = true;
    }
    let mut row = 0;
    for (i, (text, color)) in shown.iter().enumerate() {
        let format = TextFormat {
            line_height: Some(LINE_H),
            ..TextFormat::simple(FontId::proportional(12.0), *color)
        };
        let mut job = LayoutJob::single_section(text.clone(), format);
        job.wrap = TextWrapping {
            max_width: width - 4.0,
            max_rows: rows.saturating_sub(row + (shown.len() - i - 1)).max(1),
            ..Default::default()
        };
        let galley = ui.painter().layout_job(job);
        cut |= galley.elided;
        let at = Pos2::new(rect.left() + 2.0, rect.top() + row as f32 * LINE_H);
        row += galley.rows.len();
        ui.painter().galley(at, galley, *color);
    }
    if cut {
        let all: Vec<&str> = lines.iter().map(|(t, _)| t.as_str()).collect();
        r.on_hover_text(all.join("\n"));
    }
    rect
}

#[cfg(test)]
mod tests {
    use super::*;

    fn module(id: &str, installed: Option<(u32, u32, u32)>, why: Why) -> (String, MissingModule) {
        let m = MissingModule {
            id: id.into(),
            version: "1.2.0".into(),
            installed,
            why,
        };
        ("Echo".into(), m)
    }

    #[test]
    fn the_readers_ports_and_latency_have_their_own_warnings() {
        let same = Some((1, 2, 0));
        let all = [
            module("acme.a", same, Why::Ports),
            module("acme.b", same, Why::Latency),
        ];
        assert_eq!(
            missing_lines(&all),
            [
                "Warning: installed version lacks a cabled port: \
                 Echo (acme.a 1.2.0; you have 1.2.0)",
                "Warning: installed version's latency does not fit: \
                 Echo (acme.b 1.2.0; you have 1.2.0)",
            ]
        );
    }

    #[test]
    fn a_folder_that_cannot_be_read_is_said_once_and_nothing_else_of_the_modules() {
        let facts = Facts {
            song: SongLine::AiSong,
            rack: RackLine::Rack {
                on: true,
                modules: vec!["Echo".into()],
                unknown: vec![],
                missing: vec![],
                folder_error: Some("mods: cannot read the modules folder: no".into()),
                note: String::new(),
            },
        };
        let lines: Vec<String> = describe(&facts).into_iter().map(|(t, _)| t).collect();
        assert_eq!(
            lines[2..],
            ["Warning: third-party modules could not be checked: \
              mods: cannot read the modules folder: no"]
        );
    }

    #[test]
    fn each_way_of_not_running_has_its_warning_and_a_long_list_is_cut() {
        let v = Some((2, 0, 1));
        let mut all = vec![
            module("acme.old", v, Why::OtherVersion),
            module("acme.bad", v, Why::Broken),
            module("acme.worse", None, Why::Broken),
        ];
        for n in 0..5 {
            all.push(module(&format!("acme.gone{n}"), None, Why::NotInstalled));
        }
        assert_eq!(
            missing_lines(&all),
            [
                "Warning: not installed: Echo (acme.gone0 1.2.0), Echo (acme.gone1 1.2.0), \
                 Echo (acme.gone2 1.2.0) and 2 more",
                "Warning: another version installed: Echo (acme.old 1.2.0; you have 2.0.1)",
                "Warning: installed but broken: Echo (acme.bad 1.2.0), Echo (acme.worse 1.2.0)",
            ]
        );
        assert!(missing_lines(&[]).is_empty());
    }
}
