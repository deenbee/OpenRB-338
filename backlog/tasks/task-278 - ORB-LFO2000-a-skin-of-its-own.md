---
id: TASK-278
title: 'ORB-LFO2000: a skin of its own'
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-25T14:26:36Z'
labels:
  - ui
milestone: m-9
dependencies:
  - TASK-275
references:
  - crates/orb-ui/src/masterrack.rs
  - docs/master_rack.md
  - docs/third_party_modules.md
priority: low
type: enhancement
ordinal: 284000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The user, 2026-12-25: "me gustarai que el modulo del lfo tenga skin propios, dejar anotado para despues re diseñar mas que nada su skin propio, el resto queda igual de momento" (the LFO module should have its own skin; noted for later: redesign mostly its skin, the rest stays as it is for now). Start it when the user says so.

ORB-LFO2000 is drawn with the rack's common plate and follows the SKIN button. Give it a look of its own, as task-275 gave the four machine modules (own art in assets/ui, drawn whatever SKIN says; the user liked those: "Me gustan así").

- Only the look: background, lettering, the two LFO panels, wave displays, lights, and the knobs and buttons in the module's own style. The controls, their places, ranges, values, height, CV jacks, sound and the .rbr format stay as they are.
- The back keeps the rack's common look, with at most a small accent of the module's color, as the machine modules have.
- Every copy of the module has the same skin.
- Labels, values and lights read well at every zoom; the art is ours, vector, without logos or brand names; static parts are cached.
- The user chooses the style: before building, show two or three different proposals as 1x pictures of the whole module (for example an analog modular style, a dark laboratory instrument with green or cyan displays, a colored metal plate), and build the chosen one.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 The user chose the style from pictures of two or three proposals
- [ ] #2 ORB-LFO2000 has that look under the three SKIN choices, and its layout, controls, sound and files are unchanged (tests)
- [ ] #3 docs/master_rack.md and docs/rack/README.md are up to date, with the module's new picture, and 1x pictures of the front and back are given to the user before the merge
<!-- AC:END -->
