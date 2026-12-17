---
id: TASK-222
title: 'Master Rack UI: remove the ORB COMP 1 tape from ORB-ClassComp''s front'
status: To Do
assignee:
  - '@agent-chore'
created_date: '2026-12-17T23:46:36Z'
labels:
  - ui
milestone: m-9
dependencies: []
references:
  - crates/orb-ui/src/masterrack/classcomp.rs
priority: low
type: enhancement
ordinal: 232000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The user (2026-12-17) does not like the white tape label "ORB COMP 1" on ORB-ClassComp's front and asked to remove it.

It is drawn in scribble_strip (crates/orb-ui/src/masterrack/classcomp.rs, about lines 86-113): after the "ClassComp" name and the two "STEREO COMPRESSOR" / "WITH SIDECHAIN" lines, a 104 x 22 point rect with a shadow, a light fill and the monospace text "ORB COMP 1". Remove the shadow, the fill and the text. Keep the plate's layout: the other controls must not move, so keep the allocated space (or an equal ui.add_space) and keep the 6.0 spacing above it. The module comment at line 2 calls the section "the scribble strip"; reword it to match (for example "the unit's name"). Rename the function if its name no longer fits.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 ORB-ClassComp's front no longer draws the ORB COMP 1 tape (no rect, no shadow, no text); grep finds no "ORB COMP 1" in crates/
- [ ] #2 The other controls of the plate keep their positions (the plate's size and the knobs' rects are unchanged; test or measured in notes)
- [ ] #3 cargo test -p orb-ui passes; clippy -D warnings and nightly fmt --check are clean
<!-- AC:END -->
