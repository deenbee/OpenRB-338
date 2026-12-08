//! Step-grid editors for the TR-808 and TR-909 pattern rows.

use arboard::Clipboard;
use eframe::egui::{
    self, Color32, Context, Id, PointerButton, RichText, Sense, Stroke, Vec2, Window,
};

use crate::app::App;
use crate::behavior::{self, Mods};
use crate::drum_presets;
use crate::model::{BAR, Event, Panel};

const NAMES_808: [&str; 12] = [
    "AC", "BD", "SD", "LT/LC", "MT/MC", "HT/HC", "RS/CL", "CP/MA", "CB", "CY", "OH", "CH",
];
const NAMES_909: [&str; 12] = [
    "AC", "BD", "SD", "LT", "MT", "HT", "RS", "CP", "CH", "OH", "CC", "RC",
];

#[derive(Clone, Debug)]
pub struct DrumStepEditor {
    pub row: usize,
    pub serial: u32,
    pub auto_play: bool,
    /// Override of the pattern being edited when in pattern mode (None = follow the song's
    /// pattern automation for this row). Used to show a visual hint that Paste is available.
    pub pattern_override: Option<u8>,
    /// What is currently on the system clipboard for this editor: (machine, row).
    /// Used to show a visual hint that Paste is available.
    pub clipboard_has: Option<(String, usize)>,
}

#[derive(Clone, Copy, Default)]
struct GridGesture {
    active: bool,
    middle: bool,
    value: u8,
    last: Option<(usize, usize)>,
}

impl App {
    pub(crate) fn open_drum_editor(&mut self, row: usize) {
        if !(2..=3).contains(&row) {
            return;
        }
        let i = row - 2;
        self.drum_editor_serial[i] += 1;
        self.drum_editor[i] = Some(DrumStepEditor {
            row,
            serial: self.drum_editor_serial[i],
            auto_play: if row == 2 {
                self.settings.drum_auto_play_808
            } else {
                self.settings.drum_auto_play_909
            },
            pattern_override: None,
            clipboard_has: None,
        });
    }

    pub(crate) fn drum_editor_ui(&mut self, ctx: &Context) {
        for i in 0..2 {
            let Some(mut editor) = self.drum_editor[i].clone() else {
                continue;
            };
            let mut open = true;
            let label = if editor.row == 2 { "TR-808" } else { "TR-909" };
            // 900: the top bar holds the preset menu
            let win_size = Vec2::new(900.0, 470.0);
            let win_pos = egui::Pos2::new(
                ctx.content_rect().center().x - 760.0 / 2.0 - 120.0,
                ctx.content_rect().center().y - win_size.y / 2.0,
            );
            Window::new(format!("{label} - Step Editor"))
                .id(Id::unique(("drum_editor", editor.row, editor.serial)))
                .open(&mut open)
                .default_pos(win_pos)
                .default_size(win_size)
                .min_size(Vec2::new(600.0, 360.0))
                .show(ctx, |ui| {
                    crate::wood::cheeks(ui, |ui| self.drum_editor_content(ui, &mut editor))
                });
            if !open {
                self.drum_editor[i] = None;
            } else {
                self.drum_editor[i] = Some(editor);
            }
        }
    }

