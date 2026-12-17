---
id: TASK-220
title: 'Master Rack: a song saved in bypass reopens in bypass with its rack'
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-17T23:41:21Z'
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
- [ ] #1 A song saved with the rack in bypass reopens in bypass with the same modules, audio and CV cables, trims and settings (test through the app's save and open paths)
- [ ] #2 A song saved with the rack on reopens on, as today; a song that never used the rack (bypass, default rack, no NAME.rbr) gets no NAME.rbr (tests)
- [ ] #3 An existing NAME.rbr is always rewritten when its song is saved, so it never holds an older state (test)
- [ ] #4 .rbr files without the new key (v1, v2, earlier v3) load turned on, as before; Load .rbr by hand turns the rack on unless the file says bypass (tests)
- [ ] #5 The rack header's text, docs/master_rack.md section 2 and docs/modular_rack.md 8 describe the new rule
<!-- AC:END -->
