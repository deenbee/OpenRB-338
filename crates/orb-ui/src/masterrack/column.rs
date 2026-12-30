//! The module column at the left of the Master Rack, and the dragging of modules (task-207,
//! docs/modular_rack.md 2.1, 4).
//!
//! The column has a cell per movable kind: its name, how many of its copies are in the rack,
//! and a picture of its front. The picture is the front itself, drawn small and disabled from a
//! rack of its own with the default settings, so it follows the skin and the texture. A cell is
//! dragged into the rack to insert a module; a module is dragged by its title to another place,
//! or back to the column to take it out (or right click, Remove). The engine's patch does the
//! cabling (`RackSettings::insert`, `move_to`, `remove`); the app sends the result to the
//! player, which compiles its plan before the audio thread sees it.
//!
//! The column is the window's only: hidden when the program starts, and not scaled by the ZOOM.

use std::collections::HashMap;

use eframe::egui::{
    self, Align2, Color32, CursorIcon, FontId, Id, LayerId, Order, PointerButton, Pos2, Rect,
    Sense, Shape, Stroke, StrokeKind, Ui,
    emath::TSTransform,
    epaint::ClippedShape,
    layers::{PaintList, ShapeIdx},
    pos2, vec2,
};
use orb_engine::frame::Route;
use orb_engine::master_rack::{
    MACHINES, MAX_COPIES, MAX_MODULES, MasterRackSettings, ModuleKind, ModuleRef, PatchError,
    PortRef, RackPatch, Routed,
};

use super::patch::port_label;
use super::plate::{Plate, kind_name, module_front, name_in};
use super::{
    AMBER, BG, CREAM, CUSTOM, LABEL, MasterRack, PLATE, PLATE_EDGE, PLATE_GAP, live, texture_id,
    zoom,
};
use crate::art;
use crate::rack_file::RackModules;
use crate::settings::{DeskTexture, RackTexture, UiVariant};

/// The width the column adds to the window, with the gap at its right.
pub(super) const COLUMN_W: f32 = 224.0;
pub(super) const GAP: f32 = 8.0;

/// The width of a front in the rack at 1x: the pictures are laid out at it and scaled down.
const FRONT_W: f32 = 880.0;
/// The column's title, a cell's name row, and the gap under a cell.
const HEAD_H: f32 = 22.0;
const NAME_H: f32 = 16.0;
const CELL_GAP: f32 = 8.0;
/// The part of a plate's title row that is the module's handle: from its left end to its
/// switches at the right.
const HANDLE_LEFT: f32 = 16.0;
const HANDLE_RIGHT: f32 = 110.0;
const HANDLE_TOP: f32 = 6.0;
const HANDLE_H: f32 = 24.0;
/// A module in the hand: a new one from the column, or one of the rack's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Held {
    New(ModuleKind),
    Module(ModuleRef),
}

/// Where the module in the hand would go if it were let go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    /// Between two modules: its position in the patch.
    At(usize),
    /// On the column.
    Column,
    Nothing,
}

/// The column's state. All of it is the window's: none is saved.
#[derive(Clone, Debug)]
pub(crate) struct Column {
    shown: bool,
    /// It was shown (1) or hidden (-1) since the window was last placed.
    toggled: f32,
    held: Option<Held>,
    /// Where the column was drawn (the window's coordinates).
    rect: Rect,
    /// The rack's view in the window, and the rack's layer to the window.
    view: Rect,
    to_window: TSTransform,
    /// The rack the pictures are drawn from, made when the column is first shown.
    pictures: Option<Box<MasterRack>>,
    /// The fronts' heights as the pictures last drew them.
    heights: HashMap<ModuleKind, f32>,
    /// The pictures as last drawn, and the look of the last frame.
    drawn: HashMap<ModuleKind, Drawn>,
    look: Option<Look>,
}

impl Default for Column {
    fn default() -> Self {
        Self {
            shown: false,
            toggled: 0.0,
            held: None,
            rect: Rect::NOTHING,
            view: Rect::NOTHING,
            to_window: TSTransform::IDENTITY,
            pictures: None,
            heights: HashMap::new(),
            drawn: HashMap::new(),
            look: None,
        }
    }
}

