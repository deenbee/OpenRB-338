---
id: TASK-239
title: 'Master Rack tests: hand cables survive module edits and .rbr copies'
status: Done
assignee:
  - '@agent-worker'
created_date: '2026-12-20T14:32:43Z'
updated_date: '2026-12-21T01:56:27Z'
labels:
  - ui
  - tests
milestone: m-9
dependencies: []
references:
  - docs/modular_rack.md
  - crates/orb-ui/src/masterrack/patch.rs
priority: low
type: task
ordinal: 246000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why
The task-208 review (2026-12-20) found two untested paths of hand-made audio cables, and two doc and look nits. The engine already skips taken ports in auto-route (crates/orb-engine/src/master_rack/patch.rs insert/auto_route), so the tests are expected to pass; they guard it.

## What to do
- A headless test: cable by hand (real pointer drags as in masterrack.rs a_splitter_feeds_two_modules_into_the_mixer_by_dragging), then insert, move and remove a module through the column; the hand cables that do not touch the removed module stay as they were.
- A .rbr round trip with copies (two ORB-EQ1, eq#2 cabled by hand), with File > New in between and the bypass state on: the patch, the copies' params and bypass come back equal.
- docs/master_rack.md ~615-621: the CV INPUT paragraph still counts the Mixer among the 78-point plates (it is 150 now, plate.rs ~98), and fix the broken wrap of the task-208 line.
- patch.rs cables_ui audio branch (~1043-1050): a cable held from an input takes the color of its source output once dropped; draw it the same while held.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 The module-edit test passes and checks every surviving hand cable
- [x] #2 The copies round trip test passes, File > New in between, bypass on
- [x] #3 docs/master_rack.md CV INPUT paragraph corrected
- [x] #4 A cable held from an input is drawn in the color it gets when dropped
- [x] #5 CV cables are drawn thinner (line 0.4 of an audio cable, plugs 0.6), audio cables unchanged; docs/master_rack.md and a 1x screenshot of the back
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. patch.rs cables_ui: a new cable from a free input takes the color of the AudioOut jack under the pointer (what it gets when dropped).
2. docs/master_rack.md CV INPUT paragraph: Mixer is 150 now; fix wrap.
3. masterrack.rs tests: hand-cabled module edits (insert, move, remove through the column) and .rbr copies round trip with File > New and bypass.
4. Run cargo test, clippy, fmt.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-a1a4842f586391636

User request (2026-12-20): "los cables de los cv hacerlos un pocos mas finos". Chose: CV line 0.4 of audio (back::cable takes (scale, line); CV_CABLE_SCALE = (0.6, 0.4)); plugs stay 0.6 so they fit the small jacks; audio (1.0, 1.0) unchanged. Screenshot (1x back, 3 CV + audio cables, song.rbr with [[cv]]): C:/Users/dnbst/AppData/Local/Temp/claude/s/312240598610/scratchpad/shot/back.png
Finding: the held audio cable used the input module color for a new cable started on a free input; now held_audio_source takes the output under the pointer (unit test a_cable_held_from_an_input_has_the_color_of_its_output). No engine/UI bug dropping hand cables was found: both new tests passed at first run (the one failure was my test setup: unused banks come back with LFOs on; test compares banks 0-1).
Tests added in masterrack.rs: hand_cables_stay_through_inserting_moving_and_removing_modules, two_copies_cabled_by_hand_come_back_from_the_rbr_after_file_new.

Merged by @supervisor on 2026-12-21 after review (MERGE, round 1). Supervisor checks on 9c1fba2 (rebased on 2a5fb3c): cargo test --no-fail-fast exit 0, 80 programs, 1118 passed, 0 failed, 11 ignored; clippy -D warnings clean; nightly fmt clean. No engine change.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Added two headless tests in crates/orb-ui/src/masterrack.rs (hand_cables_stay_through_inserting_moving_and_removing_modules; two_copies_cabled_by_hand_come_back_from_the_rbr_after_file_new), both pass without engine changes (no real bug found). Fixed the CV INPUT paragraph and wrap in docs/master_rack.md (Mixer 150). A new audio cable started on a free input is drawn in the color of the output under the pointer (patch.rs held_audio_source, unit test). User request: CV cable line is 0.4 of audio (plugs 0.6), audio unchanged; screenshot in notes. Tests: cargo test --no-fail-fast exit 0, 80 programs, 1114 passed 0 failed 11 ignored; clippy and nightly fmt clean. Branch worktree-agent-a1a4842f586391636, one commit.
<!-- SECTION:FINAL_SUMMARY:END -->
