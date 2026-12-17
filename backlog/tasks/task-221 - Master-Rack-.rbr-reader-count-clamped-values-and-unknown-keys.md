---
id: TASK-221
title: 'Master Rack .rbr reader: count clamped values and unknown keys'
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-17T23:41:34Z'
labels:
  - ui
milestone: m-9
dependencies:
  - TASK-220
references:
  - crates/orb-ui/src/rack_file.rs
priority: low
type: enhancement
ordinal: 231000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
From the task-207 review (2026-12-17, non-blocking). The .rbr reader reports dropped modules, audio cables, CV cables and trims in CableReport, but some bad entries change silently:
- Reader::num (rack_file.rs, about line 1028) clamps out-of-range numbers without counting them.
- Reader::flag (about line 1039) ignores values of the wrong type.
- Unknown table keys (a module key such as eq#5, or a typo) are skipped: the loop about line 327 counts only keys that parse as a movable module.

Also from the same review:
- apply_rack (crates/orb-ui/src/masterrack.rs, about line 247) keeps the EQ band selection (eq_band) of the previous rack, which is cosmetic.
- The module column's picture cache (crates/orb-ui/src/masterrack/column.rs, about lines 425-490) is tested only with the Grain skin at zoom 1.0.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Clamped numbers, wrong types and unknown keys are counted in CableReport and named in the status line (tests)
- [ ] #2 apply_rack resets the EQ band selection (test)
- [ ] #3 The column's picture cache is tested with every skin and at 0.75x and 1.5x zoom
<!-- AC:END -->
