//! The browser's wooden sides (task-277), headless.

use eframe::egui::epaint::ClippedShape;
use eframe::egui::{
    Context, Event, Modifiers, PointerButton, Pos2, RawInput, Rect, Shape, TextureId, Vec2,
};

use super::{Browser, Mode};
use crate::art::{self, WoodBorder};
use crate::settings::Settings;
use crate::wood::WOOD_W;

const MODES: [Mode; 4] = [
    Mode::OpenSong,
    Mode::SaveSong,
    Mode::Export,
    Mode::ChooseMod,
];
/// Half the panel with the menu bar above it: the smallest app window.
const SMALLEST: Vec2 = Vec2::new(312.0, 277.0);
const WIDE: Vec2 = Vec2::new(1200.0, 900.0);

/// The textured rectangles drawn.
fn textured(shapes: &[ClippedShape]) -> Vec<(TextureId, Rect)> {
    fn walk(s: &Shape, out: &mut Vec<(TextureId, Rect)>) {
        match s {
            Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            Shape::Rect(r) => {
                if let Some(b) = &r.brush {
                    out.push((b.fill_texture_id, r.rect));
                }
            }
            Shape::Mesh(m) => {
                let pos: Vec<Pos2> = m.vertices.iter().map(|v| v.pos).collect();
                out.push((m.texture_id, Rect::from_points(&pos)));
            }
            _ => {}
        }
    }
    let mut out = vec![];
    for c in shapes {
        walk(&c.shape, &mut out);
    }
    out
}

struct Run {
    ctx: Context,
    size: Vec2,
    time: f64,
    b: Browser,
    s: Settings,
    shapes: Vec<(TextureId, Rect)>,
}

impl Run {
    fn new(mode: Mode, size: Vec2) -> Self {
        let s = Settings::default();
        let mut run = Self {
            ctx: Context::default(),
            size,
            time: 0.0,
            b: Browser::new(mode, &s),
            s,
            shapes: vec![],
        };
        run.frames(4);
        run
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time += 0.016;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let ctx = self.ctx.clone();
        let mut out = self.ctx.run_ui(input, |_| {
            self.b.show(&ctx, &mut self.s);
        });
        out.textures_delta.clear();
        self.shapes = textured(&out.shapes);
    }

    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.frame(vec![]);
        }
    }

    fn hit(&self, name: &str) -> Rect {
        self.b.hit(name).unwrap_or_else(|| panic!("no {name}"))
    }

    /// Whether the part `name` is drawn over `at` (its art may reach a little beyond).
    fn shows(&self, name: &str, at: Rect) -> bool {
        let part = art::part(name).expect("the wood part");
        let ids = crate::app::part_texture_ids(&self.ctx, part.uri);
        self.shapes.iter().any(|(id, rect)| {
            ids.iter().any(|(i, _)| i == id)
                && rect.expand(1.0).contains_rect(at)
                && (rect.center() - at.center()).length() < 1.0
        })
    }
}

#[test]
fn every_mode_has_the_chosen_wood_at_both_sides_and_follows_a_change() {
    let _look = art::LookGuard::take();
    for mode in MODES {
        art::set_wood_border(WoodBorder::Walnut);
        let mut run = Run::new(mode, WIDE);
        for wood in [WoodBorder::Walnut, WoodBorder::Cherry, WoodBorder::Original] {
            art::set_wood_border(wood);
            run.frames(2);
            let (left, right) = art::wood_part_names();
            let dialog = run.hit("dialog");
            let [l, r] = ["wood:left", "wood:right"].map(|n| run.hit(n));
            assert!(run.shows(left, l), "{mode:?} {left} {l}");
            assert!(run.shows(right, r), "{mode:?} {right} {r}");
            for cheek in [l, r] {
                assert_eq!(cheek.width(), WOOD_W, "{mode:?}");
                assert!(dialog.contains_rect(cheek), "{mode:?} {dialog} {cheek}");
            }
            // as tall as the content, which lies between them
            let ok = run.hit("button:accept");
            assert_eq!(l.height(), dialog.height() - 22.0, "{mode:?}");
            assert_eq!(r.y_range(), l.y_range());
            assert!(l.right() < ok.left() && ok.right() < r.left(), "{mode:?}");
        }
    }
}

#[test]
fn the_content_keeps_its_width_and_fits_the_smallest_window() {
    for mode in MODES {
        for size in [SMALLEST, Vec2::new(624.0, 532.0), WIDE] {
            let run = Run::new(mode, size);
            let dialog = run.hit("dialog");
            let [l, r] = ["wood:left", "wood:right"].map(|n| run.hit(n));
            let screen = Rect::from_min_size(Pos2::ZERO, size);
            assert!(screen.contains_rect(dialog), "{mode:?} {size} {dialog}");
            assert!(dialog.contains_rect(l) && dialog.contains_rect(r));
            // the content's width, as it was without the sides
            let width = 640.0_f32.min((size.x - 24.0).max(288.0));
            let sides = super::Sides::beside(width, size.x);
            let between = r.left() - l.right() - 2.0 * sides.gap;
            assert!((between - width).abs() < 0.5, "{mode:?} {size} {between}");
            assert!(l.width() >= 8.0, "{mode:?} {size} {l}");
        }
    }
}

#[test]
fn the_sides_follow_a_resize_and_the_kept_size_does_not_grow() {
    let d = tempfile::tempdir().unwrap();
    let cfg = d.path().join("ui.toml");
    let mut run = Run::new(Mode::OpenSong, WIDE);
    run.s = Settings::load_from(&cfg);
    run.frames(3);
    let before = run.hit("wood:left");
    let from = run.hit("grip").center();
    let to = from + Vec2::new(30.0, 40.0);
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    run.frame(vec![Event::PointerMoved(from)]);
    run.frame(vec![button(from, true)]);
    run.frame(vec![Event::PointerMoved(to)]);
    run.frame(vec![button(to, false)]);
    run.frames(3);
    let after = run.hit("wood:left");
    assert!(after.height() > before.height() + 40.0, "{before} {after}");
    let kept = Settings::load_from(&cfg);
    assert_eq!(kept.browser_width, Some(700.0));
    let dialog = run.hit("dialog");
    // opening it again with the kept size gives the same window and keeps the size
    for _ in 0..3 {
        run.b = Browser::new(Mode::OpenSong, &run.s);
        run.frames(4);
        assert_eq!(run.hit("dialog"), dialog);
        assert_eq!(run.s.browser_width, kept.browser_width);
        assert_eq!(run.s.browser_height, kept.browser_height);
    }
}
