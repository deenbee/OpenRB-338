---
id: TASK-206
title: 'Master Rack: save and load the modular patch (.rbr version 3, settings)'
status: Done
assignee:
  - '@agent-worker'
created_date: '2026-12-12T22:41:51Z'
updated_date: '2026-12-16T02:49:36Z'
labels:
  - ui
milestone: m-9
dependencies:
  - TASK-205
references:
  - docs/modular_rack.md
  - crates/orb-ui/src/rack_file.rs
  - crates/orb-ui/src/settings.rs
priority: medium
type: feature
ordinal: 220000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why

The modular patch (task-204) with instance keys (task-205) must be saved and loaded in the `.rbr` rack preset files, and the factory presets must become patches. Per task-201 the current rack is the default patch, so every existing `.rbr` (v1 and v2) must open as that patch and sound the same. By task-215 the app settings (ui.toml) keep nothing of the rack's patch: the rack starts, and returns on a song change without a saved rack, to its default state.

## Context

- Design: `docs/modular_rack.md` (task-202) section 8 (8.3 is replaced by task-215).
- Today: `crates/orb-ui/src/rack_file.rs` (.rbr v1 and v2, TOML, `lfo` table, `[[cv]]`, `[cv_trim]`, the drop and clamp counting in `CableReport`), `crates/orb-ui/src/settings.rs`, the factory presets in `crates/orb-ui/src/masterrack.rs`, docs/master_rack.md section 2.

## Scope

- `.rbr` version 3: modules (kind, instance, position, settings), audio cables, CV cables and trims per instance.
- ui.toml stores nothing of the rack's patch (task-215).
- Loading v1 and v2 builds the default patch with their settings; bad entries are dropped and counted the way v2 does.
- Factory presets expressed as patches (the default patch with their settings).

## From the design (task-202)

- Schema and reading rules: docs/modular_rack.md section 8 (a rack array of instance keys, per-instance tables in the v2 layout, [[audio]] cables as instance.port, instance keys in [[cv]] and [cv_trim]; without rack the file is v1/v2 and loads as the default patch; without audio a series chain in rack order; bad modules and cables dropped and counted).
- Factory presets (8.4): the default patch with their settings in bank 1.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 A .rbr version 3 round-trips a patch with copies, audio cables, a splitter and a mixer, CV cables and trims (test)
- [x] #2 Every .rbr v1 and v2 file and the committed test presets load as the default patch with their settings, and render the same samples as before m-9 (test)
- [x] #3 The factory presets are patches and load as before; bad entries are dropped or clamped and counted as in v2
- [x] #4 A version 3 file without the audio array loads with a series chain in the order of its rack array, and bad modules and audio cables are dropped and counted (test)
- [x] #5 docs/master_rack.md section 2 documents version 3
- [x] #6 ui.toml stores nothing of the rack's patch; the app starts with the default patch and no CV cables, and an older ui.toml with rack_lfo, rack_cv or rack_cv_trim loads with those keys ignored (test)
- [x] #7 The CV cables between module instances (task-205's 68-slot RackCvPatch in RackSettings::cv, keys like lfo#2.lfo1.out1 to eq#2.band3.freq) are saved and loaded in .rbr v3; files with the panel's 17-slot CvPatch still load as instance #1 cables (docs/modular_rack.md 7.3)
- [x] #8 When the song changes and there is no saved rack for it (File > New, a song without NAME.rbr, one with a broken NAME.rbr) the rack returns to its default state through one function shared with the app's start, keeping the window preferences and the session's presets; a song with a NAME.rbr restores its rack (test, task-215)
- [x] #9 A .rbr whose patch the single-bank panel cannot hold is reported in the status line and never overwritten by the app (test; limitation in docs/master_rack.md section 2)
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. Engine: RackPatch::place_unrouted (a module with its own instance, no cable). 2. rack_file.rs: .rbr v3 writer/reader (rack, per-instance tables, [[audio]], instance keys in cv and cv_trim, mixer table), RackCvTrims, CableReport counts; legacy MasterRackSettings API kept as the default patch / instance #1 (to_text, from_text_full) so orb-ui still works. 3. Scope change (task-215): ui.toml stores nothing of the rack patch; remove rack_lfo/rack_cv/rack_cv_trim from settings.rs and app.rs; ignore old keys. 4. Tests: v3 round trip, v1/v2 + factory presets == from_panel, series chain and drops, hostile files, sibling .rbr, app start default rack, old ui.toml keys. 5. Docs: modular_rack.md 8.3 etc, master_rack.md section 2.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-afc8b239c541c56f0

Scope change from the coordinator (task-215 decision, user 2026-12-15): ui.toml keeps nothing of the rack's patch (the user reopened the app unsaved and found cables connected); the rack starts as the default patch with no CV, LFOs off, trims 50 %. So AC #3 replaced and 'and ui.toml' dropped from AC #7. Old rack_lfo/rack_cv/rack_cv_trim keys are ignored and vanish at the next write. Added App::with_settings (App::new delegates) so a test can start the app from a settings file. Note: orb-ui's MasterRack still holds one bank (MasterRackSettings) and 17-slot CvPatch, so the app-level save_rack_beside/load go through the v3 writer/reader with the default patch and bank #1 (from_text_full / to_text); the modular RackSettings round trip through the sibling .rbr is tested at the rack_file level (read_rack/write_rack) and the UI hold of a RackSettings belongs to task-207/208. Engine file touched: patch.rs only (place_unrouted, no DSP).

