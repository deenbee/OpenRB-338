---
id: TASK-206
title: 'Master Rack: save and load the modular patch (.rbr version 3, settings)'
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-12T22:41:51Z'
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

The modular patch (task-204) with instance keys (task-205) must be saved and loaded: in the `.rbr` rack preset files and in the app settings (ui.toml), and the factory presets must become patches. Per task-201 the current rack is the default patch, so every existing `.rbr` (v1 and v2) and ui.toml must open as that patch and sound the same.

## Context

- Design: `docs/modular_rack.md` (task-202) section 8.
- Today: `crates/orb-ui/src/rack_file.rs` (.rbr v1 and v2, TOML, `lfo` table, `[[cv]]`, `[cv_trim]`, the drop and clamp counting in `CableReport`), `crates/orb-ui/src/settings.rs` (`rack_*` keys in ui.toml), the factory presets in `crates/orb-ui/src/masterrack.rs`, docs/master_rack.md section 2.

## Scope

- `.rbr` version 3: modules (kind, instance, position, settings), audio cables, CV cables and trims per instance.
- ui.toml stores the same patch.
- Loading v1 and v2 builds the default patch with their settings; bad entries are dropped and counted the way v2 does.
- Factory presets expressed as patches (the default patch with their settings).
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 A .rbr version 3 round-trips a patch with copies, audio cables, a splitter and a mixer, CV cables and trims (test)
- [ ] #2 Every .rbr v1 and v2 file and the committed test presets load as the default patch with their settings, and render the same samples as before m-9 (test)
- [ ] #3 ui.toml stores and restores the patch; a ui.toml from before m-9 loads as the default patch (test)
- [ ] #4 The factory presets are patches and load as before; bad entries are dropped or clamped and counted as in v2
- [ ] #5 docs/master_rack.md section 2 documents version 3
<!-- AC:END -->
