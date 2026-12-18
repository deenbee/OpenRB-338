---
id: TASK-222
title: 'Master Rack UI: remove the ORB COMP 1 tape from ORB-ClassComp''s front'
status: Done
assignee:
  - '@agent-chore'
created_date: '2026-12-17T23:46:36Z'
updated_date: '2026-12-18T23:07:38Z'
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
- [x] #1 ORB-ClassComp's front no longer draws the ORB COMP 1 tape (no rect, no shadow, no text); grep finds no "ORB COMP 1" in crates/
- [x] #2 The other controls of the plate keep their positions (the plate's size and the knobs' rects are unchanged; test or measured in notes)
- [x] #3 cargo test -p orb-ui passes; clippy -D warnings and nightly fmt --check are clean
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
Remove the shadow rect, light rect and ORB COMP 1 text from scribble_strip in classcomp.rs; keep the 104x22 allocation (allocate_exact_size without paint) so the layout does not move; fix the module and fn doc comments and the caller; update imports; run cargo test -p orb-ui, clippy, nightly fmt check; check AC, one commit.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-ae8052e2ea39bcfda (rebased onto main d877767).

Change: crates/orb-ui/src/masterrack/classcomp.rs. Removed the shadow rect, the light rect and the ORB COMP 1 text; fn scribble_strip renamed unit_name (its one caller updated); module comment line 2 now says the unit's name. The 104x22 allocation is kept unpainted (let _ = ui.allocate_exact_size(vec2(104.0, 22.0), Sense::hover())) with the same add_space(6.0) above and below, so the column keeps its size. No import became unused (Align2, FontId, Color32 are still used by gain_meter, active_light, ratio_knob).

Testing: cargo test -p orb-ui (CARGO_TARGET_DIR on scratchpad) = 22 test binaries, 419 passed, 0 failed, 5 ignored (one doc-test, the rest gated). cargo clippy --all-targets -- -D warnings: clean (exit 0). cargo +nightly fmt --all --check: clean (exit 0). grep ORB COMP 1 crates/: no match.

AC2 evidence: no plate-level rect test exists. The layout is kept by construction: the same 104x22 allocation, the same add_space(6.0) above and below, and the same sibling widgets and dividers, so the knobs' rects are not changed by this edit. The workspace tests (including the masterrack and wired tests) pass, but no screenshot or rect measurement was taken.

Merged by @supervisor on 2026-12-18 after review (MERGE). Supervisor checks on 3cda48c (rebased onto b1cb187): cargo test --no-fail-fast exit 0, 74 programs, 974 passed, 0 failed, 11 ignored; clippy -D warnings clean; nightly fmt clean. UI-only change, no engine code: corpus not rerun.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
ORB-ClassComp's front no longer draws the ORB COMP 1 tape: the shadow rect, the light rect and the text are removed from classcomp.rs (scribble_strip renamed unit_name). The 104x22 space under the 'ClassComp' name is kept unpainted, so the other controls keep their places. Branch worktree-agent-ae8052e2ea39bcfda (rebased onto main d877767), one commit. cargo test -p orb-ui: 22 test binaries, 419 passed, 0 failed, 5 ignored; clippy -D warnings clean; nightly fmt --check clean; grep ORB COMP 1 in crates/ finds nothing. Layout held by construction (same allocation and spacing); no screenshot taken.
<!-- SECTION:FINAL_SUMMARY:END -->
