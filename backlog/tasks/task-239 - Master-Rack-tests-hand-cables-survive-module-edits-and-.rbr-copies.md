---
id: TASK-239
title: 'Master Rack tests: hand cables survive module edits and .rbr copies'
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-20T14:32:43Z'
labels:
  - ui
  - tests
milestone: m-9
dependencies: []
references:
  - docs/modular_rack.md
  - crates/orb-ui/src/masterrack/patch.rs
priority: low
type: task
ordinal: 246000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why
The task-208 review (2026-12-20) found two untested paths of hand-made audio cables, and two doc and look nits. The engine already skips taken ports in auto-route (crates/orb-engine/src/master_rack/patch.rs insert/auto_route), so the tests are expected to pass; they guard it.

## What to do
- A headless test: cable by hand (real pointer drags as in masterrack.rs a_splitter_feeds_two_modules_into_the_mixer_by_dragging), then insert, move and remove a module through the column; the hand cables that do not touch the removed module stay as they were.
- A .rbr round trip with copies (two ORB-EQ1, eq#2 cabled by hand), with File > New in between and the bypass state on: the patch, the copies' params and bypass come back equal.
- docs/master_rack.md ~615-621: the CV INPUT paragraph still counts the Mixer among the 78-point plates (it is 150 now, plate.rs ~98), and fix the broken wrap of the task-208 line.
- patch.rs cables_ui audio branch (~1043-1050): a cable held from an input takes the color of its source output once dropped; draw it the same while held.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 The module-edit test passes and checks every surviving hand cable
- [ ] #2 The copies round trip test passes, File > New in between, bypass on
- [ ] #3 docs/master_rack.md CV INPUT paragraph corrected
- [ ] #4 A cable held from an input is drawn in the color it gets when dropped
<!-- AC:END -->
