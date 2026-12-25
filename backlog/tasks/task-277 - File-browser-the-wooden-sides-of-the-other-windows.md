---
id: TASK-277
title: 'File browser: the wooden sides of the other windows'
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-25T13:55:08Z'
labels:
  - ui
milestone: m-5
dependencies:
  - TASK-273
references:
  - crates/orb-ui/src/wood.rs
  - crates/orb-ui/src/browser.rs
  - docs/ui_spec.md
priority: low
type: enhancement
ordinal: 283000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The user, 2026-12-25: "ahora el gestor de archivos me gustaria agregar el diseño de las maderas en los laterales como las otras ventanas, eso puede quedar para lo ultimo" (the file browser should have the wooden sides that the other windows have; it can be left for last).

The file browser (crates/orb-ui/src/browser.rs, a modal inside the main window, made fuller by task-273) is a plain slate box. The app's other windows have a wooden strip down the left and the right side, drawn by crates/orb-ui/src/wood.rs in the wood chosen under Options (setting wood_border). Reuse that code for the four modes of the browser: Open, Save, Export and Choose mod.

The strips are added outside the present content, which keeps its width; the window still fits the smallest app window, and the strips follow its height when the user resizes it. The resize corner, the close by click outside and the remembered size keep working. Start it after task-273 is joined.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Open, Save, Export and Choose mod have the wooden sides, in the wood chosen under Options, and change with it while open (tests)
- [ ] #2 The content keeps its room, the window fits the smallest app window, and resizing and the remembered size work as before (tests)
- [ ] #3 docs/ui_spec.md section 17 says it, and a 1x picture is given to the user before the merge
<!-- AC:END -->
