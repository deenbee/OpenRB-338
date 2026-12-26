---
id: TASK-252
title: '.rbr version 5: third-party modules, and the reader moves to orb-cli'
status: Done
assignee:
  - '@agent-worker'
created_date: '2026-12-22T00:52:45Z'
updated_date: '2026-12-26T22:39:27Z'
labels:
  - engine
  - cli
  - ui
  - tests
milestone: m-10
dependencies:
  - TASK-248
  - TASK-250
references:
  - docs/third_party_modules.md
priority: high
type: feature
ordinal: 259000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
How a rack with third-party modules is saved. The format, with an example, is docs/third_party_modules.md, section 5; the
missing module is 5.4.

- Move crates/orb-ui/src/rack_file.rs and rack_file/migrate.rs to the library of orb-cli, which orb-ui
  already depends on (info.rs is the precedent), because `orb render` will need them. Only what
  concerns the user's folders and windows stays in orb-ui.
- The writer uses version 5 only when the rack has a third-party module. Version 4 readers would drop
  the module and lose it on the next save; they refuse a version 5 file.
- A missing module is a pass-through module with its table kept as it was read.
- The report of the reader says what is missing, which version the file wants and which is installed.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 A rack with third-party modules and its cables survives saving and opening, value by value
- [x] #2 A rack without them is written as version 4, byte for byte as before
- [x] #3 With the module missing, opening and saving keeps its values, unknown keys, cables and trims
- [x] #4 Another major version is treated as missing; the same major runs, and unknown controls are kept and counted
- [x] #5 Files of versions 1 to 4 open as before
- [x] #6 docs/master_rack.md describes version 5
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. git mv orb-ui/src/rack_file* to orb-cli/src/rack_file*; orb-ui keeps a re-export and the egui color of CableColor. orb-cli depends on orb-modules and toml.
2. New rack_file/ext.rs: RackModules (by slot), SavedModule with its table as read, extra CV entries, installed controls from a Registry; missing = pass-through (ExtShape from the file's ports, latency 0).
3. Reader accepts version 5; writer uses 5 only with a third-party module, else the version 4 bytes as before. File size cap.
4. orb-ui: keep RackModules with the rack (load, STORE, save, edit mark), no Registry yet (task-253), a plain plate for a third-party module, no bank indexing by slot.
5. Tests in orb-cli (round trip, missing, versions, v4 bytes, garbage input) and one in orb-ui (load, edit, save, reload).
6. Update docs/third_party_modules.md 5 and docs/master_rack.md.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-aab8f10abe5a4d7a9, base integ-rack 7297bd8.

Done in code:
- rack_file.rs, check.rs, colors.rs, migrate.rs, their tests and fixtures moved to crates/orb-cli/src/rack_file*; new rack_file/ext.rs (RackModules, SavedModule, reading and writing of third-party modules) and rack_file/ext/tests.rs. orb-ui/src/rack_file.rs re-exports it and adds CableColor's egui color.
- Old tests changed: older_files_and_the_factory_presets_load_as_the_default_patch is older_files_load_as_the_default_patch in orb-cli (busy and default); the factory presets' half, nothing_is_counted_for_the_factory_presets and the_app_starts_with_the_default_rack_whatever_the_settings_file_held are in orb-ui/src/rack_file.rs (factory presets and App are orb-ui's; the two factory tests are one test there). Imports only: colors_test.rs, column/tests.rs. Nothing was weakened.
- v4 bytes: rack_file/ext/v4.rbr was written by the moved writer before any change to it (7297bd8's code), and is read and written back byte for byte.
- orb-ui loads no Registry (task-253), so every third-party module is 'not installed' there. It keeps RackModules with the rack (load, STORE, save, edit mark), draws a plain plate (name, NOT INSTALLED, version) front and back, and no longer indexes a bank by a third-party module's slot (bypassed() would have panicked for slot 4 and up).
- Not done, left to the UI tasks: no jacks or CV leads for third-party modules (task-254), so a built-in jack cabled to one says MODULE in its tooltip; no question before an export with a missing module (task-253, 257); no USE x.y.z button (task-253).
- An older app (version 4 reader) refuses a version 5 file; if it then saves the song it overwrites NAME.rbr, since an existing NAME.rbr is always rewritten (task-220). Nothing in the format can prevent that. The current app does the same to a NAME.rbr it could not read (a newer version, a hand-edit typo).
- For the user (recommendation, not built: outside this task and it changes the app's behavior): before rewriting a NAME.rbr that failed to load, keep it as NAME.rbr.bak.

Evidence:
- AC1: rack_file::ext::tests::a_rack_with_modules_survives_the_file (settings, trims, colors and text equal).
- AC2: a_rack_without_modules_is_written_as_version_4_as_before, removing_the_modules_writes_version_4.
- AC3: without_its_modules_a_rack_keeps_everything (the whole file equal as TOML, unknown keys, cables, colors, trims), orb-ui the_app_keeps_a_module_that_is_not_installed.
- AC4: another_version_runs_or_is_missing, what_an_installed_module_cannot_take_is_kept.
- AC5: the moved reader tests, check/tests.rs over the fixtures of older writers, orb-ui tests/old_rack_files.rs.
- AC6: docs/master_rack.md 'Formato .rbr, version 5'; docs/third_party_modules.md 5.
- Garbage input: a_file_of_garbage_does_not_panic (600 mutations of a good file, random bytes, over 4 MiB).
- cargo test -p orb-cli -p orb-ui -p orb-modules: 824 passed, 0 failed, 8 ignored (ORB_CD_ISO not set, so gated tests skip). clippy --workspace --all-targets -D warnings clean; cargo +nightly fmt --check clean. The app was not launched.

Review round 1 (send back on 402ea8a): the reader took time quadratic in the entries.
- Cause: Reading::place resolved every rack entry before the 24-module limit (RackPatch::place_ext), and each resolve scanned the whole audio array four times and a Vec of the absent ids.
- Fix (rack_file/ext.rs): a full rack is checked first; the cables are indexed once by instance (at most one name past a module's ports); the absent ids are a map.
- Other arrays audited, left as they are: cv and cv_trim are one pass with lookups among at most 24 modules and 64 controls, or a map; kept trims are a map; the colors list and the kept CV cables are bounded by the patch's ports; unknown_modules is one push per entry (the file browser dedups with a set); the status note names 3 modules.
- Measured, debug build, test large_files_are_read_in_bounded_time (4 files of 4.19 MB, read and written). Before, the file of many module ids: 128 KiB 15 s, 256 KiB 69 s, 512 KiB 492 s, 4 MiB not done after 500 s (some hours by the trend). After, at 4 MiB: 2.0 s, 2.5 s, 2.2 s, 1.8 s (the worst 2.5 s, a table per module).
- Kept CV cables are written after the plugged ones; 5.3 says so. One whose LFO output took a new cable is left out, and both saves of the app say it in the status line (rack_file::save_note).
- 5.4 gives a missing module's limits (4 in, 2 out, 64 controls) and the default output `out`.
- New tests: the large files, a moved module over two saves, the kept cable left out (orb-cli and the app).
- Rebased on integ-rack 08bf733. cargo test orb-cli, orb-ui, orb-modules: 828 pass, 0 fail, 8 ignored; clippy --workspace --all-targets -D warnings and nightly fmt clean. The app was not launched.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
.rbr version 5 keeps third-party modules, and the reader and writer are orb-cli's rack_file (orb-ui re-exports it). Version 5 only while the rack has such a module; else version 4, byte for byte. A module that does not run (not installed, broken, another major version or 0.x, a cabled port or a latency that no longer fits) passes the audio and keeps its table, cables and trims; versions 1 to 4 read as before. The app scans no modules folder yet (task-253) and shows each as a plain NOT INSTALLED plate. Branch worktree-agent-aab8f10abe5a4d7a9, one commit on integ-rack 7297bd8. Tests: 824 passed, 0 failed, 8 ignored (orb-cli, orb-ui, orb-modules); clippy and fmt clean. Docs: third_party_modules.md 5 (additions), master_rack.md.
<!-- SECTION:FINAL_SUMMARY:END -->
