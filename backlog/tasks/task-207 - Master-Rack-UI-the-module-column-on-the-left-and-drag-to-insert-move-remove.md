---
id: TASK-207
title: 'Master Rack UI: the module column on the left and drag to insert, move, remove'
status: To Do
assignee:
  - '@agent-complex'
created_date: '2026-12-12T22:41:57Z'
updated_date: '2026-12-12T22:59:54Z'
labels:
  - ui
milestone: m-9
dependencies:
  - TASK-205
  - TASK-212
references:
  - docs/modular_rack.md
  - crates/orb-ui/src/masterrack.rs
  - crates/orb-ui/src/masterrack/back.rs
priority: medium
type: feature
ordinal: 221000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why

The user's layout for the modular rack (task-201 item 5): the rack keeps its size and look, and a module column on its **left** lists the available modules to drag into the rack. This task builds that column and the front-side editing of the patch (insert, move, remove); audio cables on the back are task-208.

## Context

- Design: `docs/modular_rack.md` (task-202) sections 3, 4 (auto-route on insert, move, remove).
- The window: `crates/orb-ui/src/masterrack.rs` (fixed width `WINDOW_W` 960, plates, skins and TEXTURE OFF/1/2, wood sides, screws), docs/master_rack.md section 5. The back view `masterrack/back.rs` assumes a fixed list of 12 units (`UNITS`, `DEFAULT_HEIGHTS`, `LFO_UNIT`); it must follow the patch's list.
- Engine operations for insert, move and remove come from task-204; instance labels (e.g. "ORB-EQ1 #2") from task-205.

## Scope

- The module column on the left: each available module with its name and a small picture of its front, in the rack's skin and texture; a show/hide toggle; the window widens by the column's width only while it is shown.
- Drag from the column into the rack, dropping between two modules to insert there (auto-routed); drag a module inside the rack to move it; drag it back to the column or use a Remove action to take it out. Fixed modules (header, MASTER IN, meters, MASTER OUT) cannot be moved or removed.
- The copy limits (4 per kind, 24 total) shown in the column (a kind at its limit cannot be dragged).
- The front and the back stay aligned for any patch.

## From the design (task-202)

- The fixed order (docs/modular_rack.md 2.1): header, METERS, MASTER IN, the movable modules, MASTER OUT.
- The input plate follows the user's choice in task-212 (option A: SUB CLEAN and STEREO plates, the input trim on MASTER IN).
- Labels for copies (ORB-EQ1 #2) and the METERS plate showing COMP and LIMIT of the lowest-numbered instance (1.5).
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 A show/hide control opens the module column on the left of the rack; the window widens by the column only while it is shown, and the rack keeps its size and look
- [ ] #2 Each module kind in the column shows its name and a small picture of its front in the current skin and texture; a kind at its copy limit cannot be dragged
- [ ] #3 Dragging a module into the rack inserts it between the two modules where it is dropped, auto-routed; dragging inside the rack moves it; dragging it to the column or Remove takes it out; fixed modules cannot be moved or removed (headless egui tests with real pointer drags)
- [ ] #4 The back view follows the patch's module list for any patch (no fixed UNITS list), with fronts and backs aligned (test)
- [ ] #5 docs/master_rack.md section 5 describes the column and the editing
<!-- AC:END -->