impl Column {
    pub(super) fn shown(&self) -> bool {
        self.shown
    }

    /// Shows or hides the column.
    pub(super) fn show(&mut self, shown: bool) {
        if shown != self.shown {
            self.shown = shown;
            self.toggled = if shown { 1.0 } else { -1.0 };
            self.rect = Rect::NOTHING;
            self.drawn.clear();
        }
    }

    /// What it adds to the window's width now.
    pub(super) fn width(&self) -> f32 {
        if self.shown { COLUMN_W } else { 0.0 }
    }

    /// How far the window's center moves now so that its right edge stays where it is:
    /// nothing unless the column was just shown or hidden, which changes the width by `grown`.
    pub(super) fn take_shift(&mut self, grown: f32) -> f32 {
        -std::mem::take(&mut self.toggled) * grown / 2.0
    }

    /// Whether a module is in the hand.
    pub(super) fn holds(&self) -> bool {
        self.held.is_some()
    }

    /// Lets the module in the hand go where it was.
    pub(super) fn let_go(&mut self) {
        self.held = None;
    }

    /// Notes where the rack is drawn: `ui` is its layer's.
    pub(super) fn see(&mut self, ui: &Ui) {
        self.to_window = ui
            .ctx()
            .layer_transform_to_global(ui.layer_id())
            .unwrap_or(TSTransform::IDENTITY);
        self.view = self.to_window * ui.clip_rect();
    }
}

/// `kind`'s part of `bank` back to its default settings.
fn reset_settings(bank: &mut MasterRackSettings, kind: ModuleKind) {
    let d = MasterRackSettings::default();
    match kind {
        ModuleKind::Lfo => bank.lfo = d.lfo,
        // SUB CLEAN is the EQ's (task-235)
        ModuleKind::Eq => {
            bank.sub_clean = d.sub_clean;
            bank.eq = d.eq;
        }
        ModuleKind::Stereo => bank.stereo = d.stereo,
        ModuleKind::Vinyl => bank.vinyl = d.vinyl,
        ModuleKind::Bitcrush => bank.bitcrush = d.bitcrush,
        ModuleKind::Rotary => bank.rotary = d.rotary,
        ModuleKind::Saturation => bank.saturation = d.saturation,
        ModuleKind::Compressor => bank.compressor = d.compressor,
        ModuleKind::ClassComp => bank.classcomp = d.classcomp,
        ModuleKind::Limiter => bank.limiter = d.limiter,
        ModuleKind::Mixer => bank.mixer = d.mixer,
        ModuleKind::Splitter
        | ModuleKind::MasterIn
        | ModuleKind::Machine
        | ModuleKind::MasterOut
        | ModuleKind::Ext => {}
    }
}

/// The column and the hand seen from the app (tests of the app's paths).
#[cfg(test)]
impl MasterRack {
    /// Whether the module column is shown.
    pub(crate) fn column_shown(&self) -> bool {
        self.column.shown
    }

    /// Shows or hides the module column, as its switch does.
    pub(crate) fn show_column(&mut self, shown: bool) {
        self.column.show(shown);
    }

    /// Takes `m` in the hand, as a drag by its title does, and a CV cable end too.
    pub(crate) fn take_in_hand(&mut self, m: ModuleRef) {
        self.column.held = Some(Held::Module(m));
        let jack = super::patch::Jack::In(orb_engine::master_rack::params::ParamRef::first(
            orb_engine::master_rack::params::ParamId::from_key("eq.output_db").unwrap(),
        ));
        self.cv.grab = Some(super::patch::grab(&self.settings, jack));
    }

    /// Where on the screen `m`'s title handle (on the front) or its arrow (on the back, `up`
    /// or down) was last drawn.
    pub(crate) fn module_widget(ctx: &egui::Context, m: ModuleRef, arrow: Option<bool>) -> Pos2 {
        let id = match arrow {
            Some(up) => super::arrows::arrow_id(m, up),
            None => Id::unique(("master_rack_module", m)),
        };
        let r = ctx.read_response(id).expect("the widget is drawn");
        let c = r.rect.center();
        ctx.layer_transform_to_global(r.layer_id)
            .map_or(c, |t| t * c)
    }

