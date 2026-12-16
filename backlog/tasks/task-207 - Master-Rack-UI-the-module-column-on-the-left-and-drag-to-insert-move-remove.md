---
id: TASK-207
title: 'Master Rack UI: the module column on the left and drag to insert, move, remove'
status: Done
assignee:
  - '@agent-complex'
created_date: '2026-12-12T22:41:57Z'
updated_date: '2026-12-17T23:39:15Z'
labels:
  - ui
milestone: m-9
dependencies:
  - TASK-205
  - TASK-212
references:
  - docs/modular_rack.md
  - crates/orb-ui/src/masterrack.rs
  - crates/orb-ui/src/masterrack/back.rs
priority: medium
type: feature
ordinal: 221000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why

The user's layout for the modular rack (task-201 item 5): the rack keeps its size and look, and a module column on its **left** lists the available modules to drag into the rack. This task builds that column and the front-side editing of the patch (insert, move, remove); audio cables on the back are task-208.

## Context

- Design: `docs/modular_rack.md` (task-202) sections 3, 4 (auto-route on insert, move, remove).
- The window: `crates/orb-ui/src/masterrack.rs` (fixed width `WINDOW_W` 960, plates, skins and TEXTURE OFF/1/2, wood sides, screws), docs/master_rack.md section 5. The back view `masterrack/back.rs` assumes a fixed list of 12 units (`UNITS`, `DEFAULT_HEIGHTS`, `LFO_UNIT`); it must follow the patch's list.
- Engine operations for insert, move and remove come from task-204; instance labels (e.g. "ORB-EQ1 #2") from task-205.

## Scope

- The module column on the left: each available module with its name and a small picture of its front, in the rack's skin and texture; a show/hide toggle; the window widens by the column's width only while it is shown.
- Drag from the column into the rack, dropping between two modules to insert there (auto-routed); drag a module inside the rack to move it; drag it back to the column or use a Remove action to take it out. Fixed modules (header, MASTER IN, meters, MASTER OUT) cannot be moved or removed.
- The copy limits (4 per kind, 24 total) shown in the column (a kind at its limit cannot be dragged).
- The front and the back stay aligned for any patch.

## From the design (task-202)

