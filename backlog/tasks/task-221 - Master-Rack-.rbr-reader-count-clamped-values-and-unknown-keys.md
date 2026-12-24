---
id: TASK-221
title: 'Master Rack .rbr reader: count clamped values and unknown keys'
status: Done
assignee:
  - '@agent-worker'
created_date: '2026-12-17T23:41:34Z'
updated_date: '2026-12-24T21:49:18Z'
labels:
  - ui
milestone: m-9
dependencies:
  - TASK-220
references:
  - crates/orb-ui/src/rack_file.rs
priority: low
type: enhancement
ordinal: 231000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
From the task-207 review (2026-12-17, non-blocking). The .rbr reader reports dropped modules, audio cables, CV cables and trims in CableReport, but some bad entries change silently:
- Reader::num (rack_file.rs, about line 1028) clamps out-of-range numbers without counting them.
- Reader::flag (about line 1039) ignores values of the wrong type.
- Unknown table keys (a module key such as eq#5, or a typo) are skipped: the loop about line 327 counts only keys that parse as a movable module.

Also from the same review:
- apply_rack (crates/orb-ui/src/masterrack.rs, about line 247) keeps the EQ band selection (eq_band) of the previous rack, which is cosmetic.
- The module column's picture cache (crates/orb-ui/src/masterrack/column.rs, about lines 425-490) is tested only with the Grain skin at zoom 1.0.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Clamped numbers, wrong types and unknown keys are counted in CableReport and named in the status line (tests)
- [x] #2 apply_rack resets the EQ band selection (test)
- [x] #3 The column's picture cache is tested with every skin and at 0.75x and 1.5x zoom
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. CableReport gets values_clamped, values_ignored (wrong type, not finite, unknown cable color) and unknown_keys, shown in note().
2. Reader::num counts clamps; new rack_file/check.rs walks the file (after migration) against the writer's tables for wrong types and unknown keys. Nothing read changes.
3. No false alarms: check old writers' key sets and ranges; generate real .rbr files with old commits' writers (v1..v4) and load them; all factory presets; every registry control at min and max.
4. apply_rack resets eq_band (test); picture cache test over every SKIN texture and zoom 0.75/1.0/1.5.
5. docs/master_rack.md.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-afaa88cf282285a9b (on integ-rack 51d49d1).

Implementation: CableReport gained values_clamped, values_ignored, unknown_keys. Reader::num counts clamps; rack_file/check.rs compares the file (after migrate.rs) with the writer's tables for wrong types and unknown keys. What is read does not change.
Choices: an unknown cable color name is counted as an invalid value (it is lost at the next save). compressor.release_ms from -1 to 0 is the automatic release and is not counted. Keys the app knows but a version does not read (active in v1/v2, lfo/cv in v1, audio without rack) are not counted.
No false alarms: writers of e15db0c (v1), 5d980eb (v1), b1170b3 (v2), b1cb187 (v3) and 513b67a (v4) were built from git archive in the scratchpad; their busy rack, factory presets and modular rack (42 files) all loaded with nothing counted; 12 of them are committed as rack_file/check/fixtures. The old readers' ranges equal today's but MASTER IN TRIM (-12..+12 before task-265), which is counted above +3 on purpose.
Failed first try: the old trees built against stale artifacts in the shared target dir until their sources were touched.
Old test changed: colors_test the_colors_are_saved_in_the_rbr expected an empty report for three odd color names; it now expects '3 invalid values ignored'.
Seen, not changed: older_files_and_the_factory_presets_load_as_the_default_patch replaces 'version = 3' in a version 4 text, so it no longer makes a real version 2 file (the fixtures now cover real ones). [[audio]] in a file without rack is still ignored silently.

Review round 1 (verdict merge, small fixes): (1) nothing is counted in [[audio]] tables of a file without rack. A valid color there is still applied to a default-patch cable of the same ends (colors_from_root, unchanged), so an unknown one is lost without a message. (2) A cable color is counted in colors_from_root, only for a plugged cable, once per cable; tests audio_tables_of_a_file_without_rack_are_not_counted and a_dropped_cable_with_a_bad_color_is_counted_once. (3) The 'in time' check of the picture cache runs once; the_pictures_are_kept_between_frames alone, debug: 88.9 s before, 57.6 s after. cargo test -p orb-ui -j 4: lib 342 passed, 3 ignored, integration tests pass; clippy and nightly fmt clean.

Supervisor: reviewer verdict MERGE on da9a5b6, its points fixed in 3b46cc6 and read by the supervisor. Checks with task-270 on top (80e0c59): 1222 passed, 0 failed, 14 ignored (80 programs).
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
A .rbr load now counts and names in the status line: 'N value(s) clamped', 'N invalid value(s) ignored', 'N unknown key(s) ignored'. apply_rack resets the EQ band selection. The column picture cache test runs at every SKIN texture (Off, Grain, Desk) and zoom 0.75, 1.0, 1.5.
AC1: tests in rack_file/check/tests.rs (clamped, wrong types, unknown keys, colors, status message, every registry control at min and max, old writers' files, factory presets).
AC2: masterrack::tests::a_new_rack_shows_the_eq_bands_as_at_the_start.
AC3: column::tests::the_pictures_are_kept_between_frames (about 90 s alone in a debug build). 'Skin' is the rack's SKIN switch; the app's classic/modern variant is not varied.
Tests: cargo test -p orb-ui all pass (lib 340, 3 ignored, and the integration tests); clippy --all-targets -D warnings and nightly fmt --check clean. Not tried by hand in the app window.
Branch worktree-agent-afaa88cf282285a9b, one commit on integ-rack 51d49d1.
<!-- SECTION:FINAL_SUMMARY:END -->
