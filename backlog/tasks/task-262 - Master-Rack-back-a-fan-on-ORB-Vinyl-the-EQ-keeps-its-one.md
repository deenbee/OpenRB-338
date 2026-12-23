---
id: TASK-262
title: 'Master Rack back: a fan on ORB-Vinyl, the EQ keeps its one'
status: Done
assignee:
  - '@agent-worker'
created_date: '2026-12-23T00:32:36Z'
updated_date: '2026-12-23T02:00:21Z'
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
The user, 2026-12-22, first asked for a second fan on ORB-EQ1 and a fan on the vinyl simulator ("al equalizador agrega una turbina igual al costado de la otra y al vinyl simulator tambien"). Two fans of the present 170 pt do not fit side by side short of the AUDIO OUT jacks, and after seeing the picture of two smaller ones the user changed the request the same day: "la idea que el equalizador tenga una turbina grande como la que tenia antes" (the equalizer keeps one big fan as it had).

So ORB-EQ1 keeps its single fan unchanged (back.rs, fan: place, size up to 170 pt, speed, stop). ORB-Vinyl gets one fan in the place of its vents, by the same size and place rule; its plate is lower, so it comes out smaller. It turns and stops as the EQ one does, and its four screws turn with the mouse, with ids of their own also between copies. No jack, label, trim, arrow or serial plate is covered and no plate height changes.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 ORB-EQ1 keeps its one fan as before and ORB-Vinyl has one by the same rule, on every copy, skin and zoom, clear of jacks, labels, trims, arrows and serial plates (test)
- [x] #2 Each fan turns and stops under the same conditions as before, and its screws have their own ids and turn one by one (test)
- [x] #3 No other back changes; docs/master_rack.md names the fans; a 1x screenshot is given for the user
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. back.rs: ORB-Vinyl's plate gets one fan in the place of its vents, drawn by the EQ fan's code (same place, size from the plate's height in 80..170, speed, stop on bypass, screw ids per plate and screw). ORB-EQ1 keeps its one fan unchanged.
2. Test in column/tests.rs on the drawn back (skins, zoom .75/1/1.5, two copies of EQ and Vinyl): one fan each and none elsewhere, size and place, clear of texts, jacks, serial plates, arrows and CV strips; blades turn and stop; screws' ids and one turning alone.
3. docs/master_rack.md, 1x screenshot, cargo test -p orb-ui, clippy, fmt.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
The user, 2026-12-22, confirmed: "mejor dicho una turbina sola para el vinyl simulator" (one fan only for the vinyl simulator).

Branch: worktree-agent-ac4dae0d06d41c2b9 (base 4f638e7, task-258; then rebased as main moved).

A first version with two fans on ORB-EQ1 was built and dropped: two of the present 170 pt do not fit side by side short of the AUDIO OUT jacks (plates 882 pt wide, the jack well starts 232.6 pt from the left), and after the picture of two smaller ones the user chose to keep the EQ's one big fan (2026-12-22).

Built: back.rs differs from main only in the plate kinds that get the fan and in comments. Fan side is (upper height - 36) in 80..170: as seen after Tab, EQ 170 pt (upper 234), ORB-Vinyl 97 pt (upper 133). On a plate whose front was never drawn (--rack-back at start) the EQ's is 80 pt. Some edits of back.rs and of tests.rs were made with sed, against the brief's Edit/Write rule; the diff was read after.

Checks, on main e2d6444: cargo test -p orb-ui: lib 293 passed, 3 ignored, the other targets pass; clippy --all-targets -D warnings and nightly fmt --check clean. Later rebases changed only backlog files.

Screenshot: scratchpad/shot/fans.png (not committed), 1x, --demo, ORB_UI_CONFIG and ORB_UI_LOG_DIR in the scratchpad, the user's settings folder listing unchanged. Throwaway build, reverted: the front drawn first and then flipped, cable animation off, a longer wait, the rack's height cap raised and its scroll offset 520 pt.

Merged by @supervisor after review (MERGE, round 2). orb-ui tests, clippy (workspace) and nightly fmt pass; the other crates do not change.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
ORB-Vinyl's back has one fan in the place of its vents; ORB-EQ1 keeps its single fan unchanged (the user dropped the second one after seeing it). Both follow one rule: at the left, sized by the plate's height from 80 to 170 pt, turning until bypassed, with screws of their own. As seen after Tab: EQ 170 pt, Vinyl 97 pt (crates/orb-ui/src/masterrack/back.rs, docs/master_rack.md).
AC1: the_fans_are_clear_of_the_rest (3 skins, zoom 0.75/1/1.5, two copies of each). AC2: the_fans_turn_until_bypassed, each_fan_screw_turns_by_itself (16 ids). AC3: the test finds no fan on other backs; doc updated; screenshot scratchpad/shot/fans.png (not committed).
Tests: cargo test -p orb-ui passes (lib 293, 3 ignored), clippy and nightly fmt clean. Full suite not run (the supervisor runs it). Branch worktree-agent-ac4dae0d06d41c2b9.
<!-- SECTION:FINAL_SUMMARY:END -->
