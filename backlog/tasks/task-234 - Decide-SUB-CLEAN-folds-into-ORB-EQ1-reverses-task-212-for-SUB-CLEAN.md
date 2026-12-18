---
id: TASK-234
title: 'Decide: SUB CLEAN folds into ORB-EQ1 (reverses task-212 for SUB CLEAN)'
status: Done
assignee:
  - '@pingw33n'
created_date: '2026-12-18T23:52:11Z'
updated_date: '2026-12-18T23:52:32Z'
labels:
  - decision
  - engine
  - ui
milestone: m-9
dependencies: []
priority: medium
type: spike
ordinal: 243000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Context
task-212 (decided 2026-12-12, option A) split the old input plate: the input trim went to MASTER IN, and SUB CLEAN and STEREO became two small modules of their own, movable and copyable. On 2026-12-18 the user asked to fold SUB CLEAN into the EQ module and remove the SUB CLEAN module, which exists only for that one filter ("el sub clean integrarlo al modulo del equalizador, y eliminar ese modulo que solo es para eso").

## Decision
SUB CLEAN (the 24 dB/oct infrasonic high-pass, its ON switch and cutoff) becomes a stage at the input of ORB-EQ1, on the EQ's plate. Each EQ copy has its own. The SUB CLEAN module kind is removed. STEREO stays its own module. This reverses task-212 for SUB CLEAN only. The default patch keeps its sound, because SUB CLEAN already sits right before the EQ in the default order.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 The user decided
<!-- AC:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Decided by @pingw33n on 2026-12-18: SUB CLEAN becomes a stage at the input of ORB-EQ1 (one per EQ copy) and the SUB CLEAN module is removed; STEREO stays its own module. Reverses task-212 for SUB CLEAN only. Applied by task-235.
<!-- SECTION:FINAL_SUMMARY:END -->