    /// Whether a module or a cable end (CV or audio) is in the hand.
    pub(crate) fn holding(&self) -> bool {
        self.column.held.is_some() || self.cv.grab.is_some()
    }
}

/// The editing of the rack's modules. Each returns whether the rack changed (the app then sends
/// it to the player); what could not be done is said in `notice`.
impl MasterRack {
    /// The name of `m` in a message.
    fn name_of(&self, m: ModuleRef) -> String {
        name_in(&self.settings.patch, &self.modules, m)
    }

    /// Inserts a new copy of `kind` with its default settings at `pos` from the top.
    pub(super) fn insert_module(&mut self, kind: ModuleKind, pos: usize) -> bool {
        let done = self.settings.insert(kind, pos);
        if let Ok(r) = done {
            let inst = usize::from(r.module.inst);
            reset_settings(&mut self.settings.banks[inst], kind);
            self.cv.forget(r.module);
            if kind == ModuleKind::Eq {
                self.eq_band[inst] = 1;
            }
        }
        self.routed(done)
    }

    /// Moves `m` to `pos` from the top.
    pub(super) fn move_module(&mut self, m: ModuleRef, pos: usize) -> bool {
        // dropped where it was, it keeps its cables, also those patched by hand
        if self.settings.patch.position(m) == Some(pos) {
            return false;
        }
        let before = self.settings.patch;
        let done = self.settings.move_to(m, pos);
        let changed = self.routed(done);
        self.say_lost(&before, m);
        changed
    }

    /// Adds to the notice what `m`, which left its place in the rack `before`, leaves without a
    /// cable or silent: its other cables are not healed, and a KEY IN is cabled by hand only.
    fn say_lost(&mut self, before: &RackPatch, m: ModuleRef) {
        let now = &self.settings.patch;
        let mut lost: Vec<String> = before
            .cables()
            .filter(|&(_, to)| to.module != m && now.source(to).is_none())
            .map(|(_, to)| match to.module.kind {
                ModuleKind::Mixer | ModuleKind::ClassComp => {
                    format!("{} {}", self.name_of(to.module), port_label(to, false))
                }
                _ => self.name_of(to.module),
            })
            .map(|name| format!("{name} has no cable now"))
            .collect();
        for k in 0..MACHINES {
            if is_heard(before, k) && !is_heard(now, k) {
                let name = self.name_of(ModuleRef::machine(k));
                lost.push(format!("{name} is not heard now"));
            }
        }
        if !lost.is_empty() {
            let first = self.notice.take().map(|n| n + "; ").unwrap_or_default();
            self.notice = Some(first + &lost.join("; "));
        }
    }

    /// Moves `m` to `pos` from the top and leaves every cable where it is (the arrows on the
    /// back).
    pub(super) fn reorder_module(&mut self, m: ModuleRef, pos: usize) -> bool {
        if self.settings.patch.position(m) == Some(pos) {
            return false;
        }
        match self.settings.reorder(m, pos) {
            Ok(()) => {
                self.selected_preset = CUSTOM;
                true
            }
            Err(e) => {
                self.notice = Some(format!("{}: {e}", self.name_of(m)));
                false
            }
        }
    }

    /// Takes `m` out of the rack, with its CV cables and their trims.
    pub(super) fn remove_module(&mut self, m: ModuleRef) -> bool {
        let before = self.settings.patch;
        match self.settings.remove(m) {
            Ok(()) => {
                self.say_lost(&before, m);
                self.cv.forget(m);
                self.cv.chosen.retain(&self.settings);
                self.selected_preset = CUSTOM;
                true
            }
            Err(e) => {
                self.notice = Some(format!("{}: {e}", self.name_of(m)));
                false
            }
        }
    }

