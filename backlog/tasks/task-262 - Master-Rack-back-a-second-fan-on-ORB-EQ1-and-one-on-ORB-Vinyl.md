---
id: TASK-262
title: 'Master Rack back: a second fan on ORB-EQ1 and one on ORB-Vinyl'
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-23T00:32:36Z'
updated_date: '2026-12-23T00:34:10Z'
labels:
  - ui
milestone: m-9
dependencies:
  - TASK-258
references:
  - crates/orb-ui/src/masterrack/back.rs
  - docs/master_rack.md
priority: medium
type: enhancement
ordinal: 269000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The user, 2026-12-22: "al equalizador agrega una turbina igual al costado de la otra y al vinyl simulator tambien" (add to the equalizer a fan like the one it has, beside it, and to the vinyl simulator too).

On the back of the rack, ORB-EQ1 has one cooling fan at the left (back.rs, fan). Add a second one, the same size, right beside it. ORB-Vinyl's back has no fan: give it one, at the same place and size as the EQ's first (read as one fan; the supervisor tells the user, who can ask for two). They turn as the present one does (its angle, when it stops), the two of the EQ not in step so that they look like two motors, and their four corner screws turn with the mouse like the others: each fan's screws need ids of their own, also between copies of a module. No jack, label, trim, arrow or serial plate is covered and no plate height changes.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 ORB-EQ1 has two equal fans side by side and ORB-Vinyl one, on every copy, skin and zoom, clear of jacks, labels, trims, arrows and serial plates (test)
- [ ] #2 Each fan turns and stops under the same conditions as today's, and its screws have their own ids and turn one by one (test)
- [ ] #3 No other back changes; docs/master_rack.md names the fans; a 1x screenshot is given for the user
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
The user, 2026-12-22, confirmed: "mejor dicho una turbina sola para el vinyl simulator" (one fan only for the vinyl simulator).
<!-- SECTION:NOTES:END -->