- The fixed order (docs/modular_rack.md 2.1): header, METERS, MASTER IN, the movable modules, MASTER OUT.
- The input plate follows the user's choice in task-212 (option A: SUB CLEAN and STEREO plates, the input trim on MASTER IN).
- Labels for copies (ORB-EQ1 #2) and the METERS plate showing COMP and LIMIT of the lowest-numbered instance (1.5).
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 A show/hide control opens the module column on the left of the rack; the window widens by the column only while it is shown, and the rack keeps its size and look
- [x] #2 Each module kind in the column shows its name and a small picture of its front in the current skin and texture; a kind at its copy limit cannot be dragged
- [x] #3 Dragging a module into the rack inserts it between the two modules where it is dropped, auto-routed; dragging inside the rack moves it; dragging it to the column or Remove takes it out; fixed modules cannot be moved or removed (headless egui tests with real pointer drags)
- [x] #4 The back view follows the patch's module list for any patch (no fixed UNITS list), with fronts and backs aligned (test)
- [x] #5 docs/master_rack.md section 5 describes the column and the editing
- [x] #6 The whole rack goes through the .rbr in the app's paths (song open and save, Load and Save .rbr: patch, copies and settings, audio and CV cables between instances, trims of every instance) with no one-bank limit left; App::reset_rack gives the default modular rack (task-215); the export renders the modular patch (menu.rs rack_tests)
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. masterrack.rs: MasterRack::settings becomes the engine's RackSettings (four banks, patch, instance CV cables); panel()/apply() keep the one-bank form the .rbr v2 and ui.toml code uses (task-206 owns those files). app.rs/menu.rs send it with Player::set_rack (plan compiled on the UI thread) and export through it.
2. masterrack/plate.rs: Plate (Header, Meters, MasterIn, Module(ModuleRef), MasterOut), the plate list of a patch, names and titles with #n, default heights, front and back minimum heights; each front takes its instance (bank, meters, ids). MASTER IN with the trim, SUB CLEAN and STEREO plates (task-212), MASTER OUT; plain plates for the splitter and the mixer (their fronts are task-208).
3. back.rs and patch.rs: plates, CV jacks, audio cables (drawn from the patch, not yet patchable: task-208) and CV jacks per instance (ParamRef, CvSource, RackCvPatch) from the patch's list; no UNITS, NAMES or CABLES.
4. masterrack/column.rs: the MODULES switch in the top bar, the column at the left (window widened by COLUMN_W only while shown, rack size unchanged), one cell per kind: name, copies of 4, picture = the real front drawn in a scaled layer in the rack's skin and texture (sharp with the task-209 helpers), dimmed and not draggable at the limit; drag from the column (insert), from a plate's title row (move, or remove on the column), right click Remove; drop line, ghost, edge scrolling; cycle skips reported in the status bar.
5. Headless tests with real pointer drags; pictures rendered offscreen; docs/master_rack.md section 5 (and 3d where the plates changed), docs/modular_rack.md notes; full test runs.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-a3e138829609295d2 (from main db9a02e).

Evidence (crates/orb-ui/src/masterrack/):
- Model: MasterRack.settings is the engine's RackSettings; app.rs and menu.rs send it with Player::set_rack (the plan is compiled on the UI thread) and export it. No engine or player file changed. panel() gives the one-bank form that rack_file.rs and settings.rs (task-206's, not touched) read.
- plate.rs: plates(patch) is the one list the front (rack_ui) and the back (back_ui) draw; UNITS, DEFAULT_HEIGHTS, NAMES, CABLES and LFO_PLATE are gone. The default patch has 15 plates (12 before: MASTER IN, SUB CLEAN and STEREO for the input plate, and MASTER OUT).
- column.rs: the column (COLUMN_W 224), its cells, the drags, insert_module / move_module / remove_module.
- AC 1: column/tests.rs the_column_widens_the_window_to_the_left_and_leaves_the_rack (0.75x to 1.5x: window +224 points, its right edge and each plate's place and size on the screen unchanged).
- AC 2: every_kind_has_its_name_and_its_front_in_the_skin, a_kind_at_its_limit_cannot_be_dragged (4 copies, and 24 modules).
- AC 3: a_module_dragged_from_the_column_goes_between_two, every_kind_is_dragged_in, a_module_dragged_in_the_rack_moves, a_module_goes_out_by_the_column_or_remove, the_fixed_plates_stay: the whole window (show) with real pointer events.
- AC 4: the_back_is_aligned_with_the_front_for_any_patch (default, copies with splitter and mixer, empty; four zooms), back.rs the_cables_follow_the_signal.
- AC 5: docs/master_rack.md section 5 (and 3d, 8), docs/modular_rack.md 2.1.
Failed first tries: the window was not moved when the column opened, because egui 0.37 hashes the title as an Option for the window's id and, with title bar dragging, puts back the place it had over current_pos; the window now has its own id and is not movable in that one frame.
Choices within the design, noted in docs/modular_rack.md 2.1: the column is hidden at the start and not saved, and does not follow the ZOOM; an inserted module has its kind's default settings; a module let go where it was keeps its cables; the splitter and the mixer are in the column with plain plates until task-208.
Limit until task-206: a .rbr (version 2) keeps the first copies only, not the patch nor the other copies.
Pictures were drawn offscreen with a temporary test module (a CPU rasterizer), deleted before the commit.

Review round 1 (send back), fixed in the amended commit, rebased onto b3a39fc:
1. Stale trims: apply_rack sets every instance's trims back to the default (the plugged cables' win) and insert_module resets the new module's. The factory and STORE picks in the header set the settings past apply_rack; they go through it now. STORE keeps the trims of every instance with the rack. rack_trims / set_rack_trims give and take all four instances' for the .rbr work after task-206. Tests: a_new_copy_starts_with_the_default_trims (new rack, panel, preset picked in the list, Remove), the_trims_of_every_instance_are_set_and_read.
2. apply_rack lets go a module or a CV cable in the hand. Test: a_new_rack_lets_go_what_is_in_the_hand (a module and a new kind held, the button released after the load).
3. New tests: a_knob_of_the_second_eq_is_its_own (four zooms, turn, shown value, double click), store_keeps_the_copies, the_second_lfos_rings_are_on_their_own_plates, a_copy_put_in_again_is_new (all 13 kinds). The rack has no undo, so there is nothing to test there.
4. art::LookGuard is taken in every_kind_has_its_name_and_its_front_in_the_skin and in the_pictures_are_kept_between_frames, the two that read the look.
5. Cost of the column (release, 300 frames, `cargo test --release -p orb-ui --lib -- --ignored --nocapture column_cost`), ms to draw a frame with the column hidden / shown with the fronts drawn every frame / shown with the pictures kept: 0.76 / 1.54 / 1.07 at zoom 1, window 1000 points high; 0.86 / 1.70 / 1.17 at zoom 1.25; 0.73 / 1.54 / 1.04 at zoom 1, 5180 high. The tessellation is the same with and without the cache (the cached shapes are tessellated too): 0.80 hidden, 0.86 to 0.98 shown at zoom 1. Drawing doubled, so the pictures' shapes are kept (column.rs Drawn) and the front drawn anew on a change of skin, density or glyph atlas, or every 30 to 42 frames (part textures are dropped after 120).
   Found with its test: the screws of the pictures got their angle from an id that depended on how many pictures were drawn in the frame, so they jumped when a cell was scrolled out of view; each picture has a fixed id now.
