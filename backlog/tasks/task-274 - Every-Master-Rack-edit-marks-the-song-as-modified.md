---
id: TASK-274
title: Every Master Rack edit marks the song as modified
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-24T19:31:58Z'
labels:
  - ui
milestone: m-9
dependencies:
  - TASK-272
references:
  - crates/orb-ui/src/app.rs
  - crates/orb-ui/src/masterrack.rs
  - docs/master_rack.md
priority: medium
type: enhancement
ordinal: 279500
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The user decided on 2026-12-24 (task-272, option 1) that every change of the Master Rack marks the song as modified, so that closing the app, File > New or opening another song asks to save first. Today only a cable's color does (MasterRack::recolored, app.rs, task-260); a knob, a switch, a cable, a module or a preset is sent to the player (App::send_rack) without setting doc.modified, and the change is lost silently although Save writes it to NAME.rbr.

What to build:
- What marks it: everything that Save would write to the .rbr. Knobs, switches, POWER, presets of the rack and of a module, Load .rbr, modules added, moved or removed, audio and CV cables, trims, colors.
- What does not: what is only a view or a setting (skin, zoom, FLIP RACK, CABLES ANIM, the module column, the meter's VIEW if it is not in the .rbr, the EQ band chosen, STORE of a user preset), a control moved by an LFO (the setting itself does not change), and a knob turned and left at the value it had, if that comes for free.
- Opening a song, File > New and Save leave it unmodified, also when a song's rack is loaded, migrated from an old version or reset to the default. No question must appear for a song that was only opened and played.
- Prefer comparing the rack with the one last saved or loaded, or one single place that every edit goes through, over a mark at every control, so that a control added later cannot be forgotten.
- Keep it cheap: no serialization per frame.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Each kind of rack edit in the list marks the song as modified and closing asks to save; each view-only action does not (tests)
- [ ] #2 Opening a song with or without a .rbr (each older version too), File > New, Save and playing with an LFO patched leave the song unmodified (tests)
- [ ] #3 A test fails when a new parameter or edit of the rack does not mark the song
- [ ] #4 The player gets the same messages as before; docs/master_rack.md and docs/ui_spec.md say what asks to save
<!-- AC:END -->
