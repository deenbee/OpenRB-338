---
id: TASK-196
title: 'Master Rack UI: CV jacks with trims on the back and drag-and-drop cables'
status: Done
assignee:
  - '@agent-complex'
created_date: '2026-12-08T23:04:09Z'
updated_date: '2026-12-12T02:47:10Z'
labels:
  - ui
milestone: m-8
dependencies:
  - TASK-194
  - TASK-195
references:
  - crates/orb-ui/src/masterrack/back.rs
  - docs/master_rack.md
priority: medium
type: feature
ordinal: 210000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why

The cables are patched on the back of the rack: the user drags a cable from an LFO CV output to the CV input of any control on the back of any unit, and sets the input's gain with a small trim knob next to the jack, the way hardware-style software racks work. This is the core of m-8's interaction.

## Context

- crates/orb-ui/src/masterrack/back.rs draws the rear plates, the audio jacks (`groups`, `jack_pos`) and the fixed audio cables with their sag and swing (`cable`, `cable_swing`, CABLES ANIM).
- The controls per unit and their labels come from the parameter registry (task-193); the cables and trims are `MasterRackSettings::cables` (task-194). Changing a cable or a trim sends the settings to the player like any knob.
- The back plates must follow the TEXTURE switch (OFF, 1, 2) and the zoom like the front.

## Scope

- On each unit's rear plate, a CV INPUT section: one small jack per control of the unit with its label and a small trim knob (-100 to +100 %) beside it, laid out in rows; plates grow taller where needed (the front and the back keep the same heights).
- The LFO unit's rear plate: its CV outputs (per LFO four normal and four inverted, and the 1+2 sum, as task-191 decided), no audio jacks, labeled CV.
- Dragging: press on a free output or input jack and drag; a loose cable follows the pointer with the same sag; valid jacks light up; drop on a valid free jack connects. Dragging a connected cable's end moves it; dropping it on nothing removes it. Right-click on a jack: Disconnect. One cable per jack.
- CV cables get their own colors (cycling per new cable), drawn over the audio cables, with the same swing.
- Hover on a CV jack shows the control it drives and its trim (`CV into EQ band 3 freq, trim +50%`).
- Undo: a cable change is one step of the rack's undo if the rack has one, else none (note which in the task).
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Every unit's rear plate has one CV jack with a label and a trim knob per control of the registry; the LFO plate has its CV outputs and no audio jacks; all follow TEXTURE OFF, 1, 2 and the zoom
- [x] #2 A cable is created by dragging from an output to an input (or back), moved by dragging an end, and removed by dropping it on nothing or with Disconnect; one cable per jack is enforced
- [x] #3 Each change reaches the player at once and the modulation is audible; the trim knob scales it, negative trims invert it
- [x] #4 CV cables have their own colors, sag and swing like the audio cables, and hover shows the target and trim
- [x] #5 docs/master_rack.md describes patching
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. back.rs: map each rear plate to its registry units (plate 2 LFO, 3 input+sub clean+stereo, 4 EQ ... 11 limiter; 0 and 1 none). A CV INPUT strip at the bottom of each plate: cells (jack, label, small trim knob) in rows that wrap with the plate width; the old content (vents, windows, audio jacks, sticker) is drawn in the part above. plate_height_needed(plate, width) = upper minimum + strip.
2. Equal heights: rack_ui gives each front unit the needed height (egui temp data) and unit_with sets its content min height, so the front grows where the back needs it; the back plate is max(front height, needed). Update DEFAULT_HEIGHTS.
3. LFO rear plate: no audio jacks; a CV OUTPUT section with groups LFO 1 OUT 1-4, LFO 1 INV 1-4, LFO 2 OUT, LFO 2 INV, SUM, labeled; its own 19 controls in its CV INPUT strip.
4. Rear plates follow TEXTURE (Off flat, Grain the panel grain darkened, Desk the desk surface darkened); trim knobs use the front's knob art per TEXTURE; zoom comes from the layer transform.
5. Patching logic as pure functions on CvPatch (grab, valid target, drop) with a UI-side trim memory per input (the trim knob belongs to the input; the engine keeps it in the cable) and a color per output slot cycling over a CV palette. egui: jacks sense click_and_drag; drag from a free jack makes a loose cable following the pointer (layer-local) with the same sag; valid free jacks light up; drop on a valid jack plugs; dragging a connected end moves it, dropping it on nothing removes it, on an invalid jack cancels; right-click context menu Disconnect. Hover text: 'CV into EQ band 3 freq, trim +50%'.
6. CV cables drawn after the audio cables, thinner, own colors, same cable_swing.
7. back_ui returns changed -> rack_ui -> show -> send_rack (player at once); ui.toml saving already exists (task-197).
8. Tests: pure patch logic (create both directions, move each end, remove, one per jack, cancel on occupied); headless egui drags (create, move, remove by drop on nothing, Disconnect API, occupied jack refused); plate heights front == back and >= needed in all 3 textures x 3 zooms; control names. docs/master_rack.md: a patching section; no undo noted.
9. cargo test, clippy, nightly fmt --check, corpus_golden.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-af223141317f4db47 (base main c1b6648).

