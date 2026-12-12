---
id: TASK-209
title: 'Master Rack UI: the rack is blurred when zoomed'
status: Done
assignee:
  - '@agent-complex'
created_date: '2026-12-12T22:46:47Z'
updated_date: '2026-12-13T18:32:55Z'
labels:
  - ui
milestone: m-5
dependencies: []
references:
  - crates/orb-ui/src/masterrack.rs
  - crates/orb-ui/src/app.rs
priority: medium
type: bug
ordinal: 214500
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why

The user reported (2026-12-12) that zooming the Master Rack (the top bar's ZOOM, `rack_zoom`, 0.75x to 1.5x) makes it slightly blurred: knobs, plates, text and art are not as sharp as at 1x.

## Context (diagnosis by the supervisor, to be confirmed)

- `zoomed_rack_ui` in `crates/orb-ui/src/masterrack.rs` (about line 1700) lays the rack out at its 1x size in a sublayer and lets egui scale that layer by the zoom with `ctx.set_transform_layer(layer, TSTransform::new(.., zoom))`.
- Every part is an `egui::Image` of its SVG rasterized at the displayed size in physical pixels (decision task-040; `crate::app::part_texture`, `flush_part_textures` in `crates/orb-ui/src/app.rs`). In the zoomed layer the rack code computes that size from `ui.pixels_per_point()` without the zoom (e.g. `grain_plate`, `units * ui.pixels_per_point()`), so a texture rasterized for 1x is stretched by the layer transform with `TextureOptions::LINEAR`: blurred at 1.25x and 1.5x, and soft or aliased at 0.75x.
- Text in a transformed layer is tessellated with the font atlas at the window's pixels per point and then scaled, which blurs it the same way.
- At 1x the rack is drawn in place and is sharp.

## Scope

- Make the rack as sharp at every zoom as at 1x: rasterize every rack part (plates, knobs, skins, wood sides, screws, LFO and unit art, the back view and cables) at its displayed size in physical pixels including the zoom, and draw the text sharp at the zoom (for example by drawing at the zoomed size instead of transforming a 1x layer, or by giving the zoomed layer its real pixel density: choose and justify in the notes).
- The pointer, drags (knobs, screws, cables, the EQ graph) and hit areas keep working at every zoom.
- No change at 1x.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Every rack part is rasterized at its displayed physical size including the zoom; a headless test at zoom 0.75, 1.25 and 1.5 checks the texture size requested for a knob, a plate and a wood side equals its on-screen physical size
- [x] #2 Text in the rack is drawn sharp at every zoom (the method and the evidence are in the notes)
- [x] #3 Knob drags, screws, the EQ graph points and CV cable drags still hit their targets at every zoom (existing zoom tests pass, extended where they miss one)
- [x] #4 At 1x nothing changes; docs/master_rack.md section 5 describes how the zoom draws
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
Method: keep the zoomed layer and its transform (pointer, drags, layer_transform_from_global in patch.rs unchanged), and give what is rasterized in it its real density. Rejected: drawing the rack at the zoomed size (every constant and layout of 3500+ lines of rack code times the zoom, plus the hit tests; large and error-prone) and changing the context's pixels_per_point (global, the whole window).
1. app.rs: layer_pixels_per_point(ui) = ui.pixels_per_point() * the scaling of the ui's layer transform (1 without one). paint_part_with and masterrack grain_plate use it: the parts' textures (knob bodies and pointers, wood sides, rack_grain plates front and back) are requested at their on-screen physical size. Same key scheme in PartTextures: old zoom sizes are swept after PART_TEXTURE_FRAMES as a resize's, no new cache.
2. masterrack: the zoomed layer's translation rounded to physical pixels (texels on pixels).
3. Text: after rack_ui, the layer's Text shapes (also nested in Shape::Vec) are laid out again with every size of their LayoutJob times the zoom (fonts at the window's density, so glyphs are rasterized at the zoomed physical size), then the galley scaled by 1/zoom in the layer; the layer transform scales it back, one atlas texel per physical pixel. A relayout that wraps into a different row count keeps the 1x galley.
4. Tests: headless at zoom 0.75/1/1.25/1.5 (and density 1 and 2): texels per physical pixel of the knob body, the grain plate and the wood sides = 1; glyph quads' physical size = their atlas size; knob, screw and EQ-graph handle drags hit at every zoom (cables already tested); zoom change does not leak part textures.
5. docs/master_rack.md section 5: how the zoom draws. cargo test, clippy, nightly fmt.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-a0abd6d801ac05588 (worktree .claude/worktrees/agent-a0abd6d801ac05588, based on main e4fcb4f).

