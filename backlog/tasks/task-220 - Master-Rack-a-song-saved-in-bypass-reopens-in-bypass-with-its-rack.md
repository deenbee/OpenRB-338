---
id: TASK-220
title: 'Master Rack: a song saved in bypass reopens in bypass with its rack'
status: Done
assignee:
  - '@agent-worker'
created_date: '2026-12-17T23:41:21Z'
updated_date: '2026-12-18T00:36:34Z'
labels:
  - ui
milestone: m-9
dependencies:
  - TASK-219
references:
  - crates/orb-ui/src/menu.rs
  - crates/orb-ui/src/rack_file.rs
  - docs/master_rack.md
priority: medium
type: bug
ordinal: 230000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why

The user decided on 2026-12-17 (Decide task-219) that a song saved with the Master Rack in bypass must reopen in bypass, with its rack (modules, cables, trims, settings) as it was. Today `save_rack_beside` (crates/orb-ui/src/menu.rs, about line 771) writes nothing in bypass, and an older NAME.rbr stays as it was. Reopening the song then loads that old rack, turned on (`rack.active = true` in crates/orb-ui/src/rack_file.rs, about line 339). The rack's header also says "In bypass no file is written" (crates/orb-ui/src/masterrack.rs, about line 2038). The task-207 review found this.

## What to do

- `.rbr` version 3 stores whether the rack is on: a new key, for example `active = false`. A file without the key (v1, v2, or v3 written before this task) reads as on, as today. Keep the file's version at 3 unless the design gives a reason to raise it. Record the choice in docs.
- Saving a song (Save, Save As) writes NAME.rbr with the rack as it is, on or in bypass:
  - When the rack is in bypass AND equal to the default rack (`rack_file::default_rack()`, task-215) AND no NAME.rbr exists, write nothing, so a song that never used the rack gets no file.
  - When a NAME.rbr exists, always rewrite it, so it never holds an older state than the song.
- Opening a song with its NAME.rbr restores the rack and its on or bypass state from the file.
- Load .rbr and Save .rbr by hand: Save stores the state. Load turns the rack on, as presets do today (docs/master_rack.md section 2), unless the file says bypass. In that case it loads in bypass, and the status line says so.
- Update the header's text (masterrack.rs about 2038), docs/master_rack.md section 2 (the table, the rules and the "Preguntas abiertas" item about bypass) and docs/modular_rack.md 8.

## Constraints

- task-215 still holds: the start, File > New, a song without NAME.rbr and a broken NAME.rbr give the default rack (bypass).
- Export: with the rack in bypass, the export is the engine's sound, as today.
- No engine or player change.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 A song saved with the rack in bypass reopens in bypass with the same modules, audio and CV cables, trims and settings (test through the app's save and open paths)
- [x] #2 A song saved with the rack on reopens on, as today; a song that never used the rack (bypass, default rack, no NAME.rbr) gets no NAME.rbr (tests)
- [x] #3 An existing NAME.rbr is always rewritten when its song is saved, so it never holds an older state (test)
- [x] #4 .rbr files without the new key (v1, v2, earlier v3) load turned on, as before; Load .rbr by hand turns the rack on unless the file says bypass (tests)
- [x] #5 The rack header's text, docs/master_rack.md section 2 and docs/modular_rack.md 8 describe the new rule
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. rack_file: write root key active (v3, version stays 3); read it for v>=3, absent = on; loaded_message says 'in bypass'. 2. menu.rs save_rack_beside: write on or bypass; skip only if bypass && default rack && default trims && no NAME.rbr; existing file always rewritten. 3. Header text in masterrack.rs. 4. Docs master_rack.md s2 + s10, modular_rack.md 8. 5. Tests: rack_file unit tests and menu rack_tests round trip through save_to/open/Load .rbr.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-a4e0e052a3aa68080

Evidence: orb-ui lib tests 231 passed incl. new a_song_saved_in_bypass_reopens_in_bypass_with_its_rack, a_file_without_the_active_key_is_on. Version kept at 3: absent key reads on, so old files and v3 files stay valid; a v1/v2 file ignores the key. Skip rule also compares CV trims to default (trims live outside RackSettings).

Review round 1: renamed the rack_file test to the_file_has_a_format_a_version_and_the_active_key; added active to the v3 example and reflowed the long lines in docs/master_rack.md. Left as is (per review): a malformed active value reads silently as on (rack_file.rs:343); counting dropped values is task-221's scope.
<!-- SECTION:NOTES:END -->

## Comments

<!-- COMMENTS:BEGIN -->
author: @supervisor
created: 2026-12-18T00:36:34Z

---

Merged by @supervisor on 2026-12-17 after review (MERGE, round 2). Supervisor checks on 493a2e1: cargo test --no-fail-fast exit 0, 74 programs, 974 passed, 0 failed, 11 ignored; corpus_golden 4 passed; no_alloc 3 passed; clippy -D warnings clean; nightly fmt clean.

---
<!-- COMMENTS:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Branch worktree-agent-a4e0e052a3aa68080. The .rbr v3 now stores root key active (true/false; version stays 3; absent = on, v1/v2 ignore it). save_rack_beside (menu.rs) writes NAME.rbr on or in bypass; writes nothing only when bypass + default_rack + default trims + no NAME.rbr; an existing file is always rewritten. Opening a song restores the rack and its state; Load .rbr turns the rack on unless active=false (status says 'in bypass'); Save .rbr stores the state. Header text (masterrack.rs), docs/master_rack.md s2 and s10 and docs/modular_rack.md 8 updated. Tests: new menu::rack_tests::a_song_saved_in_bypass_reopens_in_bypass_with_its_rack (AC1-4 through save_to/open/Load/Save .rbr), rack_file tests a_file_without_the_active_key_is_on and the version/active writer test. cargo test --no-fail-fast: exit 0, 74 programs, 974 passed, 0 failed, 11 ignored; clippy and nightly fmt clean.
<!-- SECTION:FINAL_SUMMARY:END -->