    fn routed(&mut self, done: Result<Routed, PatchError>) -> bool {
        // the colors of the cables the auto-route replaced are gone
        self.cv.chosen.retain(&self.settings);
        match done {
            Ok(r) => {
                self.selected_preset = CUSTOM;
                if r.no_output {
                    let name = self.name_of(r.module);
                    self.notice = Some(format!(
                        "{name}: not connected, the cables of the module above it (one leads to a \
                         KEY IN) leave no output free"
                    ));
                    return true;
                }
                let free = match (r.skipped_in, r.skipped_out, r.skipped_key) {
                    (false, false, false) => return true,
                    (true, false, false) => "its input is",
                    (false, true, false) => "its output is",
                    (true, true, false) => "its input and its output are",
                    (false, false, true) => "its KEY IN is",
                    (true, false, true) => "its input and its KEY IN are",
                    (false, true, true) => "its KEY IN and its output are",
                    (true, true, true) => "its inputs and its output are",
                };
                let name = self.name_of(r.module);
                self.notice = Some(format!(
                    "{name}: {free} not connected, the cable would close a loop"
                ));
                true
            }
            Err(e) => {
                self.notice = Some(format!("Master Rack: {e}"));
                false
            }
        }
    }

    /// Where `held` would go if it were let go at `at` (the window's coordinates).
    fn target(&self, held: Held, at: Pos2) -> Target {
        let c = &self.column;
        if c.shown && c.rect.contains(at) {
            return Target::Column;
        }
        if !c.view.contains(at) {
            return Target::Nothing;
        }
        let y = (c.to_window.inverse() * at).y;
        let above = self.others(held).filter(|(_, r)| r.center().y < y).count();
        Target::At(above)
    }

    /// The drawn plates of the modules but the one in the hand, top to bottom.
    fn others(&self, held: Held) -> impl Iterator<Item = (ModuleRef, Rect)> + '_ {
        self.plates.iter().filter_map(move |&(p, r)| {
            let m = p.module()?;
            (held != Held::Module(m)).then_some((m, r))
        })
    }

    /// The line where a module dropped at `pos` goes: its ends, in the window's coordinates.
    fn drop_line(&self, held: Held, pos: usize) -> Option<[Pos2; 2]> {
        let under = match self.others(held).nth(pos) {
            Some((_, r)) => r,
            None => self.plates.iter().find(|(p, _)| *p == Plate::MasterOut)?.1,
        };
        let y = under.top() - PLATE_GAP / 2.0;
        let t = self.column.to_window;
        Some([t * pos2(under.left(), y), t * pos2(under.right(), y)])
    }

    /// The cable that the module in the hand opens if it is let go now (the back highlights
    /// it).
    pub(super) fn opening_cable(&self, ctx: &egui::Context) -> Option<(PortRef, PortRef)> {
        let held = self.column.held?;
        let (down, at) = ctx.input(|i| (i.pointer.primary_down(), i.pointer.latest_pos()));
        let Target::At(pos) = self.target(held, at.filter(|_| down)?) else {
            return None;
        };
        preview(&self.settings.patch, held, pos)?.1.opened
    }
}

/// Whether machine `k` arrives at MASTER OUT: by its own cable, or in the mix.
fn is_heard(patch: &RackPatch, k: usize) -> bool {
    if patch.routes()[k] == Route::Direct {
        return patch.is_heard(ModuleRef::machine(k));
    }
    let mix = patch.target(ModuleRef::MASTER_IN.output(0));
    mix.is_some_and(|to| !to.is_key() && patch.is_heard(to.module))
}

/// What letting `held` go at `pos` does: the engine's own operation on a copy of `patch`, so
/// what the line, its text and the back's highlight say is what the drop does. None where the
/// drop changes nothing.
fn preview(patch: &RackPatch, held: Held, pos: usize) -> Option<(RackPatch, Routed)> {
    let mut after = *patch;
    let done = match held {
        Held::New(kind) => after.insert(kind, pos),
        Held::Module(m) if after.position(m) == Some(pos) => return None,
        Held::Module(m) => after.move_to(m, pos),
    };
    done.ok().map(|r| (after, r))
}

/// Where `m` is in the chain of `patch`, by its cables: `ORB-EQ1 > new > STEREO`.
fn chain_text(patch: &RackPatch, modules: &RackModules, m: ModuleRef, word: &str) -> String {
    if patch.inputs(m) + patch.outputs(m) == 0 {
        return "no audio cable".to_string();
    }
    let end = |p: Option<PortRef>, output| match p {
        // the main port goes without its name
        Some(p) if p.port == 0 => name_in(patch, modules, p.module),
        Some(p) => {
            let name = name_in(patch, modules, p.module);
            format!("{name} {}", port_label(p, output))
        }
        None => "(no cable)".to_string(),
    };
    let from = end(patch.source(m.input(0)), true);
    let to = end(patch.target(m.output(0)), false);
    format!("{from} > {word} > {to}")
}

