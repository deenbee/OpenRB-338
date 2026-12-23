---
id: TASK-258
title: 'Master Rack back: small arrows on each module to move it up or down'
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-23T00:01:40Z'
labels:
  - ui
milestone: m-9
dependencies:
  - TASK-207
  - TASK-208
references:
  - crates/orb-ui/src/masterrack/back.rs
  - crates/orb-ui/src/masterrack/column.rs
  - docs/master_rack.md
priority: medium
type: feature
ordinal: 265000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The user, 2026-12-22: "colocar unas flechas en la parte de atras del rack en cada modulo unas flechas pequeñas en el medio para subir o bajar el modulo" (small arrows in the middle of each module, on the back of the rack, to move it up or down).

Today a module is moved only from the front, by dragging its title (docs/master_rack.md, "Editar el rack arrastrando"; MasterRack::move_module in masterrack/column.rs). With the rack turned around there is no way to change the order.

What to build: on the back of every movable module's plate, a pair of small arrows, up and down, centered horizontally on the plate. A click moves the module one place up or down in the patch, through move_module, so the rule is the one of the drag: settings and CV cables stay, the audio cables are redone by the auto-route (a hand-made audio cable of that module is redone too), and the status bar says when a cable was skipped. The arrows sit where no jack, label, trim or serial plate is, on every kind of plate, and stay visible and clickable where a cable crosses them, without taking the clicks of the jacks. The header, meters, MASTER IN and MASTER OUT have none. The up arrow of the first movable module and the down arrow of the last are drawn off and do nothing. They follow the skin and the zoom, light up under the pointer and have a tooltip. While a cable or a module is in the hand they do nothing. After a click the view follows the module, so that clicking again keeps moving the same one.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Each movable module has the two arrows on its back, centered, at every skin and at 0.75x, 1x and 1.5x, overlapping no jack, label, trim or serial plate (a test over all kinds)
- [ ] #2 A click moves the module exactly one place; settings and CV cables are kept, the audio chain follows the new order, and the change reaches the player and marks the rack as a drag does (tests with real pointer events)
- [ ] #3 The first module's up arrow, the last one's down arrow, and all of them while something is held, do nothing; the fixed plates have none (tests)
- [ ] #4 Repeated clicks without moving the pointer keep moving the same module, the view following it (test)
- [ ] #5 The front of the rack and the dragging of jacks and cables are unchanged (tests)
- [ ] #6 docs/master_rack.md describes the arrows; a 1x screenshot of the back is given for the user
<!-- AC:END -->
