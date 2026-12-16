---
id: TASK-216
title: 'Decide: the order of the Master Rack''s fixed plates'
status: Done
assignee:
  - '@pingw33n'
created_date: '2026-12-16T02:14:10Z'
updated_date: '2026-12-16T02:14:18Z'
labels:
  - decision
  - ui
milestone: m-9
dependencies: []
references:
  - docs/modular_rack.md
  - crates/orb-ui/src/masterrack.rs
priority: low
type: spike
ordinal: 226000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Context (task-207 review round 1): task-201 lists the fixed plates as header, MASTER IN, meters, MASTER OUT. Today's rack and task-207's branch have the meters above MASTER IN.

Options:
A. Header, meters, MASTER IN, then the modules, as today: the input sits next to the first module.
B. Header, MASTER IN, meters, then the modules, as task-201 is written.

Only the position of the plates changes, not the sound. Recommendation: A.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 The user chose an option
<!-- AC:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Decided by @pingw33n on 2026-12-15: option A. The meters stay above MASTER IN, as in today's rack; this refines the plate order written in task-201. Applied by task-207.
<!-- SECTION:FINAL_SUMMARY:END -->