/// The handle of module `m`, whose front was drawn in `r`: its title row, dragged to move the
/// module; a right click offers Remove. Comes after the front, over its title. Returns whether
/// Remove was chosen.
pub(super) fn handle(ui: &mut Ui, rack: &mut MasterRack, m: ModuleRef, r: Rect) -> bool {
    let bar = Rect::from_min_max(
        r.min + vec2(HANDLE_LEFT, HANDLE_TOP),
        pos2(r.right() - HANDLE_RIGHT, r.top() + HANDLE_TOP + HANDLE_H),
    );
    let id = Id::unique(("master_rack_module", m));
    let resp = ui.interact(bar, id, Sense::click_and_drag());
    if resp.drag_started_by(PointerButton::Primary) && rack.column.held.is_none() {
        rack.column.held = Some(Held::Module(m));
    }
    if rack.column.held == Some(Held::Module(m)) {
        ui.painter()
            .rect_filled(r, 3.0, Color32::from_black_alpha(150));
    }
    let mut remove = false;
    resp.context_menu(|ui| {
        if ui.button("Remove").clicked() {
            remove = true;
            ui.close();
        }
    });
    if rack.column.held.is_none() {
        resp.on_hover_cursor(CursorIcon::Grab).on_hover_text(
            "Drag: move the module, or take it out to the module column.\nRight click: Remove.",
        );
    }
    remove
}

/// Why a module of `kind` cannot be inserted.
fn limit(rack: &MasterRack, kind: ModuleKind) -> Option<String> {
    let patch = &rack.settings.patch;
    if patch.count(kind) >= MAX_COPIES {
        Some(format!("The {MAX_COPIES} copies are in the rack"))
    } else if patch.len() >= MAX_MODULES {
        Some(format!("The rack is full ({MAX_MODULES} modules)"))
    } else {
        None
    }
}

/// The layer of the pictures: a sublayer of the window's, scaled down.
pub(super) fn picture_layer(window: LayerId) -> LayerId {
    LayerId::new(window.order, Id::unique("master_rack_pictures"))
}

/// The id of `kind`'s cell.
fn cell_id(kind: ModuleKind) -> Id {
    Id::unique(("master_rack_module_cell", kind))
}

/// Draws the column in `r`, at the left of the rack.
pub(super) fn column_ui(ui: &mut Ui, rack: &mut MasterRack, r: Rect) {
    rack.column.rect = r;
    let p = ui.painter();
    p.rect_filled(r, 3.0, BG);
    let taking = matches!(rack.column.held, Some(Held::Module(_)));
    let hot = taking && ui.input(|i| i.pointer.latest_pos().is_some_and(|p| r.contains(p)));
    let edge = if hot { AMBER } else { PLATE_EDGE };
    p.rect_stroke(r, 3.0, Stroke::new(1.0, edge), StrokeKind::Inside);
    let font = FontId::proportional(11.0);
    let title = if taking {
        "DROP HERE TO REMOVE"
    } else {
        "MODULES"
    };
    let row = r.top() + HEAD_H / 2.0 + 1.0;
    let at = pos2(r.left() + 8.0, row);
    p.text(at, Align2::LEFT_CENTER, title, font.clone(), AMBER);
    let n = format!("{} / {MAX_MODULES}", rack.settings.patch.len());
    let at = pos2(r.right() - 8.0, row);
    p.text(at, Align2::RIGHT_CENTER, n, font, LABEL);

    let mut pictures = rack.column.pictures.take().unwrap_or_default();
    pictures.texture = rack.texture;
    // the units read them to draw; `rack_ui` sets the rack's own after this
    ui.data_mut(|d| d.insert_temp(texture_id(), rack.texture));
    live::publish(ui, &pictures);
    let inner = Rect::from_min_max(r.min + vec2(6.0, HEAD_H), r.max - vec2(2.0, 4.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
        egui::ScrollArea::vertical()
            .id_salt("master_rack_column")
            .auto_shrink([false, false])
            .show(ui, |ui| cells(ui, rack, &mut pictures));
    });
    rack.column.pictures = Some(pictures);
}

