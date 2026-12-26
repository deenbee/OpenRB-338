---
id: TASK-282
title: >-
  Master Rack back: the rack scrolls by itself while a cable is dragged near its
  top or bottom
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-26T18:40:48Z'
labels:
  - ui
milestone: m-9
dependencies: []
priority: medium
type: enhancement
ordinal: 287000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The user, 2026-12-26: "otro detalle al arrastrar los cables hacia arriba o abajo el rack debe tener un autosroll suave no muy rapido".

Today a held MODULE scrolls the rack near the top and bottom of the view (column.rs, the function before line 182, scroll_with_delta_animation), but a held CABLE (cv.grab in masterrack/patch.rs, audio and CV) does not, so a jack outside the view cannot be reached without the wheel. Use one shared rule for both: the speed grows gently from zero at the inner edge of a band to a moderate maximum at the view's edge, in points per second (from the frame's time step, not per frame), the same at every zoom and frame rate. Beyond the edge it keeps the maximum.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Holding an audio or a CV cable near the top or bottom edge scrolls the back of the rack that way, smoothly, and stops when the pointer leaves the band, the cable is dropped or Escape is pressed (tests)
- [ ] #2 The speed starts at zero and grows to a moderate maximum, given in the notes, and is the same at 30, 60 and 144 frames per second (test)
- [ ] #3 The end of the held cable stays under the pointer while the rack scrolls, and it can be dropped on a jack that was out of view (test)
- [ ] #4 It stops at the ends of the rack, and nothing scrolls while no cable or module is held
- [ ] #5 Dragging a module scrolls by the same rule, and docs/master_rack.md says so
<!-- AC:END -->