Evidence: rack_file.rs tests a_version_3_file_round_trips_a_modular_patch (AC1, AC7), older_files_and_the_factory_presets_load_as_the_default_patch (AC2, AC3: v2 text of busy(), default and every factory preset == RackSettings::from_panel; engine equivalence keeps from_panel sample-equal), without_audio_the_modules_are_cabled_in_series_in_the_order_of_rack + modules_past_the_limits_and_bad_audio_cables_are_dropped_and_counted + cv_cables_to_modules_that_are_not_in_the_rack_are_dropped + hostile_files_do_not_panic (AC4), the_app_starts_with_the_default_rack_whatever_the_settings_file_held and tests/settings.rs an_older_files_rack_patch_keys_are_ignored_and_dropped_at_the_next_write (AC6), the_rbr_beside_a_song_restores_the_patch (modules, audio, CV cables and trims through NAME.rbr). Docs: master_rack.md section 2 (v3), modular_rack.md 8.2/8.3. cargo test --no-fail-fast: 943 passed, 0 failed, 10 ignored (74 suites); corpus_golden release 4 passed (no ORB_CD_ISO here); clippy and nightly fmt clean. Not decided (told to supervisor): File > New or opening a song without a .rbr keeps the previous song's CV cables in the bypassed rack (unchanged behavior).

Review round 1 (SEND BACK), fixed in the amended commit. B1: CableReport::panel_unsupported (rack_file.rs panel_unsupported, from_text_full) counts modules, audio cables and CV cables the one-bank panel cannot hold; App::rack_kept (app.rs) stops save_rack_beside and save_rack_file overwriting that file; tests menu.rs rack_tests::a_file_the_panel_cannot_hold_is_reported_and_never_overwritten; limitation documented in docs/master_rack.md section 2 (removed with the panel, task-207/208; not recorded in task-207's file). B2: App::reset_rack (menu.rs) = rack_file::default_panel, used by App::with_settings (start) and by settle (File > New via fresh -> settle, a song without .rbr, a broken .rbr); settle sends the rack to the player afterwards (menu.rs, set_master_rack at the end of settle; no player in unit tests, so the send is by reading, the state by test rack_tests::the_rack_returns_to_its_default_state_when_the_song_changes covering New, no .rbr, broken .rbr and a .rbr). New AC added and checked. B3: stale ui.toml mentions removed from masterrack/patch.rs, masterrack.rs, rack_file.rs, lfo.rs, params.rs and this task's description. N1: default state keeps both LFOs off (a fresh install); documented in docs/master_rack.md 2 and modular_rack.md 8.3; the start test compares with an app started from Settings::default(). N2: test version_1_and_2_files_render_the_same_samples_as_the_settings_they_hold renders 2 s with literal v1 and v2 texts vs RackSettings::from_panel of the settings built by hand, bit for bit (process_interleaved_f32); the chain's equality with the frozen original is crates/orb-engine/src/master_rack/equivalence.rs. N3: a non-array rack counts one module dropped, versions below 1 are refused, tests for NaN, infinity and 50 000-entry arrays. N4: engine test place_unrouted_keeps_the_instance_adds_no_cable_and_keeps_the_limits (patch/tests.rs). N5: long literal split. N6: docs/master_rack.md section 2 says an older orb refuses a version 3 file. N7: test renamed (the app's song path is covered in menu.rs rack_tests).

Review round 2: commit 7e5facc had deleted task-216's file because I ran git reset --soft main after main had moved (b3a39fc) while my staged tree was still the old base; restored with git checkout b3a39fc -- that file; git diff --name-status main HEAD now lists task-206's file as the only backlog file and no D line (task-216 was the only file b3a39fc changed, nothing else reverted). panel_unsupported now also counts cv_trim entries of other instances (rack_file.rs, test the_panel_counts_what_it_cannot_hold). rack_kept stays after a preset is chosen (safe side), documented in docs/master_rack.md section 2. Default-rack tests assert the explicit values (bypass, LFOs off, no cables, trims 50 %). cargo test 949 pass.
<!-- SECTION:NOTES:END -->

## Comments

<!-- COMMENTS:BEGIN -->
author: @supervisor
created: 2026-12-16T02:49:35Z

---

Merged by @supervisor on 2026-12-15 after review round 3 (merge verdict). Supervisor checks on c338ab2: cargo test --no-fail-fast 74 binaries, 949 passed, 0 failed, 10 ignored; corpus_golden release 4 passed; no_alloc release 3 passed; clippy -D warnings clean; nightly fmt --check clean. The UI still holds one bank: task-207 connects the full patch to the .rbr load and save and removes the interim overwrite guard.

---
<!-- COMMENTS:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Implemented .rbr version 3 (rack array, per-instance tables, [[audio]], instance keys in [[cv]]/[cv_trim], mixer table) in rack_file.rs (to_text_rack, from_text_rack, read_rack, write_rack, RackCvTrims); v1/v2 files and factory presets load as RackSettings::from_panel (bit-equal renders tested); CableReport counts dropped modules, audio cables and what the one-bank panel cannot hold (the app never overwrites such a file). Per task-215 ui.toml stores nothing of the rack and the rack returns to its default state (App::reset_rack, rack_file::default_panel) at start, File > New, and a song without or with a broken NAME.rbr. Engine: RackPatch::place_unrouted (no DSP). Review round 1 fixed. Tests: cargo test 948 pass, corpus_golden release 4 pass, clippy and nightly fmt clean.
<!-- SECTION:FINAL_SUMMARY:END -->