fn cells(ui: &mut Ui, rack: &mut MasterRack, pictures: &mut MasterRack) {
    ui.spacing_mut().item_spacing.y = 0.0;
    let w = ui.available_width() - 4.0;
    let scale = w / FRONT_W;
    let ctx = ui.ctx().clone();
    let layer = picture_layer(ui.layer_id());
    ctx.set_sublayer(ui.layer_id(), layer);
    let origin = egui::emath::GuiRounding::round_to_pixels(ui.cursor().min, ui.pixels_per_point());
    let to_window = TSTransform::new(origin.to_vec2(), scale);
    ctx.set_transform_layer(layer, to_window);
    let to_layer = to_window.inverse();
    let clip = to_layer * ui.clip_rect();
    let look = Look::now(&ctx, rack.texture, scale);
    if look.atlas_reset_since(rack.column.look.as_ref()) {
        rack.column.drawn.clear();
    }
    let settled = crate::app::parts_settled(&ctx);
    let pass = ctx.cumulative_pass_nr();
    let start = ui.cursor().min;
    for (nth, kind) in ModuleKind::MOVABLE.into_iter().enumerate() {
        let guess = Plate::Module(ModuleRef::new(kind, 0)).default_height() - PLATE_GAP;
        let h = rack.column.heights.get(&kind).copied().unwrap_or(guess);
        let size = vec2(w, NAME_H + h * scale + CELL_GAP);
        let (cell, _) = ui.allocate_exact_size(size, Sense::hover());
        if !ui.is_rect_visible(cell) {
            continue;
        }
        let full = limit(rack, kind);
        let name_color = if full.is_some() { LABEL } else { CREAM };
        let font = FontId::proportional(10.0);
        let p = ui.painter();
        let mid = NAME_H / 2.0;
        let at = cell.min + vec2(2.0, mid);
        p.text(at, Align2::LEFT_CENTER, kind_name(kind), font, name_color);
        let n = format!("{} / {MAX_COPIES}", rack.settings.patch.count(kind));
        let at = pos2(cell.right() - 2.0, cell.top() + mid);
        let font = FontId::proportional(9.0);
        p.text(at, Align2::RIGHT_CENTER, n, font, LABEL);

        // the front, small; disabled, so nothing in it can be turned
        // its place in the layer does not depend on the scrolling: the layer moves
        let min = ((cell.min - start + vec2(0.0, NAME_H)) / scale).to_pos2();
        let room = Rect::from_min_size(min, vec2(FRONT_W, f32::INFINITY));
        let kept = rack.column.drawn.get(&kind).filter(|d| {
            settled && pass < d.until && d.look.same(&look) && (d.min - min).length() < 0.01
        });
        let drawn = match kept {
            Some(d) => {
                ctx.graphics_mut(|g| paint(g.entry(layer), &d.shapes, clip));
                d.height
            }
            None => {
                let first = ctx.graphics_mut(|g| g.entry(layer).next_idx());
                let mut pic = ui.new_child(
                    egui::UiBuilder::new()
                        // not from how many pictures are drawn in this frame: the screws'
                        // angles come from their ids
                        .scope_id(Id::unique(("master_rack_picture", kind)))
                        .layer_id(layer)
                        .max_rect(room),
                );
                // the whole of it, to keep; the view clips it below
                pic.set_clip_rect(Rect::EVERYTHING);
                pic.spacing_mut().item_spacing.y = 0.0;
                // at full strength: it is a picture, not a control that is off
                pic.visuals_mut().disabled_alpha = 1.0;
                pic.disable();
                module_front(&mut pic, pictures, ModuleRef::new(kind, 0));
                let height = pic.cursor().top() - min.y - PLATE_GAP;
                zoom::sharp_text_from(&ctx, layer, first, scale);
                let shapes = ctx.graphics_mut(|g| take_from(g.entry(layer), first, clip));
                let d = Drawn {
                    look,
                    min,
                    height,
                    shapes,
                    until: pass + PICTURE_FRAMES + nth as u64,
                };
                rack.column.drawn.insert(kind, d);
                height
            }
        };
        if (drawn - h).abs() > 0.5 {
            ctx.request_repaint();
        }
        rack.column.heights.insert(kind, drawn);
        let picture = Rect::from_min_size(min, vec2(FRONT_W, drawn));

        // the cell's handle is in the pictures' layer, over the picture
        let mut top = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(("cell", kind))
                .layer_id(layer)
                .max_rect(room),
        );
        top.set_clip_rect(clip);
        if full.is_some() {
            let shade = Color32::from_black_alpha(170);
            top.painter().rect_filled(picture, 3.0, shade);
        }
        let sense = if full.is_some() {
            Sense::hover()
        } else {
            Sense::drag()
        };
        let area = Rect::from_min_max(to_layer * cell.min, picture.max);
        let resp = top.interact(area, cell_id(kind), sense);
        if full.is_none()
            && resp.drag_started_by(PointerButton::Primary)
            && rack.column.held.is_none()
        {
            rack.column.held = Some(Held::New(kind));
        }
        if rack.column.held.is_some() {
            continue;
        }
        match full {
            Some(why) => resp.on_hover_text(why),
            None => {
                if resp.hovered() {
                    // the stroke is in the layer's units: one point in the window
                    let s = Stroke::new(1.0 / scale, AMBER);
                    let p = top.painter();
                    p.rect_stroke(picture, 3.0, s, StrokeKind::Inside);
                }
                resp.on_hover_cursor(CursorIcon::Grab)
                    .on_hover_text("Drag into the rack")
            }
        };
    }
    rack.column.look = Some(look);
}