    fn drum_editor_content(&mut self, ui: &mut egui::Ui, editor: &mut DrumStepEditor) {
        let row = editor.row;
        let is808 = row == 2;
        let names = if is808 { &NAMES_808 } else { &NAMES_909 };
        let song_mode = self.panel.transport.song_mode;
        // In pattern mode the user can pick any pattern to edit; in song mode we follow the
        // song's pattern automation for this row.
        let pat = if song_mode {
            self.panel.rows[row].pattern as usize
        } else {
            editor
                .pattern_override
                .unwrap_or(self.panel.rows[row].pattern) as usize
        };
        let len = self.panel.rows[row].len[pat].clamp(1, 16) as usize;
        let current = if is808 {
            self.panel.playing_step808
        } else {
            self.panel.playing_step909
        };

        let mut auto_play_changed = false;
        ui.horizontal(|ui| {
            ui.heading(if is808 { "TR-808" } else { "TR-909" });
            ui.separator();
            if !song_mode {
                ui.label(RichText::new("Pattern:").color(Color32::from_rgb(0x90, 0x9a, 0xa8)));
                egui::ComboBox::from_id_salt(("drum_editor_pat_combo", row, editor.serial))
                    .selected_text(RichText::new(behavior::pattern_label(pat as u8)).strong())
                    .show_ui(ui, |ui| {
                        for p in 0..32u8 {
                            let label = behavior::pattern_label(p);
                            let is_sel = pat == p as usize;
                            if ui.selectable_label(is_sel, label).clicked() {
                                editor.pattern_override = Some(p);
                                self.panel.rows[row].pattern = p;
                                self.panel.emit(Event::Pattern { row, pattern: p });
                            }
                        }
                    });
                ui.separator();
            } else {
                ui.label(format!("Pattern: {}", behavior::pattern_label(pat as u8)));
                ui.separator();
            }
            ui.label("Steps:");
            self.pattern_steps_control(ui, ("drum_editor", row, editor.serial), row, pat as u8);
            ui.separator();
            let mut shuffle = self.panel.rows[row].shuffle[pat];
            if ui.checkbox(&mut shuffle, "Shuffle").changed() {
                self.panel.set_pattern_shuffle(row, pat as u8, shuffle);
            }
            ui.separator();
            auto_play_changed = ui.checkbox(&mut editor.auto_play, "Auto play").changed();
            ui.separator();
            if ui.button("Copy").clicked() {
                self.drum_copy(row, editor);
            }
            let want_machine = if is808 { "808" } else { "909" };
            let paste_enabled = editor
                .clipboard_has
                .as_ref()
                .is_some_and(|(m, r)| m == want_machine && *r == row);
            let paste_btn = ui.add_enabled(paste_enabled, egui::Button::new("Paste"));
            if paste_btn.clicked() {
                self.drum_paste(ui, row);
            }
            if paste_enabled {
                paste_btn.on_hover_text("Paste drum pattern from clipboard");
            } else {
                paste_btn.on_hover_text("No compatible drum pattern on clipboard");
            }
            ui.separator();
            // the factory presets: read only, loading one is an edit of the current pattern
            let mut load = None;
            egui::ComboBox::from_id_salt(("drum_editor_preset", row, editor.serial))
                .width(150.0)
                .selected_text("Load preset…")
                .show_ui(ui, |ui| {
                    for preset in drum_presets::presets(row) {
                        if ui.selectable_label(false, preset.name).clicked() {
                            load = Some(preset);
                        }
                    }
                })
                .response
                .on_hover_text(
                    "Factory presets (read only): replace this pattern's steps, length and \
                     shuffle, and set the machine's knobs",
                );
            if let Some(preset) = load {
                self.panel.load_drum_preset(row, preset);
                self.doc.modified = true;
                self.status = Some(format!(
                    "Loaded the {} preset \"{}\" into Pattern {}",
                    if is808 { "TR-808" } else { "TR-909" },
                    preset.name,
                    behavior::pattern_label(self.panel.rows[row].pattern)
                ));
            }
        });
        if auto_play_changed {
            if is808 {
                self.settings.drum_auto_play_808 = editor.auto_play;
            } else {
                self.settings.drum_auto_play_909 = editor.auto_play;
            }
            if let Err(e) = self.settings.save() {
                self.fail(e);
            }
        }
        ui.label(
            RichText::new(if is808 {
                "Click or drag to paint hits. AC marks accents."
            } else {
                "Click or drag to paint hits; middle-click paints flam. Ctrl = low, Alt = accent."
            })
            .size(11.0)
            .color(Color32::from_rgb(0x90, 0x9a, 0xa8)),
        );
        ui.separator();

        // Song position display and arrows (only in Song mode), same as the TB-303 piano roll.
        let song_mode = self.panel.transport.song_mode;
        if song_mode {
            let current_bar = self.panel.transport.position / BAR + 1;
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Song position:").color(Color32::from_rgb(0x90, 0x9a, 0xa8)),
                );
                self.transport_bar_control(ui, ("drum_editor", row, editor.serial));
                ui.label(format!("(Bar {current_bar})"));
            });
        }

        let cell_w = ((ui.available_width() - 78.0) / 16.0).clamp(22.0, 48.0);
        let cell_h = 25.0;
        let grid_w = cell_w * 16.0;
        let grid_h = cell_h * 12.0;
        let header_h = 20.0;
        let (rect, response) = ui.allocate_exact_size(
            Vec2::new(grid_w + 78.0, grid_h + header_h),
            Sense::click_and_drag(),
        );
        let painter = ui.painter_at(rect);
        let label_w = 76.0;
        let grid_x = rect.min.x + label_w;
        for step in 0..16 {
            painter.text(
                egui::pos2(
                    grid_x + (step as f32 + 0.5) * cell_w,
                    rect.min.y + header_h - 3.0,
                ),
                egui::Align2::CENTER_BOTTOM,
                format!("{}", step + 1),
                egui::FontId::proportional(9.0),
                Color32::from_rgb(0x90, 0x9a, 0xa8),
            );
        }
        for (instrument, name) in names.iter().enumerate().take(12) {
            let y = rect.min.y + header_h + instrument as f32 * cell_h;
            let name_rect = egui::Rect::from_min_size(
                egui::pos2(rect.min.x, y),
                Vec2::new(label_w - 3.0, cell_h),
            );
            painter.rect_filled(name_rect, 2.0, Color32::from_rgb(0x25, 0x2a, 0x33));
            painter.text(
                name_rect.left_center() + Vec2::new(5.0, 0.0),
                egui::Align2::LEFT_CENTER,
                *name,
                egui::FontId::proportional(12.0),
                Color32::from_rgb(0xd0, 0xd6, 0xe0),
            );
            for step in 0..16 {
                let x = grid_x + step as f32 * cell_w;
                let cell = egui::Rect::from_min_size(
                    egui::pos2(x + 1.0, y + 1.0),
                    Vec2::new(cell_w - 2.0, cell_h - 2.0),
                );
                let value = if is808 {
                    u8::from(self.panel.steps808[instrument][step])
                } else {
                    self.panel.steps909[instrument][step]
                };
                let on_color = match value {
                    0 => Color32::from_rgb(0x29, 0x30, 0x3a),
                    1 => Color32::from_rgb(0xd8, 0x72, 0x35),
                    2 => Color32::from_rgb(0xe8, 0x43, 0x4b),
                    _ => Color32::from_rgb(0x42, 0xb5, 0x78),
                };
                painter.rect_filled(
                    cell,
                    3.0,
                    if step >= len {
                        if value == 0 {
                            Color32::from_rgb(0x20, 0x24, 0x2b)
                        } else {
                            on_color.gamma_multiply(0.45)
                        }
                    } else {
                        on_color
                    },
                );
                painter.rect_stroke(
                    cell,
                    3.0,
                    Stroke::new(
                        if current == Some(step) { 1.5 } else { 0.5 },
                        if current == Some(step) {
                            Color32::from_rgb(0xff, 0xc0, 0x54)
                        } else {
                            Color32::from_rgb(0x48, 0x52, 0x62)
                        },
                    ),
                    egui::StrokeKind::Inside,
                );
            }
        }
        if len < 16 {
            let x = grid_x + len as f32 * cell_w;
            painter.line_segment(
                [
                    egui::pos2(x, rect.min.y + header_h),
                    egui::pos2(x, rect.max.y),
                ],
                Stroke::new(1.5, Color32::from_rgb(105, 158, 220)),
            );
        }
        let gesture_id = ui.make_persistent_id(("drum_grid_gesture", row, editor.serial));
        let mut gesture: GridGesture = ui
            .data(|data| data.get_temp(gesture_id))
            .unwrap_or_default();
        let (primary_pressed, primary_down, middle_pressed, middle_down, pointer) = ui.input(|i| {
            (
                i.pointer.button_pressed(PointerButton::Primary),
                i.pointer.button_down(PointerButton::Primary),
                i.pointer.button_pressed(PointerButton::Middle),
                i.pointer.button_down(PointerButton::Middle),
                i.pointer.latest_pos(),
            )
        });
        let primary = response.hovered() && (primary_pressed || primary_down)
            || response.dragged_by(PointerButton::Primary);
        let middle = !is808
            && (response.hovered() && (middle_pressed || middle_down)
                || response.dragged_by(PointerButton::Middle));
        if let Some(pos) = pointer.filter(|_| primary || middle) {
            let x = pos.x - grid_x;
            let y = pos.y - rect.min.y - header_h;
            if x >= 0.0 && y >= 0.0 {
                let cell = ((y / cell_h) as usize, (x / cell_w) as usize);
                if cell.0 < 12 && cell.1 < 16 {
                    let new_gesture = !gesture.active || gesture.middle != middle;
                    if new_gesture {
                        let (instrument, step) = cell;
                        gesture.value = if middle {
                            3
                        } else if is808 {
                            u8::from(!self.panel.steps808[instrument][step])
                        } else {
                            let mods = ui.input(|i| i.modifiers);
                            self.panel.step909_new_value_for(
                                instrument,
                                step,
                                Mods {
                                    ctrl: mods.ctrl,
                                    alt: mods.alt,
                                },
                            )
                        };
                        gesture.active = true;
                        gesture.middle = middle;
                        gesture.last = None;
                    }
                    if let Some(last) = gesture.last {
                        for (instrument, step) in cells_between(last, cell) {
                            self.paint_drum_cell(is808, instrument, step, gesture.value);
                            if editor.auto_play {
                                self.preview_drum(row, instrument);
                            }
                        }
                    } else {
                        self.paint_drum_cell(is808, cell.0, cell.1, gesture.value);
                        if editor.auto_play {
                            self.preview_drum(row, cell.0);
                        }
                    }
                    gesture.last = Some(cell);
                }
            }
        }
        if !primary_down && !middle_down {
            gesture.active = false;
            gesture.last = None;
        }
        ui.data_mut(|data| data.insert_temp(gesture_id, gesture));
    }

    fn paint_drum_cell(&mut self, is808: bool, instrument: usize, step: usize, value: u8) {
        if is808 {
            self.panel
                .set_step808_instrument(instrument, step, value != 0);
        } else {
            self.panel.set_step909_instrument(instrument, step, value);
        }
    }

    fn preview_drum(&mut self, row: usize, instrument: usize) {
        if let Some(link) = &mut self.link {
            link.preview_drum(&self.panel, row, instrument);
        }
    }

    /// Serializes the current drum pattern (machine, row, pattern, length, and all
    /// 12x16 step values) into a text for the system clipboard.
    fn drum_serialize(&self, row: usize) -> String {
        let is808 = row == 2;
        let pat = self.panel.rows[row].pattern as usize;
        let len = self.panel.rows[row].len[pat].clamp(1, 16);
        let mut out = String::new();
        out.push_str("F38-DRUM-COPY v2\n");
        let shuffle = self.panel.rows[row].shuffle[pat];
        out.push_str(&format!(
            "machine:{} row:{} pattern:{} len:{} shuffle:{}\n",
            if is808 { "808" } else { "909" },
            row,
            pat,
            len,
            u8::from(shuffle)
        ));
        for instrument in 0..12usize {
            out.push_str(&format!("{}:", instrument));
            for step in 0..16usize {
                let v = if is808 {
                    u8::from(self.panel.steps808[instrument][step])
                } else {
                    self.panel.steps909[instrument][step]
                };
                if step > 0 {
                    out.push(',');
                }
                out.push_str(&v.to_string());
            }
            out.push('\n');
        }
        out
    }

    /// Pastes a previously copied drum pattern from `text` into the current pattern,
    /// including its length. Only applies when the machine and row match.
    fn drum_deserialize(&mut self, row: usize, text: &str) {
        let is808 = row == 2;
        let mut lines = text.lines();
        let Some(header) = lines.next() else {
            return;
        };
        if header != "F38-DRUM-COPY v2" {
            return;
        }
        let Some(meta) = lines.next() else {
            return;
        };
        // Parse: machine:808 row:2 pattern:3 len:8
        let mut machine = None;
        let mut clip_row: Option<usize> = None;
        let mut clip_len: Option<u8> = None;
        let mut clip_shuffle: Option<bool> = None;
        for token in meta.split_whitespace() {
            if let Some(rest) = token.strip_prefix("machine:") {
                machine = Some(rest.to_string());
            } else if let Some(rest) = token.strip_prefix("row:") {
                clip_row = rest.parse().ok();
            } else if let Some(rest) = token.strip_prefix("len:") {
                clip_len = rest.parse().ok();
            } else if let Some(rest) = token.strip_prefix("shuffle:") {
                clip_shuffle = rest.parse::<u8>().ok().map(|value| value != 0);
            }
        }
        let Some(machine) = machine else { return };
        let Some(clip_row) = clip_row else { return };
        let Some(clip_len) = clip_len else { return };
        let Some(clip_shuffle) = clip_shuffle else {
            return;
        };
        if machine != if is808 { "808" } else { "909" } {
            return;
        }
        if clip_row != row {
            return;
        }
        let pattern = self.panel.rows[row].pattern;
        self.panel.set_pattern_shuffle(row, pattern, clip_shuffle);
        // Apply length
        let pat = self.panel.rows[row].pattern as usize;
        let current_len = self.panel.rows[row].len[pat];
        for _ in 0..current_len.abs_diff(clip_len.clamp(1, 16)) {
            let delta = if clip_len > current_len { 1 } else { -1 };
            self.panel.step_pattern_len(row, pat as u8, delta);
        }
        // Apply steps
        for (instrument, line) in lines.enumerate().take(12) {
            if instrument >= 12 {
                break;
            }
            let mut parts = line.splitn(2, ':');
            let _idx: Option<usize> = parts.next().and_then(|s| s.parse().ok());
            let Some(values) = parts.next() else {
                continue;
            };
            for (step, v) in values.split(',').enumerate().take(16) {
                let Ok(v) = v.trim().parse::<u8>() else {
                    continue;
                };
                if is808 {
                    self.panel.set_step808_instrument(instrument, step, v != 0);
                } else {
                    self.panel.set_step909_instrument(instrument, step, v);
                }
            }
        }
    }

    /// Copies the current drum pattern to the system clipboard.
    fn drum_copy(&mut self, row: usize, editor: &mut DrumStepEditor) {
        let is808 = row == 2;
        let text = self.drum_serialize(row);
        if let Ok(mut cb) = Clipboard::new()
            && cb.set_text(text).is_ok()
        {
            editor.clipboard_has = Some((if is808 { "808".into() } else { "909".into() }, row));
        }
    }

    /// Pastes a drum pattern from the system clipboard into the current pattern.
    /// Shows a status message when the clipboard has nothing usable.
    fn drum_paste(&mut self, _ui: &mut egui::Ui, row: usize) {
        let is808 = row == 2;
        let text = if let Ok(mut cb) = Clipboard::new() {
            cb.get_text().unwrap_or_default()
        } else {
            String::new()
        };
        if text.is_empty() {
            return;
        }
        // Check whether the clipboard content matches this machine/row before
        // attempting to apply, so we don't silently ignore unrelated clipboard data.
        let usable = text.lines().nth(1).is_some_and(|meta| {
            let mut machine = None;
            let mut clip_row: Option<usize> = None;
            for token in meta.split_whitespace() {
                if let Some(r) = token.strip_prefix("machine:") {
                    machine = Some(r.to_string());
                } else if let Some(r) = token.strip_prefix("row:") {
                    clip_row = r.parse().ok();
                }
            }
            machine == Some(if is808 { "808".into() } else { "909".into() })
                && clip_row == Some(row)
        });
        if !usable {
            return;
        }
        self.drum_deserialize(row, &text);
    }
}

