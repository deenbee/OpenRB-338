---
id: TASK-260
title: 'Master Rack back: right click on a cable to choose its color (8 colors)'
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-23T00:14:27Z'
labels:
  - ui
milestone: m-9
dependencies:
  - TASK-259
references:
  - crates/orb-ui/src/masterrack/patch.rs
  - crates/orb-ui/src/masterrack/back.rs
  - crates/orb-ui/src/rack_file.rs
  - docs/master_rack.md
priority: medium
type: feature
ordinal: 267000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The user, 2026-12-22: "si se hace click derechos sobre los cables se pueden cambiar de color, al menos hacer 8 colores diferentes de cables" (a right click on a cable lets the user change its color, at least 8 different colors).

Today only the jacks take a right click (Disconnect, masterrack/patch.rs), the cable itself takes none. A CV cable gets the next of the 8 CV_COLORS and keeps it while plugged, also when an end is moved; the color is not saved. An audio cable, automatic or by hand, has the color of the module it leaves (back::audio_color, WIRE_COLORS, the R lead a little darker).

What to build:
- A right click on any cable, audio or CV, opens a menu at the pointer: 8 named color swatches with the present one marked, Automatic (what it does today), and Disconnect. A right click on a jack with a cable has the same color choice beside its Disconnect.
- The hit test follows the drawn curve, with its swing, at every zoom, within a few pixels; where cables cross, the one drawn on top wins; a jack, a knob or an arrow (task-258) under the pointer wins over a cable. The cable under the pointer is lit a little, so that the user sees which one the click takes. A left click or drag on a cable does nothing new.
- One set of 8 colors for both kinds, easy to tell apart on every skin and from the red of a refused loop (LOOP_RED). The two leads of a stereo audio cable change together, R a little darker as today.
- A color the user chose belongs to that cable: it stays when an end or a module is moved, and goes when the cable is pulled out, or when the auto-route puts another in its place.
- It is saved with the rack in the .rbr (which goes with the song): an optional color by name on the cable. Files without it open as today and the older reader ignores unknown keys, so check that and keep the version if it holds. STORE and the presets keep it too. An unknown name is read as automatic. A change of color marks the song as modified, as another rack edit does, but does not disturb the audio: no new plan is sent to the player for it.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 A right click on a CV cable and on an audio cable opens the menu and the chosen color is drawn at once, both leads for audio (tests with real pointer events, at 0.75x, 1x and 1.5x)
- [ ] #2 Hit test: crossing cables give the one on top; jacks, trims and arrows win; a right click away from every cable opens nothing (tests)
- [ ] #3 The color stays when an end or a module is moved, and is gone after the cable is pulled out; Automatic brings back today's color (tests)
- [ ] #4 Saved in and read from the .rbr with the song, and by STORE; older files open as before; an unknown name is automatic (tests); the audio is not touched by a color change (test)
- [ ] #5 docs/master_rack.md describes the menu, the colors and the key; a 1x screenshot with the menu open and several colors is given for the user
<!-- AC:END -->