/// For how many frames a picture is painted again from its shapes before its front is drawn
/// anew: well under `app::PART_TEXTURE_FRAMES`, so its textures are never dropped. Each kind
/// has some more, so they do not all come in the same frame.
const PICTURE_FRAMES: u64 = 30;

/// What the pictures depend on but their settings, which are the default ones.
#[derive(Clone, Copy, Debug)]
struct Look {
    texture: RackTexture,
    skin: (UiVariant, art::GrainTransform, DeskTexture),
    /// The physical pixels per point, and the pictures' scale.
    density: [f32; 2],
    /// How full the glyph atlas is.
    atlas: f32,
}

impl Look {
    fn now(ctx: &egui::Context, texture: RackTexture, scale: f32) -> Self {
        Self {
            texture,
            skin: (art::ui_variant(), art::grain(), art::desk_texture()),
            density: [ctx.pixels_per_point(), scale],
            atlas: ctx.fonts(|f| f.font_atlas_fill_ratio()),
        }
    }

    fn same(&self, o: &Self) -> bool {
        (self.texture, self.skin, self.density) == (o.texture, o.skin, o.density)
    }

    /// Whether egui emptied its glyph atlas since `before`: the glyphs of the texts kept are
    /// then elsewhere in it. (It fills up otherwise; when it grows it is emptier too, and the
    /// pictures are drawn anew for nothing.)
    fn atlas_reset_since(&self, before: Option<&Self>) -> bool {
        before.is_some_and(|b| self.atlas < b.atlas)
    }
}

/// A picture as it was last drawn. Drawing the 13 fronts in every frame doubled the time the
/// window takes to draw (task-207, review 1; the test `column_cost` measures it).
#[derive(Clone, Debug)]
struct Drawn {
    look: Look,
    /// Its place in the pictures' layer, and its height.
    min: Pos2,
    height: f32,
    /// Its shapes, with the text sharp, not clipped by the column's view.
    shapes: Vec<ClippedShape>,
    /// The pass it is drawn anew in.
    until: u64,
}

/// Paints `shapes` again, clipped to `clip`.
fn paint(list: &mut PaintList, shapes: &[ClippedShape], clip: Rect) {
    for s in shapes {
        let i = list.add(clip, Shape::Noop);
        list.mutate_shape(i, |c| {
            *c = s.clone();
            c.clip_rect = s.clip_rect.intersect(clip);
        });
    }
}

/// The shapes of `list` from `first` on, which stay in it clipped to `clip`.
fn take_from(list: &mut PaintList, first: ShapeIdx, clip: Rect) -> Vec<ClippedShape> {
    let shapes: Vec<_> = list.all_entries().skip(first.0).cloned().collect();
    for i in first.0..first.0 + shapes.len() {
        list.mutate_shape(ShapeIdx(i), |c| c.clip_rect = c.clip_rect.intersect(clip));
    }
    shapes
}

