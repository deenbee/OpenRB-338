---
id: TASK-259
title: >-
  Master Rack: a module dropped in the rack always joins the chain there, and
  the line says where
status: Done
assignee:
  - '@agent-worker'
created_date: '2026-12-23T00:07:06Z'
updated_date: '2026-12-24T18:11:11Z'
labels:
  - engine
  - ui
milestone: m-9
dependencies:
  - TASK-258
references:
  - crates/orb-engine/src/master_rack/patch.rs
  - crates/orb-ui/src/masterrack/column.rs
  - docs/modular_rack.md
  - docs/master_rack.md
priority: medium
type: enhancement
ordinal: 266000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The user, 2026-12-22: "si el usuario agrega un modulo nuevo el cable se auto conecta justo en la cadena donde se solto el modulo, la idea que aparezca una linea visual que identifique donde cae el nuevo modulo" (a new module is cabled by itself into the chain right where it was dropped, and a line shows where it falls).

Both exist in part. An amber line shows the place while a module is dragged (column.rs, drop_line, drawn 3 points wide). The auto-route (docs/modular_rack.md 4, RackPatch::auto_route) puts the new module M into the cable from the module above, A, to the one below, B, but only when that very cable exists. When the user cabled by hand, or moved a module with the arrows of task-258 (which leave the cables alone), A and B are often not cabled to each other, and then M gets only the free ports: it can end up with no cable, or with one end only, and is not heard.

New rule for the audio of a module inserted between A and B (main ports, as today):
1. cable A to B: M goes into it (as today, so the default rack behaves the same);
2. else, A's output is cabled to some X: M goes into that cable, A to M to X (right after the module above);
3. else, B's input is fed by some Y: M goes into that cable, Y to M to B;
4. else: the free ports, as today, with the cycle check.
Going into an existing cable cannot close a cycle and leaves every other cable alone. An LFO takes no audio cable. The front's drag of a module by its title uses the same auto_route and so gets the same rule.

The line: easy to see on every skin, in front and on the back; next to the module in the hand, say in short where it goes in the chain, by the cable it will join and not by the neighbors on screen when they differ (for example ORB-EQ1 > new > STEREO). On the back, the cable that will be opened is highlighted while the module is over it.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Engine: rules 1 to 4, each with a test, hand-cabled and arrow-moved racks included; no other cable changes; the default rack inserts exactly as before
- [x] #2 A module dropped in a rack whose neighbors are not cabled to each other ends up with its input and its output cabled whenever A's output or B's input has a cable (test)
- [x] #3 While dragging, the line and the text name the place and the chain neighbors the drop then really makes (test that compares them with the patch after the drop, front and back)
- [x] #4 On the back the cable that will be opened is highlighted (test); nothing of it stays after the drop or Escape
- [x] #5 docs/modular_rack.md section 4 and docs/master_rack.md state the new rules; corpus_golden and no_alloc pass; a 1x screenshot of the drag, front and back, is given for the user
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. Engine (patch.rs auto_route): open the cable out of A's output (rules 1 and 2 are one case: one cable per output), else the cable into B's input (rule 3), else the free ports with the cycle check (rule 4). Routed gains `opened`, the cable it went into. Tests: replace the free-ports test of the old rule; rules 2-4, arrow-moved and Splitter/Mixer racks, no other cable changes, and a drop while the rack runs (only the swap duck).
2. UI (column.rs): one function, preview(), runs RackPatch::insert / move_to on a copy; the drag card's chain line and the back's highlighted cable both read its result, so they are what the drop does. Line: outlined, with end marks. back.rs: glow behind the cable that will be opened.
3. Docs (modular_rack.md 4, master_rack.md, rack/README.md, README.md), 1x pictures, tests, clippy, fmt.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-a80efb3cfcb0192e0; base 4c73fec (task-266 on 265 on 269, unmerged).

Base: the work began on 4c73fec and was rebased onto main 14ff6e9 (no conflict).

