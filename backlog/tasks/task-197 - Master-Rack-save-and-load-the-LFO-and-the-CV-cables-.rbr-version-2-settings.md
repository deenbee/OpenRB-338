---
id: TASK-197
title: >-
  Master Rack: save and load the LFO and the CV cables (.rbr version 2,
  settings)
status: Done
assignee:
  - '@agent-worker'
created_date: '2026-12-08T23:04:13Z'
updated_date: '2026-12-11T01:56:11Z'
labels:
  - ui
milestone: m-8
dependencies:
  - TASK-194
references:
  - crates/orb-ui/src/rack_file.rs
  - crates/orb-ui/src/settings.rs
  - docs/master_rack.md
priority: medium
type: feature
ordinal: 211000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why

The LFO unit's settings, the cables and the trims must be saved and loaded with the rest of the rack, in the `.rbr` next to the song and in the app's settings, without breaking older files.

## Context

- crates/orb-ui/src/rack_file.rs writes and reads the `.rbr` (TOML, `format = "OpenRB-F38 Master Rack"`, `version = 1`); the reader starts from defaults, clamps each number to its control's range and rejects a newer version with a message.
- crates/orb-ui/src/settings.rs keeps the rack between runs; crates/orb-ui/tests/settings.rs tests it.
- The parameter ids are task-193's stable string keys; the settings are task-194's `LfoSettings` and `cables`.

## Scope

- `.rbr` version 2: an `lfo` table and an array of `[[cv]]` tables (`from = "lfo1.out1"`, `to = "eq.band3.freq"`, `trim = 0.5`). A version 1 file loads with the LFO off and no cables. A cable with an unknown id, a duplicate input or output, or an out-of-range trim is dropped (trim clamped) and the status bar says how many were dropped.
- The app's settings save and restore the same.
- docs/master_rack.md section 2: the version 2 layout.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 A rack with LFO settings and cables survives writing and reading the .rbr (a test) and the app's settings (a test in crates/orb-ui/tests/settings.rs)
- [x] #2 A version 1 file loads with the LFO off and no cables (a test)
- [x] #3 Cables with an unknown id, a duplicate jack or an out-of-range trim are dropped or clamped and counted in the status message (a test)
- [x] #4 docs/master_rack.md section 2 describes version 2
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. rack_file.rs: version 2 (lfo table, [[cv]] array), public helpers lfo_to_table/lfo_from_table/cables_to_value/cables_from_value, CableReport (dropped/clamped) and read_report/from_text_report; v1 loads with both LFOs off and no cables.
2. menu.rs: the status message of a loaded preset adds the report note.
3. settings.rs: rack_lfo table and rack_cv array in ui.toml reusing the helpers; app.rs restores them into the rack at start and saves on change.
4. Tests in rack_file.rs and tests/settings.rs; docs/master_rack.md section 2.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-af050aea33509de32

Implementation: rack_file.rs version 2 (lfo table, [[cv]] array; helpers lfo_to_table/lfo_from_table/cables_to_value/cables_from_value; CableReport; from_text_report/read_report/loaded_message). menu.rs shows the report in the status message. settings.rs stores rack_lfo (table) and rack_cv (array) in ui.toml with the same helpers; app.rs restores them into the rack at start and saves them on change (when the pointer is up).
Finding: the task context says settings.rs keeps the rack between runs, but before this task it kept only the rack UI prefs (texture, zoom, cable anim), not the rack settings. So rack_lfo/rack_cv are the only rack state in ui.toml; whole-rack persistence is not added (not in scope).
Decision in v1 files: both LFOs get on=false (LfoSettings default is on=true). A v2 file without the lfo table keeps defaults.
Output keys already existed (CvOutput::key, task-194); documented in docs/master_rack.md section 2.

Verification: cargo test (workspace) all pass; orb-ui lib 164 pass, tests/settings 9 pass (after the clippy fix: manual let version = match); clippy --all-targets -D warnings clean; nightly fmt --check clean; corpus_golden 4 pass in 1.9 s (engine untouched; it likely skipped the ISO-gated songs, ORB_CD_ISO unset here). Main still at 5e1ac4c, no rebase needed.

Review round 1 (send back): (1) a v2 file or settings without the lfo table now leaves both LFOs off (rack_file::lfo_off, also the Settings default); with the table a missing key keeps on=true; tests and docs updated. (2) the 101-column literal split; no changed line over 100 columns. (3) docs section 2 and Settings say ui.toml restores only the LFO and cables, not the rest of the rack, so restored cables act on the rack's current units (accepted by the supervisor for now).
<!-- SECTION:NOTES:END -->

## Comments

<!-- COMMENTS:BEGIN -->
author: @supervisor
created: 2026-12-11T01:56:11Z

---

Merged by @supervisor on 2026-12-10 after review round 1 (send back: LFOs on when a v2 file has no lfo table, a 101-column line; both fixed) and the reviewer's merge verdict on 00afc00. Accepted: ui.toml restores only the LFO and the cables. Supervisor run on the combined tree with task-195 on top: cargo test 868 passed, 0 failed; corpus_golden 4 passed; clippy and nightly fmt clean.

---
<!-- COMMENTS:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
.rbr version 2 (lfo table + [[cv]] array, output keys lfo1.out1..sum); a v1 file, or a v2 file without the lfo table, loads with both LFOs off; bad cables dropped/clamped and counted in the status message (CableReport, loaded_message); ui.toml stores rack_lfo/rack_cv and the app restores/saves them (no rack_lfo table: LFOs off). ui.toml restores ONLY the LFO and the cables, not the rest of the rack, so restored cables act on the rack's current units (accepted by the supervisor for now). Tests in rack_file.rs and tests/settings.rs; docs/master_rack.md section 2. Review round 1 fixed. Branch worktree-agent-af050aea33509de32, one commit.
<!-- SECTION:FINAL_SUMMARY:END -->