/// The module in the hand: its card at the pointer and the line where it goes, and the drop
/// when the button is let go. Escape lets it go where it was (when the rack is on top). Returns
/// whether the rack changed.
pub(super) fn hand_ui(ui: &mut Ui, rack: &mut MasterRack) -> bool {
    let Some(held) = rack.column.held else {
        return false;
    };
    let ctx = ui.ctx().clone();
    ctx.request_repaint();
    if crate::escape::take(&ctx, super::window_id()) {
        rack.column.let_go();
        return false;
    }
    let at = ctx.input(|i| i.pointer.latest_pos());
    let target = at.map_or(Target::Nothing, |p| rack.target(held, p));
    if ctx.input(|i| i.pointer.primary_down()) {
        ctx.set_cursor_icon(CursorIcon::Grabbing);
        if let Some(at) = at {
            hand_art(&ctx, rack, held, target, at);
        }
        return false;
    }
    rack.column.let_go();
    match (held, target) {
        (Held::New(kind), Target::At(pos)) => rack.insert_module(kind, pos),
        (Held::Module(m), Target::At(pos)) => rack.move_module(m, pos),
        (Held::Module(m), Target::Column) => rack.remove_module(m),
        (Held::New(_), Target::Column) | (_, Target::Nothing) => false,
    }
}

fn hand_art(ctx: &egui::Context, rack: &MasterRack, held: Held, target: Target, at: Pos2) {
    let id = Id::unique("master_rack_hand");
    let p = ctx.layer_painter(LayerId::new(Order::Tooltip, id));
    let drop = match target {
        Target::At(pos) => preview(&rack.settings.patch, held, pos).map(|d| (pos, d)),
        _ => None,
    };
    if let Some((pos, _)) = drop
        && let Some([a, b]) = rack.drop_line(held, pos)
    {
        drop_line_art(&p.with_clip_rect(rack.column.view), a, b);
    }
    let chain = drop.map(|(_, (after, r))| {
        let word = if matches!(held, Held::New(_)) {
            "new"
        } else {
            "here"
        };
        chain_text(&after, rack.third_party(), r.module, word)
    });
    let name = match held {
        Held::New(kind) => kind_name(kind).to_string(),
        Held::Module(m) => name_in(&rack.settings.patch, rack.third_party(), m),
    };
    let text = match target {
        Target::Column if matches!(held, Held::Module(_)) => format!("{name}  (remove)"),
        _ => name,
    };
    let font = FontId::proportional(12.0);
    let galley = p.layout_no_wrap(text, font.clone(), AMBER);
    let chain = chain.map(|c| p.layout_no_wrap(c, font, CREAM));
    let mut size = galley.size();
    if let Some(c) = &chain {
        size = vec2(size.x.max(c.size().x), size.y + c.size().y);
    }
    let card = Rect::from_min_size(at + vec2(12.0, 8.0), size + vec2(20.0, 10.0));
    p.rect_filled(card, 3.0, PLATE);
    p.rect_stroke(card, 3.0, Stroke::new(1.0, AMBER), StrokeKind::Inside);
    let min = card.min + vec2(10.0, 5.0);
    let under = min + vec2(0.0, galley.size().y);
    p.galley(min, galley, AMBER);
    if let Some(c) = chain {
        p.galley(under, c, CREAM);
    }
}

/// The line where the module goes: amber in a dark edge, with a mark at each end, to be seen
/// on every skin.
fn drop_line_art(p: &egui::Painter, a: Pos2, b: Pos2) {
    let dark = Color32::from_black_alpha(230);
    p.line_segment([a, b], Stroke::new(9.0, dark));
    p.line_segment([a, b], Stroke::new(5.0, AMBER));
    p.line_segment([a, b], Stroke::new(1.0, CREAM));
    for (end, way) in [(a, 1.0), (b, -1.0)] {
        p.add(Shape::convex_polygon(
            vec![
                end + vec2(0.0, -9.0),
                end + vec2(12.0 * way, 0.0),
                end + vec2(0.0, 9.0),
            ],
            AMBER,
            Stroke::new(1.5, dark),
        ));
    }
}

#[cfg(test)]
mod tests;
