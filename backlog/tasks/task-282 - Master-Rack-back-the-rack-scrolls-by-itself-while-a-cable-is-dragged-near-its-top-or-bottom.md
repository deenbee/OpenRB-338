---
id: TASK-282
title: >-
  Master Rack back: the rack scrolls by itself while a cable is dragged near its
  top or bottom
status: Done
assignee:
  - '@agent-worker'
created_date: '2026-12-26T18:40:48Z'
updated_date: '2026-12-26T22:17:38Z'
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
- [x] #1 Holding an audio or a CV cable near the top or bottom edge scrolls the back of the rack that way, smoothly, and stops when the pointer leaves the band, the cable is dropped or Escape is pressed (tests)
- [x] #2 The speed starts at zero and grows to a moderate maximum, given in the notes, and is the same at 30, 60 and 144 frames per second (test)
- [x] #3 The end of the held cable stays under the pointer while the rack scrolls, and it can be dropped on a jack that was out of view (test)
- [x] #4 It stops at the ends of the rack, and nothing scrolls while no cable or module is held
- [x] #5 Dragging a module scrolls by the same rule, and docs/master_rack.md says so
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. A new module masterrack/edge_scroll.rs: one rule for a held module and a held cable (audio or CV), a pure speed(y, view) and a step on the rack's ScrollArea state after it is shown (offset moved and clamped to the content, no animation target, so it cannot overshoot the ends), only while the primary button is down; column.rs's edge_scroll goes.
2. Band 64 points (at most a quarter of the view, so two never meet), quadratic ramp to 420 pt/s, kept beyond the edge; x within the view; dt = stable_dt capped at 0.1.
3. A held cable's drop target only within the view (a release beyond the edge must not plug into a hidden jack).
4. Tests with the headless window: audio and CV, stop by leaving/drop/Escape, 30/60/144 fps, the end under the pointer and a drop on a jack out of view, rack ends, nothing held.
5. docs/master_rack.md.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-a6f1ed00ef21a0728 (on integ-rack 64fde3e).

Implementation: crates/orb-ui/src/masterrack/edge_scroll.rs (speed, next); show() in masterrack.rs applies the offset to the next frame with ScrollArea::vertical_scroll_offset, computed after the hands, so a drop or Escape of that frame stops it at once. column.rs's edge_scroll (band 36, 700 pt/s, pointer only inside the view) is gone. Offsets are clamped to content minus view: the old scroll_with_delta_animation left an animation target that egui does not clamp, so it was not reused.
Speeds: maximum 420 points/s (screen points, so the same at every ZOOM), reached at the view's edge and kept beyond; band 64 points, at most a quarter of the view; ramp the square of the depth into the band (105 pt/s halfway). Why: about two units of the back per second, against 700 before (the user asked for gentle, not fast); the square gives fine control near the inner edge, where a jack may be aimed at. dt = stable_dt capped at 0.1 s.
Also: a held cable now drops only on a jack inside the view (patch.rs hand_cable_ui): with the rack scrolling while the pointer is beyond the edge, a release over the top bar would otherwise plug into a jack scrolled out of sight.
Not verified: the app was not launched (no look at the feel on a real window, nor the pointer leaving the app window while the button is down).

Review round 1 (on aa2ce3f): a plugged end let go outside the view was pulled out, so a drag past the edge lost a cable. Now a release outside the view (or with no pointer position) changes nothing, audio and CV: a picked-up end stays in its jack, a new cable is dropped; pulling out is only on an empty place inside the view (patch.rs hand_cable_ui). Test a_cable_let_go_outside_the_view_changes_nothing (hidden jack below the view and the top bar, four cases) replaces the old check that expected a pull out; docs/master_rack.md corrected. Also: no scroll while the window has no focus, and the pending offset is taken at the start of show(), so a frame that draws no scroll area drops it (test the_edge_scroll_needs_the_focus_and_keeps_no_stale_offset).
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
A held module or cable (audio or CV) near the top or bottom of the rack's view now scrolls it by one rule (masterrack/edge_scroll.rs): 0 to 420 pt/s as the square of the depth into a 64 pt band, kept beyond the edge, per second, stopping at the rack's ends, on release, on Escape and without window focus. A cable let go outside the view changes nothing (review round 1). docs/master_rack.md updated.
Evidence (column/tests.rs unless said): #1 a_held_cable_scrolls_the_rack_at_its_edges (audio and CV, leave band, drop, Escape); #2 the_scroll_speed_does_not_depend_on_the_frame_rate (30/60/144 fps at 1x and 1.5x, within 8 pt of 420 and 105 per second) and edge_scroll's speed test; #3 a_cable_is_dropped_on_a_jack_that_was_out_of_view; #4 the_edge_scroll_stops_at_the_ends_and_needs_a_held_thing; #5 a_held_module_scrolls_the_rack_at_its_edge and the docs. Also a_cable_let_go_outside_the_view_changes_nothing and the_edge_scroll_needs_the_focus_and_keeps_no_stale_offset.
Tests: cargo test -p orb-ui 613 pass, 5 ignored; clippy --workspace --all-targets -D warnings clean; nightly fmt check clean. The app was not launched. Branch worktree-agent-a6f1ed00ef21a0728, one commit.
<!-- SECTION:FINAL_SUMMARY:END -->
