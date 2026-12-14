---
id: TASK-210
title: 'Master Rack UI: screws stop when tightened clockwise'
status: Done
assignee:
  - '@agent-worker'
created_date: '2026-12-12T22:46:52Z'
updated_date: '2026-12-14T22:13:22Z'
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
- [x] #1 A screw starts at its tight position; dragging it clockwise there turns it at most a small elastic give that springs back on release (unit test of ScrewTurn::step)
- [x] #2 Loosened counterclockwise, it turns back clockwise only until the tight position (unit test)
- [x] #3 A free spin clockwise stops dead at the tight position with no rebound past it; counterclockwise spin is unchanged (unit test)
- [x] #4 docs/master_rack.md section 5 (Tornillos) describes the limit
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. ScrewTurn gets tight (id-derived angle) and loose (radians loosened counterclockwise, >= -SCREW_GIVE); angle() = tight - loose. 2. step: drag clockwise past loose=0 gives at most SCREW_GIVE then springs back on release; free spin clockwise stops dead at 0; ccw unchanged. 3. Unit tests for AC1-3. 4. Update docs/master_rack.md Tornillos. 5. Run tests, clippy, fmt.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-a4b4488e88bd3f7d1

ScrewTurn now has tight (id angle), loose (ccw radians, >= -SCREW_GIVE 0.1 rad) and spin; angle() = tight - loose (masterrack.rs ScrewTurn). Tests: a_dragged_screw_turns_and_spins_on_until_it_stops, a_tight_screw_gives_a_little_clockwise_and_springs_back, a_loosened_screw_turns_back_clockwise_only_to_the_tight_position, a_free_clockwise_spin_stops_dead_at_the_tight_position; the zoom test now drags the screw down. Disk of L: was full; built with CARGO_TARGET_DIR on C:. cargo test -p orb-ui: 385 pass; cargo test --no-fail-fast: 913 pass, 0 fail, 10 ignored (first run hit a transient rustc metadata error, rerun with -j 4 clean); clippy and nightly fmt clean.

Review round 1 (send back), fixed: (1) the AC2 test is renamed a_loosened_screw_turns_back_clockwise_and_stops_at_the_elastic_give: the clockwise stop is the tight position plus the 0.1 rad give, which springs back to tight on release (AC2 means: turns back clockwise no further than tight + give). (2) commit Result line corrected. (3) ScrewTurn::step zeroes spin when held at the limit with a clockwise drag regardless of sign (da > 0); new test a_counterclockwise_spin_does_not_survive_a_clockwise_drag_at_the_limit. (4) docs wording 'en un instante'. Totals: orb-ui 384 pass (summed by script; the 385 in the first round was a hand-sum slip), workspace 914 pass 0 fail 10 ignored, clippy and nightly fmt clean.

Review round 2 (send back), fixed: final summary rewritten with the real totals; masterrack.rs:981 now clears spin when held at the limit with da >= 0 (a still hold included); the reversal test gains a small drag down inside the give plus a zero-delta frame before release. Totals: orb-ui 384, workspace 914 pass 0 fail 10 ignored, clippy and nightly fmt clean.
<!-- SECTION:NOTES:END -->

## Comments

<!-- COMMENTS:BEGIN -->
author: @supervisor
created: 2026-12-14T22:13:22Z

---

Merged by @supervisor on 2026-12-14 after review round 3 (merge verdict). Rebased by the supervisor onto main 8b1cec3 (task-213) without conflicts. Supervisor checks on the rebased d20aa9e: cargo test --no-fail-fast 73 binaries, 922 passed, 0 failed, 10 ignored; corpus_golden release 4 passed; clippy -D warnings clean; nightly fmt --check clean.

---
<!-- COMMENTS:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
A rack screw now starts tight at its id angle. Counterclockwise it loosens freely; clockwise it turns back to the tight position, a held drag reaches SCREW_GIVE (0.1 rad) past it and springs back to tight on release, and a free clockwise spin stops dead at tight. A spin left by a counterclockwise drag is cleared when the screw is held at the limit (clockwise or still). UI only. Five screw unit tests (one rewritten, four new) in crates/orb-ui/src/masterrack.rs; docs/master_rack.md Tornillos describes the limit. Tests: cargo test -p orb-ui 384 pass; cargo test --no-fail-fast 914 pass, 0 fail, 10 ignored; clippy -D warnings and nightly fmt clean.
<!-- SECTION:FINAL_SUMMARY:END -->
