---
id: TASK-277
title: 'File browser: the wooden sides of the other windows'
status: Done
assignee:
  - '@agent-worker'
created_date: '2026-12-25T13:55:08Z'
updated_date: '2026-12-25T15:10:34Z'
labels:
  - ui
milestone: m-5
dependencies:
  - TASK-273
references:
  - crates/orb-ui/src/wood.rs
  - crates/orb-ui/src/browser.rs
  - docs/ui_spec.md
priority: low
type: enhancement
ordinal: 283000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The user, 2026-12-25: "ahora el gestor de archivos me gustaria agregar el diseño de las maderas en los laterales como las otras ventanas, eso puede quedar para lo ultimo" (the file browser should have the wooden sides that the other windows have; it can be left for last).

The file browser (crates/orb-ui/src/browser.rs, a modal inside the main window, made fuller by task-273) is a plain slate box. The app's other windows have a wooden strip down the left and the right side, drawn by crates/orb-ui/src/wood.rs in the wood chosen under Options (setting wood_border). Reuse that code for the four modes of the browser: Open, Save, Export and Choose mod.

The strips are added outside the present content, which keeps its width; the window still fits the smallest app window, and the strips follow its height when the user resizes it. The resize corner, the close by click outside and the remembered size keep working. Start it after task-273 is joined.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Open, Save, Export and Choose mod have the wooden sides, in the wood chosen under Options, and change with it while open (tests)
- [x] #2 The content keeps its room, the window fits the smallest app window, and resizing and the remembered size work as before (tests)
- [x] #3 docs/ui_spec.md section 17 says it, and a 1x picture is given to the user before the merge
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. wood.rs: cheeks_sized(wood, gap), which cheeks() calls. 2. browser.rs: wrap the dialog's content in it, so all four modes have the sides; the content's width and the kept browser_width stay as they are. Where the window has no room, first the side margin goes, then the cheek narrows (the content and both sides cannot fit 312 points at full size). 3. Headless tests in browser/wood_tests.rs; ui_spec 17; 1x pictures.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch task-277 (on bd0fa2d, integ-rack with task-273).
Choice: the content cannot keep its width and have two full sides in every window (the smallest is 312 points), so the sides give way, never the content: side margin first, then gap and cheek, down to an 8 point cheek. The cheeks are the full 22 points from a window 52 points wider than the content (692 for the default 640), with the full gap and margin from 724. In a narrower window the content is the window less 24 as before, so there the cheeks are 8 points, also at the 624 point native panel width. browser_width stays the content's width, so nothing grows on reopening. The overwrite question is part of the content and is unchanged. The plan was recorded after the code was written.
Evidence: #1 browser/wood_tests.rs every_mode_has_the_chosen_wood_at_both_sides_and_follows_a_change (the textures drawn over both cheeks are those of Walnut, Cherry, Original in turn). #2 the_content_keeps_its_width_and_fits_the_smallest_window and the_sides_follow_a_resize_and_the_kept_size_does_not_grow; the earlier browser.rs and browser_find.rs tests pass unchanged. #3 docs/ui_spec.md section 17; two 1x pictures made (walnut Open, cherry Save, invented songs) and passed to the coordinator, who shows them to the user before the merge. cargo test -p orb-ui 590 passed, 0 failed, 5 ignored; clippy -D warnings and nightly fmt clean.

Supervisor, 2026-12-25: review MERGE. Joined on integ-rack; orb-ui 599 passed, 0 failed, 5 ignored; clippy and fmt clean. Pictures given to the user on 2026-12-25. Not pushed: the user's OK is pending.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Open, Save, Export and Choose mod now have the wooden sides of the other windows (wood::cheeks_sized), in the wood chosen under Options. They are outside the content, which keeps its width; in a window without room they get narrower, down to 8 points in the smallest. One commit on branch task-277 over bd0fa2d; cargo test -p orb-ui 590 passed, 0 failed.
<!-- SECTION:FINAL_SUMMARY:END -->