6. Correction of the first report: that `cargo test --no-fail-fast` run did NOT pass. It exited 101: the doc-tests of orb-testkit and orb-ui failed to compile (E0463, can't find crate orb_cli / orb_player). I missed it because I summed only the `test result` lines (72) and those two programs print none. The 10th ignored test is orb-ui's doc-test (browser.rs line 8). The cause was not proven; both compile in later runs. The target folder's name (scratchpad/target) is in a scratchpad shared by the session's agents, and a later release build there failed on a missing .fingerprint path, so another process changing that folder is likely. Builds now go to scratchpad/tgt207.
   Counting commands, on the saved output F of `cargo test --no-fail-fast > F 2>&1; echo "exit $?" >> F`: `grep -cE '^ +(Running|Doc-tests) ' F` (programs), `grep -c '^test result' F`, `grep '^test result' F | awk '{p+=$4;x+=$6;i+=$8} END{print p,x,i}'`. Now: exit 0, 74 programs, 74 results, 959 passed, 0 failed, 11 ignored (main's 10 and column_cost). ORB_CD_ISO is not set here, so the tests that need the CD image skip themselves and count as passed.
Plate order: decided by the user in task-216 (header, METERS, MASTER IN, modules, MASTER OUT), as the branch had it; the docs cite it.

Step after task-206 (main 44b3274), the whole rack in the .rbr and task-215:
- Rebase: a real `git rebase main` onto 44b3274; conflicts in app.rs (main's reset_rack at start, ui.toml keeps no rack), masterrack/patch.rs and docs/master_rack.md resolved by hand keeping both. `git diff --name-status main HEAD` has no D line and only task-207's backlog file.
- The four paths use the full rack (rack_file::read_rack / write_rack: RackSettings with the patch, copies and their banks, audio cables, CV cables between instances, and RackCvTrims of every instance): opening a song with NAME.rbr (menu.rs settle), saving a song with the rack on (save_rack_beside), Load .rbr (load_rack_file) and Save .rbr (save_rack_file). PatchUi.trims is now rack_file::RackCvTrims (masterrack/patch.rs), MasterRack::rack_trims / set_rack_trims give and take it, STORE (MasterRack::store) keeps it with the rack.
- Removed what task-206 added only for the one-bank panel: CableReport::panel_unsupported and its status text, App::rack_kept and the refusals to overwrite, the test a_file_the_panel_cannot_hold_is_reported_and_never_overwritten, rack_file's to_text_with_trims / from_text_full / read / read_report / read_full / write / write_with_trims / default_panel / panel_of / CvTrims / RackCvTrims::panel/from_panel, MasterRack::panel / cv_trims / set_cv_trims, and the limitation in docs/master_rack.md section 2. Bad or dropped entries are still counted (CableReport) and shown in the status bar.
- task-215: App::reset_rack (menu.rs) = MasterRack::apply_rack(rack_file::default_rack()): default patch, no copies, no CV cables, default banks with both LFOs off, all trims 50 %, bypass, and apply_rack lets go a held module and a held cable. Zoom, texture, cable animation, STORE presets and whether the column is shown stay. It runs at the app's start, File > New, a song without NAME.rbr and a broken one.
- Uses of the one-bank form that remain, each safe: MasterRack::apply (factory presets only: one bank by definition, put on the default patch, test a_factory_preset_is_the_default_patch); rack_file reading a v1/v2 file (RackSettings::from_panel: the default patch is what such a file meant); rack_file::default_rack (from_panel of the default panel with the LFOs off: the default patch has no copies); Player::set_master_rack (orb-player tests master_meters and no_alloc only, the app uses set_rack); RackSettings::from_panel in the engine's tests and equivalence.rs; the cfg(test) helpers rack_file::to_text / from_text / from_text_report (tests of the bank layout and the factory presets). The export (menu.rs export_to_inner) already took self.master_rack.settings, the full RackSettings, to render_through_rack / render_hires; now tested.
- Tests through the app's own paths (menu.rs rack_tests): the_whole_rack_is_saved_with_the_song_and_exported (a player-backed App: a rack with EQ #2, LFO #2, a CV cable lfo#2.lfo1.out1 -> eq#2.band3.gain_db, Splitter, Mixer, Vinyl moved to the top, trims on instance #2; save_to writes NAME.rbr, New gives the default rack, reopening gives the same patch, cv, banks (the file text) and trims; Save .rbr / New / Load .rbr the same; a song without .rbr after it gives the default; the FLAC export equals encode(process_interleaved_i16_keyed(rack)) of orb's render byte for byte and differs from the first instances alone, and the 24-bit WAV equals hires::encode(process_interleaved_f32_keyed)); the_rack_returns_to_its_default_state_when_the_song_changes (New, no .rbr, broken .rbr, a busy .rbr, then no .rbr: default patch, no copies, no cv, banks, trims, bypass, nothing in the hand, column still shown, zoom and STORE presets kept); an_old_version_2_rbr_loads_as_the_default_patch. masterrack.rs an_unplugged_inputs_trim_survives_save_and_restore goes through to_text_rack / from_text_rack now.

Checks after the step (on 44b3274, CARGO_TARGET_DIR scratchpad/tgt207): cargo test --no-fail-fast exit 0, 74 programs, 74 results, 972 passed, 0 failed, 11 ignored; corpus_golden (release) 4 passed; no_alloc (release) 3 passed; clippy --all-targets -D warnings clean; nightly fmt --check clean. AC 6 checked by menu.rs rack_tests (3 tests) and the removals listed above.
<!-- SECTION:NOTES:END -->

## Comments

<!-- COMMENTS:BEGIN -->
author: @supervisor
created: 2026-12-17T23:39:15Z

---

Merged by @supervisor on 2026-12-17 after review round 2 (merge verdict). Supervisor checks on f96aacf: cargo test --no-fail-fast exit 0, 74 programs, 972 passed, 0 failed, 11 ignored; corpus_golden release 4 passed; no_alloc release 3 passed; clippy -D warnings clean; nightly fmt --check clean. Open non-blocking: the .rbr reader clamps numbers and skips unknown keys without counting them; apply_rack keeps eq_band; the column picture cache is tested at one skin and zoom; saving in bypass leaves an older NAME.rbr (a question for the user).

---
<!-- COMMENTS:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
The Master Rack window draws the patch's plates, front and back, and has the module column at the left with drag to insert, move and remove. The whole modular rack (patch, copies and their settings, audio cables, CV cables between instances, trims of every instance) goes through the .rbr in all four app paths (song open and save, Load and Save .rbr) via rack_file::read_rack / write_rack; the one-bank panel limits from task-206 (CableReport::panel_unsupported, App::rack_kept, the refusals to overwrite) are gone. App::reset_rack gives the default modular rack (task-215) and lets go what is in the hand; the export renders the modular patch, byte for byte equal to the engine's render (test). Branch worktree-agent-a3e138829609295d2, one commit rebased on main 44b3274. The window widens by 224 points only while the column is shown; the plates keep their place and size at 0.75x to 1.5x; the column adds 0.3 ms to a frame. Tests: cargo test --no-fail-fast exit 0, 74 programs, 972 passed, 0 failed, 11 ignored; corpus_golden (release) 4 passed; no_alloc (release) 3 passed; clippy -D warnings and nightly fmt --check clean. No engine or player file changed.
<!-- SECTION:FINAL_SUMMARY:END -->
