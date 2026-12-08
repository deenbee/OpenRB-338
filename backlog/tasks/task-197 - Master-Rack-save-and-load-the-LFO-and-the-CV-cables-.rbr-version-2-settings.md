---
id: TASK-197
title: >-
  Master Rack: save and load the LFO and the CV cables (.rbr version 2,
  settings)
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-08T23:04:13Z'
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
- [ ] #1 A rack with LFO settings and cables survives writing and reading the .rbr (a test) and the app's settings (a test in crates/orb-ui/tests/settings.rs)
- [ ] #2 A version 1 file loads with the LFO off and no cables (a test)
- [ ] #3 Cables with an unknown id, a duplicate jack or an out-of-range trim are dropped or clamped and counted in the status message (a test)
- [ ] #4 docs/master_rack.md section 2 describes version 2
<!-- AC:END -->