Research: the rack has no undo (no undo/redo anywhere in crates/orb-ui/src; grep -ri undo found nothing), so a cable change is no undo step (task scope: 'else none'). Settings changes reach the player through masterrack::show() -> changed -> App::send_rack() (menu.rs 817, set_master_rack), and app.rs 1404-1418 already saves rack_lfo/rack_cables to ui.toml when they differ and the pointer is up (task-197), so back_ui only has to return changed. The back plates today ignore TEXTURE (flat BACK_PLATE); the zoom is a layer transform over rack_ui (zoomed_rack_ui), so the back already zooms. Engine stores the trim per cable (CvCable::trim), not per input.

Implementation (Edit/Write only, plus cargo +nightly fmt):
- New crates/orb-ui/src/masterrack/patch.rs: Jack (Out/In), Grab {fixed, moving}, grab()/accepts(), PatchUi { trims per ParamId (the trim knob belongs to the input; the engine keeps it in CvCable, so the knob shows/turns the plugged cable's trim and keeps its value for the next cable, not saved), colors per output slot cycling over CV_COLORS (8, apart from the audio palette), grab, jack places }, drop()/disconnect()/set_trim(); control_name from the key (eq.band3.freq -> 'EQ band 3 freq'); input_tip 'CV into EQ band 3 freq, trim +50%' + 'Cable from LFO 1 OUT 2'; layout (plate_units: plate 2 LFO, 3 input+sub clean+stereo, 4 EQ .. 11 limiter; cells 64x32 in rows of floor((w-44)/64) = 13 at the window's 880-point plate; strip = 14 + rows*32 + 6; needed_height = 100 + strip); LFO plate CV OUTPUT groups LFO 1 OUT/INV, LFO 2 OUT/INV, SUM; jacks_ui (strips, labels, trim knobs with the front's knob art per TEXTURE, jacks with click_and_drag, green light on the jacks the hand can go to, right-click context menu Disconnect, tooltips) and cables_ui (CV cables at 0.6 thickness over the audio ones with cable_swing per slot; the loose cable from the fixed end to the layer-local pointer; drop on primary release: valid jack plugs/moves, nothing removes a picked-up end, an invalid jack cancels).
- back.rs: back_ui returns changed; plate_height = max(front - 6, 60, needed); rear plates follow TEXTURE (Off flat BACK_PLATE, Grain grain_plate + black 130 alpha shade, Desk surface_shape + shade); old content and audio jacks in the upper part; cable() takes a scale. DEFAULT_HEIGHTS LFO 190, input 158.
- masterrack.rs: MasterRack.cv and back_plates; flip() drops the hand; paint_knob_art helper (shared by knob_with and the trims); rack_ui passes each unit its needed height via egui temp data, unit_with sets the content min height (min - 18: margins 16 + stroke 2) so front == back; back_ui's changed goes out of show() to App::send_rack.
Measured front heights at the window width (unit height incl. the 6-point gap), before -> after: input 134 -> 158, saturation 134 -> 158, compressor 154 -> 158, LFO 184 -> 190; others unchanged (header 103, meters 154, EQ 388, vinyl 191, bitcrush 238, rotary 244, classcomp 160, limiter 178). Same in TEXTURE Off/Grain/Desk and zoom 0.75/1/1.5.
Failed first runs: (1) set_min_height(min - 18) panicked with -18 for units without a strip -> clamp at 0; (2) the trim test expected 0.25..0.75 at trim 50 % but the span is cv*trim of the whole range: 0..1 at 50 % (test fixed to 25 %/-25 %/12.5 %/0); (3) hole count 0 at zoom != 1: shapes come out scaled by the layer transform (compare HOLE_R * zoom); (4) at zoom 1 the test's root ui was the 1400-point screen, wider than the window, so the LFO strip fit one row (184): tests now lay the rack out at the window's width (in_window); (5) 3 other radius-11 circles in the art: the light count also matches the LIT fill.
Disk: L: filled up (136 MB free) during the full cargo test link (LNK1180); removed my own worktree's target/ (7.7 GB, regenerable) and build with CARGO_TARGET_DIR in my scratchpad on C:.
Undo: the rack has no undo, so cable changes are no undo step (nothing added).

Resumed 2026-12-11 after the supervisor's pause. Fast-forwarded the worktree onto main (c1b6648 -> 7a651ec -> b657fce, backlog-only commits). git diff --cached main --stat lists only this task's files (task file, masterrack.rs, masterrack/back.rs, masterrack/patch.rs, docs/master_rack.md). No .rs line over 100 columns (grep -nE '^.{101,}' on masterrack.rs and masterrack/*.rs: none).
Verification (CARGO_TARGET_DIR in my scratchpad on C:, L: being full), from the worktree root, each a plain command:
- cargo test: 878 passed, 0 failed, 9 ignored (whole workspace).
- cargo clippy --all-targets -- -D warnings: clean.
- cargo +nightly fmt --all --check: clean (exit 0).
- cargo test --release -p orb-engine --test corpus_golden: 4 passed (engine untouched).

AC evidence:
#1 patch::tests::every_control_has_one_jack (every registry control on exactly one plate; header/meters none; LFO 19, EQ 38, input plate 7); masterrack::tests::the_lfo_unit_draws_in_every_texture_and_zoom_and_the_back_matches (TEXTURE Off/Grain/Desk x zoom 0.75/1/1.5: back plate heights = front unit heights - 6 and >= needed_height; jack holes drawn = registry controls + 17 outputs); back::tests::the_lfo_plate_has_cv_outputs_only_and_plates_grow_to_their_strip (no audio groups on the LFO plate). Trim knobs use paint_knob_art with the TEXTURE's knob art.
#2 masterrack::tests::cables_are_patched_by_dragging (real pointer events at zoom 1, 1.5, 0.75: output->input, input->output, taken input refused, input end moved, output end moved, end dropped on nothing removed); the_free_jacks_light_up_while_a_cable_is_dragged (129 of 130 inputs lit, the taken one not); patch::tests a_cable_is_made_both_ways, one_cable_per_jack, an_end_moves_or_comes_out (incl. disconnect, the right-click menu's action). The context menu itself is not driven headlessly.
#3 each drag frame that changes the patch returns true from zoomed_rack_ui (asserted in the drag test) -> show() -> App::send_rack (set_master_rack) in the same frame; ui.toml/.rbr saving is task-197's existing path. the_trim_knob_scales_and_inverts_the_modulation: the knob turned with the pointer sets the cable trim (~-0.4); the engine with the UI's settings: trim +25 % moves the EQ band 3 gain norm 0.25..0.75, -25 % the same span inverted sample for sample (|u-0.5 + d-0.5| < 1e-4), 12.5 % 0.375..0.625, 0 % none.
#4 CV_COLORS (8, not the audio palette), a new color per new cable (a_cable_is_made_both_ways), drawn after the audio cables with back::cable at scale 0.6 and cable_swing per slot (same sag/swing code); hover texts tested in patch::tests::the_controls_read_well ('CV into EQ band 3 freq, trim -25%', 'LFO 1 OUT 2: CV into EQ band 3 freq, trim -25%').
#5 docs/master_rack.md new section 3d (patching, heights, trims, colors, tooltips, player/saving, TEXTURE/zoom, no undo) and the tests list in section 8.

Review round 1 (send back, 2026-12-11): (1) blocking: task-191 makes the trim the input's knob (per-input setting, default 50 %); the branch kept an unplugged input's trim only in the window. Supervisor's decision (applying task-191, no Decide task): persist the per-input trims that differ from 50 %, keyed by registry key, in ui.toml next to rack_cv and in the .rbr v2 as an optional [cv_trim] table, same clamping/NaN rules, unknown keys dropped and counted; a cable takes its input's trim and turning the knob with a cable updates both; tests for the rack_file and settings round trips and an unplugged trim surviving save/restore; docs sections 2 and 3d. (2) nit: patch.rs moved-end path discarded plug()'s result.

Review round 1 fixes:
(1) Per-input trims persisted. rack_file.rs: CvTrims (one trim per registry control, default CV_DEFAULT_TRIM 50 %; get/set clamp to -1..1, NaN ignored; with_cables folds each plugged cable's trim into its input), cv_trims_to_value / cv_trims_from_value (table of the trims off 50 % by registry key; unknown key, 'active' or a non-number dropped and counted in the new CableReport::trims_dropped, out of range clamped and counted in clamped; note() e.g. '1 CV cable dropped, 3 CV trims dropped, 2 trims clamped'). .rbr v2 gets the optional [cv_trim] table: to_text_with_trims / write_with_trims, from_text_full / read_full (to_text, write, from_text_report, read_report keep their signatures); no table = all 50 %; a cable's trim wins over the table's. settings.rs: rack_cv_trims stored as rack_cv_trim (skipped when empty), read with the same rules in silence. app.rs: restore via MasterRack::set_cv_trims after the cables, saved when cv_trims() differs (pointer up). menu.rs: song .rbr and Load/Save .rbr read and write the trims. PatchUi.trims is now a CvTrims; MasterRack::cv_trims/set_cv_trims; apply() folds the new cables' trims in. A new cable takes its input's trim; turning the knob with a cable updates both (unchanged).
(2) patch.rs moved-end path checks plug(): on failure debug_assert and the old cable is plugged back (and its color kept) and drop returns false.
Tests added: rack_file::tests::the_inputs_trims_are_written_and_read (round trip incl. a cable's trim, no table when all 50 %, bad entries counted, cable wins); tests/settings.rs the_cv_inputs_trims_round_trip (unplugged trim -0.25 and a cable's 0.75 saved as rack_cv_trim with 2 entries and restored equal; cable wins; unknown key and word dropped; -4 clamped); masterrack::tests::an_unplugged_inputs_trim_survives_save_and_restore (knob turned with the pointer on an input without a cable -> no player change; .rbr text -> new rack via apply + set_cv_trims keeps it; the next cable dragged in takes it). First rerun failed the_lfo_and_the_cables_round_trip_and_bad_cables_are_dropped: the restored settings now carry the cables' trims on their inputs (intended rule); the test's expected value folds them in too.
docs/master_rack.md: section 2 ([cv_trim] example and rules, ui.toml rack_cv_trim), 3d (trim ownership and persistence), 8 (tests).
Gates after round 1 (CARGO_TARGET_DIR on C:), each a plain command from the worktree root: cargo test 881 passed, 0 failed, 9 ignored; cargo clippy --all-targets -- -D warnings clean; cargo +nightly fmt --all --check clean; cargo test --release -p orb-engine --test corpus_golden 4 passed. No changed .rs line over 100 columns.

Main moved to 044ded9 (task-198: app.rs, tracker.rs) during round 1: amended, then rebased onto it without conflict; git diff main --stat lists only this task's files. Gates re-run on the rebased tree, each a plain command: cargo test 883 passed, 0 failed, 9 ignored; cargo clippy --all-targets -- -D warnings clean; cargo +nightly fmt --all --check clean; cargo test --release -p orb-engine --test corpus_golden 4 passed.
<!-- SECTION:NOTES:END -->

## Comments

<!-- COMMENTS:BEGIN -->
author: @supervisor
created: 2026-12-12T02:47:10Z

---

Merged by @supervisor on 2026-12-11 after review round 1 (send back: trims stored per cable instead of per input, unchecked re-plug result; both fixed) and the reviewer's merge verdict on 257a383. Based on main 044ded9. Supervisor run: cargo test 883 passed, 0 failed; corpus_golden 4 passed; clippy and nightly fmt clean. Non-blocking nit left: back.rs DEFAULT_HEIGHTS fallback values differ from the measured fronts (unused in practice).

---
<!-- COMMENTS:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
CV patching on the back of the Master Rack (branch worktree-agent-af223141317f4db47, one commit on main 044ded9, amended after review round 1).

- New crates/orb-ui/src/masterrack/patch.rs: every unit's rear plate has a CV INPUT strip with one small jack per registry control (labels from the registry, rows wrapping with the plate width) and a small trim knob (-100..+100 %) beside each; ORB-LFO2000's plate has its 17 CV outputs (LFO 1 OUT/INV 1-4, LFO 2 OUT/INV 1-4, SUM) and no audio jacks.
- Drag and drop: from a free output or input a loose cable follows the pointer with the audio cables' sag, the free jacks it can go to light up, dropping on one plugs it; a plugged end is moved by dragging it, removed by dropping it on nothing (an invalid jack puts it back); right-click Disconnect; one cable per jack.
- Trims (task-191, review round 1): the trim is the input's setting, 50 % by default. A new cable takes its input's trim, the knob turns both, and the inputs' trims off 50 % are saved by registry key in the .rbr v2 ([cv_trim], optional; bad entries dropped and counted, clamped like cables) and in ui.toml (rack_cv_trim); a cable's trim wins over the table's.
- CV cables: their own 8 cycling colors, thinner, over the audio cables, same cable_swing. Hovers: 'CV into EQ band 3 freq, trim +50%' and the driving output.
- Plates follow TEXTURE (Off flat, 1 grain, 2 desk, shaded darker) and the zoom; fronts grow to the back's needed height so heights stay equal (input 134->158, saturation 134->158, compressor 154->158, LFO 184->190 at the window width).
- Changes return changed -> send_rack (player at once). The rack has no undo: none added.
- docs/master_rack.md sections 2, 3d and 8.
- Tests (rebased tree): cargo test 883 passed, 0 failed, 9 ignored; clippy -D warnings and nightly fmt --check clean; corpus_golden 4 passed (engine untouched). Headless egui tests drive real pointer drags at 0.75x/1x/1.5x, the lights, the trim knob into the engine (scale and inversion), an unplugged trim surviving save and restore, and plate heights in all textures and zooms; rack_file and settings round trips of the trims.
- Not driven headlessly: clicking the context menu's Disconnect item (its action is tested). No visual screenshot. L: was full: builds use CARGO_TARGET_DIR in my scratchpad on C:.
<!-- SECTION:FINAL_SUMMARY:END -->