fn cells_between(a: (usize, usize), b: (usize, usize)) -> Vec<(usize, usize)> {
    let dr = b.0 as isize - a.0 as isize;
    let dc = b.1 as isize - a.1 as isize;
    let count = dr.unsigned_abs().max(dc.unsigned_abs());
    (1..=count)
        .map(|i| {
            let f = i as f32 / count as f32;
            (
                (a.0 as f32 + dr as f32 * f).round() as usize,
                (a.1 as f32 + dc as f32 * f).round() as usize,
            )
        })
        .collect()
}

impl Panel {
    pub fn set_step808_instrument(&mut self, instrument: usize, step: usize, on: bool) {
        if instrument < 12 && step < 16 && self.steps808[instrument][step] != on {
            self.steps808[instrument][step] = on;
            self.emit(Event::Step808 {
                instrument,
                step,
                on,
            });
        }
    }

    pub fn set_step909_instrument(&mut self, instrument: usize, step: usize, value: u8) {
        if instrument >= 12 || step >= 16 || self.steps909[instrument][step] == value {
            return;
        }
        self.steps909[instrument][step] = value;
        self.emit(Event::Step909 {
            instrument,
            step,
            value,
        });
        if value != 0 && matches!(instrument, 8 | 9) {
            let other = 17 - instrument;
            if self.steps909[other][step] != 0 {
                self.steps909[other][step] = 0;
                self.emit(Event::Step909 {
                    instrument: other,
                    step,
                    value: 0,
                });
            }
        }
    }
}
