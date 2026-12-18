---
id: TASK-223
title: 'Tracker UI: a ZOOM control with the Master Rack''s range'
status: Done
assignee:
  - '@agent-complex'
created_date: '2026-12-17T23:53:06Z'
updated_date: '2026-12-19T00:05:51Z'
labels:
  - ui
milestone: m-5
dependencies:
  - TASK-233
references:
  - crates/orb-ui/src/tracker.rs
  - crates/orb-ui/src/masterrack.rs
  - crates/orb-ui/src/zoom.rs
priority: medium
type: feature
ordinal: 233000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why

The user (2026-12-17) wants a ZOOM control in the tracker window (ORB-TKR), mainly so its text is larger and easier to read, with the same scale range as the Master Rack.

## Context

- The tracker is `crates/orb-ui/src/tracker.rs`: its own window (`egui::Window::new("ORB-TKR")`, about line 810) with the wood cheeks.
- Its sizes are constants: `ROW_H` 16, `GROUP_H` 18, `HEAD_H` 104, `ROWNUM_W` 62, `COLLAPSED_W` 14, `DRUM_W` 22, `GROUP_GAP` 6, `FONT` 12 (monospace), `TRANSPORT_SCALE`, plus the proportional and monospace fonts of 9.5 to 14 points in its header.
- The column width comes from the measured "0" of the font (about line 1358).
- The Master Rack's zoom (task-209, crates/orb-ui/src/masterrack.rs about lines 1661-1680) has:
  - `ZOOM_MIN` 0.75, `ZOOM_MAX` 1.5 and `ZOOM_STEP` 0.25;
  - `zoom_step` and `clamp_zoom`;
  - a `- 1.00x +` control in its top bar;
  - the setting `rack_zoom` in ui.toml.
- The rack is zoomed as a scaled layer whose text is laid out again at screen size (`masterrack/zoom.rs` sharp_text, `app::layer_pixels_per_point`), so text stays sharp. The tracker can do the same, or lay itself out at the zoomed sizes directly (multiply its constants and fonts by the zoom). Choose and say why in the notes. Text must be sharp at every step.
- The zoom is a visual preference. Under the user's task-215 rule, visual preferences are the one thing ui.toml restores, so the tracker's zoom is stored as `tracker_zoom`.

## Scope

- A `- 1.00x +` ZOOM control in the tracker's window, styled like the rack's, from 0.75x to 1.5x in steps of 0.25.
  - Share the range and the step code with the rack: move `ZOOM_MIN`, `ZOOM_MAX`, `ZOOM_STEP`, `zoom_step` and `clamp_zoom` to one place both use.
  - Ctrl + mouse wheel and Ctrl + `+` / `-` / `0` over the tracker may change it as well, if this fits the app's shortcuts (crates/orb-ui/src/shortcuts.rs). Do not take keys the tracker uses for editing.
- Everything in the tracker scales together, so nothing overlaps or is cut off at any zoom:
  - rows, columns, header, fonts, the transport buttons and the cursor;
  - hit testing for clicks and drags;
  - scrolling and follow-play.
- Stored as `tracker_zoom` in ui.toml. A missing or bad value gives 1.0.
- docs: the tracker's section in the docs that describe it, and the ui.toml keys in settings.rs's module comment and docs/building.md if they list them.

## Out of scope

