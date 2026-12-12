---
id: TASK-210
title: 'Master Rack UI: screws stop when tightened clockwise'
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-12T22:46:52Z'
labels:
  - ui
milestone: m-5
dependencies: []
references:
  - crates/orb-ui/src/masterrack.rs
  - docs/master_rack.md
priority: low
type: enhancement
ordinal: 214600
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why

The user asked (2026-12-12) that the Master Rack's turnable screws stop when turned clockwise past a limit, as if the screw were tightened, instead of spinning freely in both directions.

## Context

- The screws are a hidden detail of the rack (docs/master_rack.md section 5, "Tornillos"): four per plate, Phillips or slotted (`screw_head`), turned by dragging up (clockwise) or down (counterclockwise); let go while turning, a screw keeps spinning and slows with exponential friction (`ScrewTurn` in `crates/orb-ui/src/masterrack.rs`, `SCREW_TURN_PER_POINT`, `SCREW_FRICTION`). Each starts at an angle derived from its id (`ScrewTurn::start`). Nothing is saved.
- Today `ScrewTurn::step` adds the drag or the spin to `angle` with no bound.

## Scope (supervisor's proposal; the user can adjust it)

- Each screw has a tight position: it starts there (the screws hold the plates), at its id-derived angle.
- Counterclockwise it loosens freely, as today.
- Clockwise it turns back until it reaches the tight position and stops there: a drag past it does not turn it further, apart from a small elastic give of a few degrees that springs back when released; a free spin that reaches it stops dead (no rebound past the limit).
- Still nothing saved, no cursor change.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 A screw starts at its tight position; dragging it clockwise there turns it at most a small elastic give that springs back on release (unit test of ScrewTurn::step)
- [ ] #2 Loosened counterclockwise, it turns back clockwise only until the tight position (unit test)
- [ ] #3 A free spin clockwise stops dead at the tight position with no rebound past it; counterclockwise spin is unchanged (unit test)
- [ ] #4 docs/master_rack.md section 5 (Tornillos) describes the limit
<!-- AC:END -->
