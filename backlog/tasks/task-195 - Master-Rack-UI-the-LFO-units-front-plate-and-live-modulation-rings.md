---
id: TASK-195
title: 'Master Rack UI: the LFO unit''s front plate and live modulation rings'
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-08T23:04:06Z'
updated_date: '2026-12-08T23:09:53Z'
labels:
  - ui
milestone: m-8
dependencies:
  - TASK-194
references:
  - crates/orb-ui/src/masterrack.rs
  - crates/orb-ui/src/masterrack/rotary.rs
  - docs/master_rack.md
priority: medium
type: feature
ordinal: 209000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why

The LFO unit needs its front plate in the Master Rack window, drawn like the other units with OpenRB's plate textures, and the front knobs of every unit need to show when a control is being modulated.

## Context

- Units are drawn by `rack_ui` in crates/orb-ui/src/masterrack.rs with `knob()`, LED switches and the plate drawn after the TEXTURE switch (OFF, 1 the panel's grain, 2 the desk's texture); ORB-Rotary and ORB-ClassComp have their own files in crates/orb-ui/src/masterrack/ and are the model.
- The controls are task-191's final summary; the engine side is task-194 (`LfoSettings`, the meters with the LFO outputs and the effective values).
- The user's screenshot of a commercial device is only an example; the art is our own: no copy of its panel layout, colors, names or graphics.
- The back plates have fixed heights per unit (`back::UNITS`, `DEFAULT_HEIGHTS`); a new unit changes those.

## Scope

- `masterrack/lfo.rs`: the ORB-LFO2000 plate with the two LFO sections and the cross knob between them, the waveform selector (up/down buttons and a waveform display), ON/OFF and SYNC switches, a rate LED per LFO that blinks with its output, a tooltip on every knob with its value (`LFO2 to LFO1 Rate: 0%`).
- The rate knob shows Hz, or the tempo division when SYNC is on.
- Every modulated knob on any unit shows the live effective value (a thin ring or a second pointer) from the meters, and its tooltip says which LFO output drives it.
- Factory presets keep the LFO off.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 The LFO plate draws in TEXTURE OFF, 1 and 2 and at every zoom, with exactly task-191's controls, each with a value tooltip
- [ ] #2 Each LFO's LED follows its output; the rate knob shows Hz or the tempo division with SYNC
- [ ] #3 A modulated knob on any unit shows its live effective value and its tooltip names the LFO output driving it
- [ ] #4 Factory presets leave the LFO off; the front and back unit heights stay matched
<!-- AC:END -->