- Zoom for the other editors (TB-303, drum, automation).
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 The tracker window has a - 1.00x + ZOOM control from 0.75x to 1.5x in 0.25 steps; the range and step code are shared with the Master Rack (one definition)
- [x] #2 At every zoom step the tracker's rows, columns, header, fonts, transport and cursor scale together: nothing overlaps or is cut off, and clicks, drags, scrolling and follow-play land on the right row and column (tests at 0.75x, 1x and 1.5x)
- [x] #3 Text is sharp at every zoom step (glyphs at screen size, as task-209 does for the rack; test or measured evidence in notes)
- [x] #4 The zoom is stored as tracker_zoom in ui.toml and restored at start; a missing or bad value gives 1.0 (test)
- [x] #5 Docs describe the control and the ui.toml key
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. Shared zoom module: git mv crates/orb-ui/src/masterrack/zoom.rs to crates/orb-ui/src/zoom.rs (sharp_text, now pub(crate)) and move ZOOM_MIN, ZOOM_MAX, ZOOM_STEP, zoom_step, clamp_zoom (and their unit test) there from masterrack.rs; masterrack.rs only swaps 'mod zoom;' for 'use crate::zoom::{...}' and drops the moved items; settings.rs calls crate::zoom::clamp_zoom.
2. Tracker: Tracker.zoom (default 1.0). Approach: the scaled layer of task-209, not multiplied constants. The position strip and the grid are laid out at their 1x sizes in a sublayer of the window that egui scales by the zoom (graphics, pointer, scrolling and scroll_to_rect alike), the layer starting on a physical pixel; zoom::sharp_text lays the text out again at screen size; the parts (transport buttons, seven-segment cells) follow layer_pixels_per_point. Why: one transform scales rows, columns, head, fonts, transport and cursor together by construction and keeps hit testing exact, where multiplied constants would need every egui widget style, part size and hit-test sum scaled by hand. The layer is used at 1x too (scale 1, no relayout) so widget and scroll ids, and so the scroll offset, stay the same across zoom changes.
3. Toolbar: a ZOOM '- 1.00x +' control (rack's sizes; click on the value: 1x), left at 1x like the rack's top bar; the toolbar becomes horizontal_wrapped so the added control never cuts it off. Ctrl + mouse wheel over the tracker steps the zoom (egui's zoom_delta, unused elsewhere). Ctrl + +/-/0 not taken: egui's zoom_with_keyboard (on, end_pass) zooms the whole app with them, and taking them over the tracker would change that app-wide behavior.
4. The position strip: its right group (transport, Maximize, Full screen) goes to a row of its own, right-aligned, when the room left of it is short (its width remembered from the last frame), so nothing overlaps at 1.5x in the default window.
5. Settings: tracker_zoom in ui.toml (load through clamp_zoom: missing/non-number/nan gives 1.0, out of range clamps as rack_zoom), restored in App::with_settings, saved on change like rack_zoom.
6. Tests at 0.75x, 1x, 1.5x: painted shapes scale about the layer origin, clicks land on row/column/field, wheel scroll and follow-play keep the play row in sight, no strip overlap, text galleys at FONT*zoom; settings round trip and bad values.
7. Docs: README ORB-TKR section, settings.rs module comment (building.md lists no keys). Decide: task for whether the toolbar should zoom as well.

Revised (see notes): the grid's ScrollArea stays in the window's layer at screen size and holds the zoomed grid layer (a ScrollArea inside a transformed sublayer gets no wheel and no floating bars in egui 0.37); the strip is its own zoomed layer; scroll targets go through the layer's transform.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-a2a34d8030596de09 (rebased onto main be7725f).

Research (egui 0.37):
- The rack zooms with a sublayer of the window (set_sublayer + set_transform_layer, TSTransform origin rounded to physical pixels) and zoom::sharp_text; parts follow app::layer_pixels_per_point. egui hit-tests and gives interact_pointer_pos/hover_pos through layer transforms (context.rs 1832, response.rs 632); output shapes are transformed in GraphicLayers::drain (layers.rs 258).
- Failed first design: strip AND grid (with its ScrollArea) inside one zoomed layer. Context::rect_contains_pointer (context.rs 3656) requires layer_id_at(pointer) == the layer, and layer_id_at only knows Areas (memory/mod.rs 1285), so a ScrollArea in a transformed sublayer never sees the wheel and its floating scroll bars (ScrollStyle::floating, dormant opacity 0) never show. Test evidence: the wheel test moved 0 rows.
- Final design: the grid's ScrollArea stays in the window's layer at screen size (content = 1x size times zoom); its content is a zoomed sublayer laid out at 1x that follows the scrolling; scroll_to_rect targets (scroll_to_cursor, follow-play) go through the layer's transform to window coordinates. The strip is a second zoomed layer, its height remembered from the last pass (a change calls request_discard; scroll requests wait while ctx.will_discard()). A zoom change scales the scroll offset (same top row) and re-requests scroll_to_cursor (zooming in keeps the cursor in sight).
- Why a scaled layer and not multiplied constants: one transform scales rows, columns, head, fonts, transport parts and cursor together by construction, and hit testing (row = floor((y - o.y - HEAD_H)/ROW_H), the synth field from cw) stays in 1x units untouched; multiplying would need every constant, the egui widget styles of the strip and the parts' sizes scaled by hand.
- Ctrl + mouse wheel: egui turns Ctrl+wheel into zoom_delta (input_state/mod.rs 465, scroll_zoom_speed 1/200; a 40-point notch is e^0.2); nothing else in orb-ui reads zoom_delta. wheel_zoom gathers ln(delta), a step per 0.15, over the tracker window (layer_id_at == the window's layer). Ctrl + +/-/0 not taken: egui's zoom_with_keyboard is on (memory/mod.rs 336) and runs in end_pass (context.rs 2931) to zoom the whole app; taking those keys over the tracker would change that app-wide behavior.
- The position strip at 1.5x in the default 1120-point window (layer width about 697 points) needs about 730: its right end (transport, Maximize, Full screen) now goes to a line of its own when the room is short (width remembered from the last pass). The toolbar is horizontal_wrapped.
- masterrack.rs changes (only): 'mod zoom;' replaced by 'use crate::zoom::{self, ZOOM_MAX, ZOOM_MIN, clamp_zoom, zoom_step};', the five definitions removed (were lines 1661-1680), the zoom_buttons_step_by_a_quarter test moved to zoom.rs. masterrack/zoom.rs moved (git mv) to src/zoom.rs; sharp_text/sharp_text_from are pub(crate); the galley cache id renamed zoomed_galleys. column.rs unchanged (its super::zoom resolves through the private use).
- Decide: task-233 (whether the toolbar zooms too; recommendation: no, as the rack's top bar).
- PNGs: orb-ui's tests have no offscreen renderer (the only image path is --screenshot through a real window, app.rs 2620), so no tracker images were made.
Tests (cargo test -p orb-ui --lib -- tracker:: zoom::): 21 pass, among them the_strip_and_the_grid_scale_together_at_every_zoom, the_strip_fits_the_default_window_at_every_zoom, clicks_land_on_the_row_column_and_field_at_every_zoom, scrolling_and_follow_play_land_on_the_right_rows_at_every_zoom, a_zoom_change_keeps_the_same_rows_in_sight, ctrl_wheel_steps_the_zoom, the_app_restores_the_tracker_zoom, zoom::tests::zoom_buttons_step_by_a_quarter; cargo test -p orb-ui --test settings: 10 pass (the_tracker_zoom_is_stored_and_a_missing_or_bad_value_is_1).

AC evidence:
#1 tracker.rs zoom_control (1082, called at the toolbar's end 1181): - 1.00x + with ZOOM_MIN/ZOOM_MAX/zoom_step from crate::zoom (zoom.rs 26-46, the one definition; masterrack.rs imports it); zoom::tests::zoom_buttons_step_by_a_quarter (zoom.rs 198) passes.
#2 tests at 0.75x/1x/1.5x pass: the_strip_and_the_grid_scale_together_at_every_zoom (2960: every visible shape of strip and grid, displays, transport parts, rows, head, cursor, text, at its 1x place times the zoom within one physical pixel), the_strip_fits_the_default_window_at_every_zoom (3061: no display under the transport/Maximize/Full screen, all inside the room; the right end on its own line at 1.5x), clicks_land_on_the_row_column_and_field_at_every_zoom (3123: row/column/synth field, a head click pins a narrowed column, the cursor drawn at the clicked cell), scrolling_and_follow_play_land_on_the_right_rows_at_every_zoom (3211: wheel, scroll_to_cursor, follow-play centered within a row), a_zoom_change_keeps_the_same_rows_in_sight (3325). The grid has no drag gesture of its own; the scroll bars are egui's in the window's layer.
#3 the scale test asserts every text's font size on the screen is its 1x size times the zoom (zoom::sharp_text applied to the strip's and the grid's layers; layers start on a physical pixel; parts via layer_pixels_per_point).
#4 settings.rs 182/239/316/408/553, app.rs 372 (restore) and 1521 (save on change); tests/settings.rs the_tracker_zoom_is_stored_and_a_missing_or_bad_value_is_1 (round trip; missing, string, nan, bool, -inf give 1; integer 2 and 9.0 clamp to 1.5, 0.1 to 0.75) and tracker::tests::the_app_restores_the_tracker_zoom pass.
#5 README.md ORB-TKR section (ZOOM bullet), settings.rs module comment (tracker_zoom), tracker.rs module comment; docs/building.md lists no ui.toml keys.
Final checks: cargo test --no-fail-fast exit 0, 74 test programs (66 test binaries + 8 doc-test runs), 980 passed, 0 failed, 11 ignored; cargo clippy --all-targets -- -D warnings exit 0; cargo +nightly fmt --all --check exit 0.

Review round 1 (send back), 2026-12-18. Branch rebased onto main b1cb187 (task-220), replacing the earlier base be7725f.
1. Blocking: the grid's scroll bars were under the rows. egui puts a sublayer directly above its parent (memory/mod.rs 1414-1420) and the ScrollArea paints its floating bars (egui's default ScrollStyle::floating, style.rs 589-591) on the window's layer, over the content (scroll_area.rs 1582-1660), so the zoomed rows covered them at every zoom. Fix (tracker.rs grid): the grid's scroll area uses ScrollStyle::solid() with its sizes times the zoom. The bars get a room of their own, and the content clip, and with it the zoomed layer's clip (the inverse of the content ui's clip), stops before them (scroll_area.rs 897-909). Solid bars are always shown (opacity 1). New test the_scroll_bars_show_above_the_rows_and_take_a_drag passes at 1x and 1.5x: in each bar's room nothing painted after the handle shows, and dragging the vertical handle 100 px scrolls the grid without moving the cursor. Before the fix the paint-order check failed, showing a full-width grid shape over the bar's room. The scale test leaves out the bars (the window's shapes, which egui places with its own rounding).
   Manual check, debug build, --size 1248x1020 --tracker --screenshot on tests/songs/diag/songs/303_two_voices.rbs, ORB_UI_CONFIG a scratch ui.toml with tracker_zoom 1.0 / 1.5: both bars show at the right and the bottom, above the rows, in C:/Users/dnbst/AppData/Local/Temp/claude/s/312240598610/scratchpad/tracker_zoom_1.0.png and tracker_zoom_1.5.png. At that width the toolbar wraps ZOOM to a second line (horizontal_wrapped) at both zooms, and at 1.5x the strip's right end is on its own line.
2. task-233 was decided by the user on 2026-12-18 (option A, the toolbar stays at 1x). It is recorded Done and task-223 now depends on it.
3. The references now name crates/orb-ui/src/zoom.rs instead of masterrack/zoom.rs.
4. Non-blocking: when the strip's right end is drawn inline but comes out wider than the room (the window narrowed, or the first frame), the pass calls request_discard. The next pass puts the right end on its own line, so nothing shows overlapping.

Round 1 checks: cargo test --no-fail-fast exit 0, 74 programs (66 + 8 doc-test runs), 983 passed, 0 failed, 11 ignored; clippy -D warnings exit 0; nightly fmt --check exit 0.

Merged by @supervisor on 2026-12-18 after review (MERGE, round 2). Supervisor checks on 121cf11 (rebased onto def4686): cargo test --no-fail-fast exit 0, 74 programs, 983 passed, 0 failed, 11 ignored; clippy -D warnings clean; nightly fmt clean. UI-only, no engine code: corpus not rerun. Screenshots at 1x and 1.5x checked by the supervisor: scroll bars visible.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
ORB-TKR has a ZOOM control (- 1.00x +, 0.75x to 1.5x in 0.25 steps; Ctrl + mouse wheel over the window too) stored as tracker_zoom in ui.toml (missing or non-number: 1; out of range clamped as rack_zoom). The range and step code moved, with sharp_text, from masterrack/zoom.rs to the shared crates/orb-ui/src/zoom.rs used by the Master Rack and the tracker. The position strip and the grid are each laid out at 1x in a zoomed sublayer (the task-209 way), so rows, columns, head, fonts, transport, cursor, hit testing, scrolling and follow-play scale together and text is re-laid out at screen size. The grid's ScrollArea stays in the window's layer with solid bars sized by the zoom, in their own room beside the rows (review round 1: floating bars were under the zoomed rows). The strip's right end wraps to its own line when the room is short. The toolbar stays at 1x (task-233, decided by the user 2026-12-18). Ctrl + +/-/0 left to egui's app-wide zoom. Screenshots at 1x and 1.5x in the notes. Branch worktree-agent-a2a34d8030596de09, one commit. Tests: cargo test --no-fail-fast 983 pass, 0 fail, 11 ignored (74 programs); clippy and nightly fmt clean.
<!-- SECTION:FINAL_SUMMARY:END -->
