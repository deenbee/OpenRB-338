---
id: TASK-196
title: 'Master Rack UI: CV jacks with trims on the back and drag-and-drop cables'
status: To Do
assignee:
  - '@agent-complex'
created_date: '2026-12-08T23:04:09Z'
updated_date: '2026-12-08T23:09:52Z'
labels:
  - ui
milestone: m-8
dependencies:
  - TASK-194
  - TASK-195
references:
  - crates/orb-ui/src/masterrack/back.rs
  - docs/master_rack.md
priority: medium
type: feature
ordinal: 210000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why

The cables are patched on the back of the rack: the user drags a cable from an LFO CV output to the CV input of any control on the back of any unit, and sets the input's gain with a small trim knob next to the jack, the way hardware-style software racks work. This is the core of m-8's interaction.

## Context

- crates/orb-ui/src/masterrack/back.rs draws the rear plates, the audio jacks (`groups`, `jack_pos`) and the fixed audio cables with their sag and swing (`cable`, `cable_swing`, CABLES ANIM).
- The controls per unit and their labels come from the parameter registry (task-193); the cables and trims are `MasterRackSettings::cables` (task-194). Changing a cable or a trim sends the settings to the player like any knob.
- The back plates must follow the TEXTURE switch (OFF, 1, 2) and the zoom like the front.

## Scope

- On each unit's rear plate, a CV INPUT section: one small jack per control of the unit with its label and a small trim knob (-100 to +100 %) beside it, laid out in rows; plates grow taller where needed (the front and the back keep the same heights).
- The LFO unit's rear plate: its CV outputs (per LFO four normal and four inverted, and the 1+2 sum, as task-191 decided), no audio jacks, labeled CV.
- Dragging: press on a free output or input jack and drag; a loose cable follows the pointer with the same sag; valid jacks light up; drop on a valid free jack connects. Dragging a connected cable's end moves it; dropping it on nothing removes it. Right-click on a jack: Disconnect. One cable per jack.
- CV cables get their own colors (cycling per new cable), drawn over the audio cables, with the same swing.
- Hover on a CV jack shows the control it drives and its trim (`CV into EQ band 3 freq, trim +50%`).
- Undo: a cable change is one step of the rack's undo if the rack has one, else none (note which in the task).
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Every unit's rear plate has one CV jack with a label and a trim knob per control of the registry; the LFO plate has its CV outputs and no audio jacks; all follow TEXTURE OFF, 1, 2 and the zoom
- [ ] #2 A cable is created by dragging from an output to an input (or back), moved by dragging an end, and removed by dropping it on nothing or with Disconnect; one cable per jack is enforced
- [ ] #3 Each change reaches the player at once and the modulation is audible; the trim knob scales it, negative trims invert it
- [ ] #4 CV cables have their own colors, sag and swing like the audio cables, and hover shows the target and trim
- [ ] #5 docs/master_rack.md describes patching
<!-- AC:END -->