Diagnosis confirmed (egui/epaint 0.37.0):
- zoomed_rack_ui (masterrack.rs ~1703) draws rack_ui in a sublayer with ctx.set_transform_layer(layer, TSTransform::new(rect.min, zoom)); egui transforms the layer's shapes at the end of the pass (GraphicLayers::drain, egui layers.rs ~239-276, ClippedShape::transform) and tessellates them in physical pixels.
- Parts: app.rs paint_part_with computes pixels = art.round_to_pixels(ppp).size() * ppp with ppp = ui.pixels_per_point() (the window's, no zoom); masterrack.rs grain_plate the same (units * ui.pixels_per_point()). The texture is then drawn as a mesh the layer scales by zoom with TextureOptions::LINEAR: 1/zoom texels per physical pixel (stretched at 1.25 and 1.5, minified at 0.75).
- Text: Painter::text / widgets lay galleys out with ctx.fonts_mut at the context's pixels_per_point (egui context.rs 1379); TextShape::transform (epaint text_shape.rs 110-170) only scales the glyph quads' positions, the uv stay those of the atlas glyphs rasterized for 1x: blurred the same way.
- Vector shapes (circles, lines, paths, rects) are transformed before tessellation, so they are already drawn at the physical size (feathered at the zoomed size); not the cause.
- The desk tile (backdrop::tile_shape) is rasterized at a fixed 256 px, one texel per point at any density by design (backdrop.rs paint comment); left as is (not a density-following part, same at 1x on a 2x screen).

Method chosen: keep the zoomed layer (so the pointer, the drags and patch.rs layer_transform_from_global are untouched) and rasterize what lives in it at its real density.
- Parts: new app::layer_pixels_per_point(ui) = ui.pixels_per_point() * ctx.layer_transform_to_global(ui.layer_id()).scaling (1 without a transform, so the main panel and the rack at 1x are unchanged). paint_part_with (knob bodies, pointers, wood sides) and masterrack grain_plate (front and rear plates) use it.
- Text: egui 0.37's Context::fonts_mut lays out only at the context's pixels_per_point, so there is no way to ask for glyphs at ppp*zoom directly. Instead masterrack/zoom.rs sharp_text runs after rack_ui: it copies the layer's Text shapes (also inside Shape::Vec) out of the paint list (ctx.graphics; fonts and graphics share the context lock), lays each LayoutJob out again with font sizes, letter spacing, line heights, wrap width, leading space, expand_bg and underline/strikethrough widths times the zoom (glyphs rasterized at zoom*size*ppp physical pixels, galley positions snapped to the physical grid), scales the galley by 1/zoom (TextShape::transform), keeps pos, and writes it back (PaintList::mutate_shape). The layer transform scales it by zoom: one atlas texel per physical pixel. The galley cache memoizes the zoomed jobs (cheap per frame). A relayout with another row count (a different wrap) keeps the 1x galley. The text stays within a physical pixel or so of its 1x place (unit test zoom::a_relaid_text_keeps_its_place_and_size).
- The layer origin is rounded to physical pixels (GuiRounding::round_to_pixels), so texels land on pixels; pointer mapping moves by < 0.5 px.
- Texture cache: unchanged scheme (key URI, w, h, grain). A zoom change adds the new sizes once (rasterized in flush_part_textures, with the PREVIEW_DENSITY preview when > 8 parts are missing, as after a resize); the old sizes are dropped by the PART_TEXTURE_FRAMES sweep. Test a_zoom_change_leaks_no_part_textures: steady count at 1x, more right after switching to 1.5x, back to its steady count, and after returning to 1x exactly the 1x count again.
- Rejected: drawing at the zoomed size (every constant and hit test of ~3500 lines times the zoom); changing the context's zoom_factor (the whole window).

Evidence before the fix (the new tests run with layer_pixels_per_point forced to the window density and sharp_text disabled):
  knob_909_body zoom 0.75 ppp 1 flipped false: [56.0 56.0] texels drawn over [42.0 42.0] pixels
  zoom 0.75 ppp 1: a glyph of [10.0 8.0] texels drawn over [7.5 6.0] pixels
After: cargo test -p orb-ui --lib -- masterrack: 38 passed, 0 failed (95 s in debug, most of it the leak test's ~730 rack frames).

New tests (crates/orb-ui/src/masterrack.rs tests):
- the_parts_are_rasterized_at_their_size_on_the_screen_at_every_zoom: zoom 0.75/1/1.25/1.5, front and back, ppp 1, plus 1.5x and 0.75x at ppp 2; for the knob body, rack_grain and both wood sides: the texture made (tex_manager meta) equals the size asked (PartTextures key) and uv*texture size equals the drawn rect * ppp within 1 px (the grain only on axes where the plate is smaller than the art).
- the_text_is_drawn_one_texel_per_pixel_at_every_zoom: every glyph quad of the output shapes covers as many physical pixels as its atlas texels (< 0.02), > 500 glyphs, zooms 0.75/1/1.25/1.5 at ppp 1 and 1.25 at ppp 2.
- knobs_screws_and_eq_points_follow_the_pointer_at_every_zoom: at each zoom, EQ band 1's handle dragged (30, 18) on the screen ends within 0.5 point of where it is let go; the header's top-left screw turns; three knob cells (first, middle, last of the layer's drag cells of the knob's size) change the settings. Cables: cables_are_patched_by_dragging (1, 1.5, 0.75) still passes.
- a_zoom_change_leaks_no_part_textures (above).

Checks on the rebased branch (main 223ea5f): cargo test 888 passed, 0 failed, 9 ignored (73 test binaries); cargo clippy --all-targets -- -D warnings clean; cargo +nightly fmt --all --check clean. git diff main --stat: only the task file, crates/orb-ui/src/app.rs, crates/orb-ui/src/masterrack.rs, crates/orb-ui/src/masterrack/zoom.rs, docs/master_rack.md.
Not verified on a real screen (headless only): the evidence is the texel-per-pixel tests above. Remaining softness not in scope: 1-point vector strokes are 1.25 px wide at 1.25x (they are tessellated at the screen size, feathered, not stretched).

Review round 1 (send back): 1. the desk tile (TEXTURE 2) must follow the zoom too, with a Desk test at every zoom, and the exception removed from the docs and notes; 2. the plate check could pass vacuously (skipped axes): count checked axes; 3. the cable drag test must take all ZOOMS (1.25 too); 4. the leak test's ~970 rack frames: test the sweep directly; 5. measure sharp_text's cost per frame at 1.25x in release, reduce it if significant; 6. note that text in a sublayer of the zoom layer is not sharpened; 7. note Edit/Write only and the exact check results after the amend.

Review round 1 fixes:
1. Desk tile: the earlier note that the desk tile (TEXTURE 2) is left as an exception is withdrawn. backdrop::tile_shape now asks for round(TILE * app::layer_scale(ui)) pixels (new helper: the scale of the ui's layer transform, 1 without one), so the tile stays 256 points on screen and is one texel per point times the zoom (unchanged at 1x and in the main window; the tile stays at one texel per point at any density, as before, by backdrop.rs's design). The AC1 test now runs RackTexture::Desk too at every zoom, front and back (plus 1.25x at ppp 2), checking the tile against points. docs/master_rack.md section 5: exception removed.
   Found while testing: egui's Image::paint_at rounds its rectangle to the window's pixels (egui widgets/image.rs 382-389), which in the zoomed layer are not the screen's: a knob_303 art of 44.8 points at 1.5x got a 67x68 texture drawn over 66x66 pixels. paint_part_with now paints with egui::paint_texture_at at art.round_to_pixels(layer ppp), the rectangle the texture was rasterized for (at 1x the same rectangle Image::paint_at used). Every part is now exactly one texel per physical pixel: the test tolerance went from 1 px to 0.05.
2. Plate check: the test counts the checked and skipped sides per part and asserts at least 2 checked. Every run: knob 128 sides front / 260 back, rack_grain or desk tile 24, wood 4, 0 skipped.
3. cables_are_patched_by_dragging runs over ZOOMS (0.75, 1, 1.25, 1.5).
4. The rack-level leak test is replaced by app::part_texture_tests::a_size_no_longer_drawn_is_dropped_by_the_sweep: one part asked at 42 px, then 63 px (a zoom step), then back, in empty frames; the old size is gone after the sweep and only the drawn size stays. The tests also set no_previews (the --screenshot flag) so textures are final in the frame, not refined on a thread (a race that showed as a 32 px preview).
5. sharp_text cost, release, 200 frames of the rack at 1.25x (ignored test masterrack::tests::sharp_text_cost; cargo test --release -p orb-ui --lib -- --ignored --nocapture sharp_text_cost): before, 1.022 ms a frame with sharp_text 0.275 ms of it. Then a cache of the zoomed galleys (zoom.rs Zoomed, egui temp data), keyed by the 1x galley's address (the 1x Arc is held so the address cannot be reused) and the zoom, kept for the texts drawn in the frame: 0.912 to 0.965 ms a frame, sharp_text 0.049 to 0.053 ms (3 runs). The unit test checks that an unchanged text takes the cached galley without a layout.
6. Only the zoom layer's own text is laid out again. Text in a sublayer of the zoom layer would stay 1x; there is none (the rack's tooltips and popups are layers of their own, not zoomed). Written in zoom.rs's module doc and docs/master_rack.md section 5.
7. All source edits were made with Edit/Write (cargo +nightly fmt and the backlog CLI aside). A temporary debug eprintln in paint_part_with, used to find the Image rounding, was removed.

Resumed 2026-12-13 after the supervisor's pause. The first full cargo test of the round failed once: the_parts_are_rasterized... drew no wood ('wood Grain zoom 0.75 ppp 1 flipped false: 0 checked'). Cause: backdrop's every_wood_border_resolves_to_a_16x510_pair sets the global wood border (art::set_wood_border) and left it on its last value, so the rack drew another wood than the names the test read at its start. Fixed: the test looks for every wood's parts (as it does for every desk tile), and the two backdrop tests that change the global wood border and desk texture restore them. cargo test -p orb-ui --lib: 189 passed, 0 failed, 2 ignored (sharp_text_cost and a pre-existing one).

Checks after the round 1 fixes (main still 223ea5f, no rebase needed), each run as its own command: cargo +nightly fmt --all --check clean; cargo clippy --all-targets -- -D warnings clean; cargo test 888 passed, 0 failed, 10 ignored over 73 test binaries (one ignored more than before: the sharp_text_cost measurement). All source edits were made with Edit/Write.

Main moved meanwhile (f3392ac task-203, 0954e35 backlog): rebased onto 0954e35 without conflicts. git diff main --stat lists only the task file, crates/orb-ui/src/app.rs, backdrop.rs, masterrack.rs, masterrack/zoom.rs and docs/master_rack.md. Checks on the rebased branch: cargo +nightly fmt --all --check clean; cargo clippy --all-targets -- -D warnings clean; cargo test 892 passed, 0 failed, 10 ignored over 73 test binaries (the 4 more than before come from main's task-203).

Review round 2 (send back; items 1, 2, 3, 5, 6 confirmed): the tests left the process-wide desk texture and wood border changed when they failed, and the parts test changed the desk texture without restoring it.
Fix: art::LookGuard (cfg(test), art.rs). take() locks a static mutex, so tests that hold a guard never run at the same time, and saves the desk texture and wood border. Its Drop puts both back on any exit, a failed assert included. The masterrack parts test and the two backdrop tests use it; the parts test now sets the Fine desk texture under the guard, and its comment says so.
Optional items:
- Done: the parts test asserts the exact checked and skipped counts per run: knob 128 sides on the front and 260 on the back (64 and 130 knobs), plate (grain or desk tile) 24, wood 4, 0 skipped.
- Not done: sharp_text_cost still uses an inlined copy of zoomed_rack_ui. Timing sharp_text alone inside the real function would need timing hooks in production code, so it stays an ignored measurement test.
Edits made with Edit/Write only.

Checks after round 2 (on main 8e8cbb7), each run as its own command: cargo +nightly fmt --all --check clean; cargo clippy --all-targets -- -D warnings clean; cargo test 892 passed, 0 failed, 10 ignored over 73 test binaries.
<!-- SECTION:NOTES:END -->

## Comments

<!-- COMMENTS:BEGIN -->
author: @supervisor
created: 2026-12-13T18:32:55Z

---

Merged by @supervisor on 2026-12-13 after review rounds 1 (send back: desk texture exception, vacuous plate check, cable test missing 1.25x, slow leak test, sharp_text cost, notes), 2 (global test state restored only on normal exit) and 3 (merge verdict on a0a4dd8). Based on main 8e8cbb7. Supervisor run: cargo test 892 passed, 0 failed (73 binaries); corpus_golden (release) 4 passed; clippy and nightly fmt clean.

---
<!-- COMMENTS:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
The zoomed Master Rack (0.75x to 1.5x) is now as sharp as at 1x. The rack keeps its scaled layer, so the pointer, the drags and patch.rs are unchanged. Everything rasterized in the layer is rasterized at its size on the screen.
- Parts: app::layer_pixels_per_point (the window density times the layer's scale) sizes the SVG part textures: knobs and pointers, wood sides, grain plates front and back. paint_part_with paints them with egui::paint_texture_at on the rectangle they were rasterized for, because egui's Image::paint_at rounds to the window's pixels, which are not the screen's in the zoomed layer. Every part is now exactly one texel per physical pixel.
- Desk tile (TEXTURE 2): one texel per point times the zoom (app::layer_scale), still 256 points on the screen.
- Text: masterrack/zoom.rs sharp_text lays the layer's text out again at zoom times its size and scales it back by 1/zoom, one atlas texel per physical pixel. The zoomed galleys are cached by the 1x galley: sharp_text costs 0.05 ms of a 0.93 ms rack frame at 1.25x in release (0.275 ms before the cache).
- The layer's origin is on a physical pixel. Nothing changes at 1x. The texture cache is unchanged; the old zoom's sizes are dropped by the sweep (tested directly).
- Evidence before the fix: a knob at 0.75x drew 56x56 texels over 42x42 pixels and a glyph 10x8 texels over 7.5x6 pixels.
- Tests: parts (Grain and Desk, front and back, every zoom, density 1 and 2), text texel per pixel, knob/screw/EQ point/cable drags at all four zooms, the sweep, the relayout and its cache. Review round 1 fixes are in the notes.
- docs/master_rack.md section 5 describes how the zoom draws.
Branch worktree-agent-a0abd6d801ac05588, one commit rebased on main 0954e35. cargo test 892 passed, 0 failed, 10 ignored; clippy and nightly fmt clean.
<!-- SECTION:FINAL_SUMMARY:END -->