Engine (patch.rs auto_route): rules 1 and 2 are one case (one cable per output): the cable out of A's output; else the cable into B's input; else the free ports with the cycle check. Routed.opened carries the cable gone into. A move still heals the gap and drops the module's own cables first, as before (title drag behavior unchanged). Rule 4 can only skip the output cable now.

Old-rule tests replaced: insert_takes_only_free_ports_when_the_neighbors_are_recabled by tests of rules 2, 3, 4, an arrow-moved rack, and a_drop_changes_only_the_cable_it_opens (5 racks, every movable audio kind and every module move at every position). an_auto_route_cable_that_would_close_a_cycle_is_skipped: a move to the top now goes into the cable feeding the EQ (rule 3). orb-ui's hand_cables_stay_through_inserting_moving_and_removing_modules (task-239) expected an uncabled insert between two taken ports: it now checks the module goes into STEREO's cable and that the rack without it is the same after every move.

UI: column.rs preview() runs RackPatch::insert / move_to on a copy; the card's chain line and back.rs's highlight read that result. Line: amber in a dark edge with a triangle at each end; a moved module reads 'here' instead of 'new', an LFO 'no audio cable', a free end '(no cable)', a non-main port is named (MIXER IN 3). Known limit: a move can open the cable its own healing made, which is not on screen, so nothing is highlighted then; the back has no title drag, so only Tab pressed during a front drag reaches it.

Pictures (1x, scratchpad shot/drop_front.png and drop_back.png): made with a temporary, uncommitted hook in column.rs (an env var put a new ORB-EQ1 in the hand over ORB-Vinyl and took ORB-LFO2000 and ORB-EQ1 out so the place fits the window), with ORB_UI_CONFIG on a scratch ui.toml; no mouse driven. The hook is not in the commit.

AC evidence. #1: patch/tests.rs insert_goes_into_the_cable_out_of_the_module_above (rule 2), ..._into_the_module_below (rule 3), insert_takes_the_free_ports_when_there_is_no_cable_to_go_into (rule 4), insert_next_to_an_arrow_moved_module_follows_its_cable, insert_move_and_remove_auto_route (rule 1, default rack unchanged). #2 and no other cable changes: a_drop_changes_only_the_cable_it_opens. #3, #4: orb-ui column/tests.rs the_line_and_the_text_say_what_the_drop_does (default and hand-cabled racks, front and back, five places each) and a_moved_module_says_where_it_goes_and_escape_leaves_nothing. #5: docs updated (also docs/rack/README.md and README.md); corpus_golden and no_alloc pass; the two 1x pictures. A drop while playing: a_drop_into_parallel_paths_while_playing_only_ducks (samples equal before and after the swap's duck).

Numbers on main 14ff6e9 plus this change: orb-engine 372 passed, 0 failed, 4 ignored; orb-ui 518 passed, 0 failed, 5 ignored; corpus_golden 4/4 and no_alloc 3/3 in release; clippy --all-targets -D warnings and nightly fmt --check clean. ORB_CD_ISO not set, so nothing that needs the CD image (the mod songs) was checked.

Supervisor: reviewer verdict MERGE on 5f2e61a. Supervisor's checks with task-268 below it (ec27265): 1182 passed, 0 failed, 13 ignored (80 programs); corpus_golden 4 and no_alloc 3 in release; clippy and nightly fmt clean. The pictures were given to the user in the session, 2026-12-23.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
A module dropped in the rack now always joins the chain at that place: into the cable out of the module above, else into the cable into the module below, else the free ports (RackPatch::auto_route; Routed.opened names the cable). While it is held, a line marks the place, the card says the chain it will be in (ORB-EQ1 > new > STEREO) and the back highlights the cable to be opened, all from the same engine operation the drop does. Branch worktree-agent-a80efb3cfcb0192e0, one commit on main 14ff6e9. orb-engine 372 and orb-ui 518 tests pass, corpus_golden and no_alloc pass in release (ORB_CD_ISO not set), clippy and fmt clean. Not verified: a real mouse drag in the running app and listening to a drop during playback.
<!-- SECTION:FINAL_SUMMARY:END -->
