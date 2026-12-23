---
id: TASK-258
title: 'Master Rack back: small arrows on each module to move it up or down'
status: Done
assignee:
  - '@agent-worker'
created_date: '2026-12-23T00:01:40Z'
updated_date: '2026-12-23T01:13:25Z'
labels:
  - ui
milestone: m-9
dependencies:
  - TASK-207
  - TASK-208
references:
  - crates/orb-ui/src/masterrack/back.rs
  - crates/orb-ui/src/masterrack/column.rs
  - docs/master_rack.md
priority: medium
type: feature
ordinal: 265000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The user, 2026-12-22: "colocar unas flechas en la parte de atras del rack en cada modulo unas flechas pequeñas en el medio para subir o bajar el modulo" (small arrows in the middle of each module, on the back of the rack, to move it up or down).

Today a module is moved only from the front, by dragging its title (docs/master_rack.md, "Editar el rack arrastrando"; MasterRack::move_module in masterrack/column.rs). With the rack turned around there is no way to change the order.

What to build: on the back of every movable module's plate, a pair of small arrows, up and down, centered horizontally on the plate. A click moves the module one place up or down in the rack and changes nothing else. The user, later the same day: "la idea que los cables no se cambien de orden siempre esten conectados al modulo correspondiente salvo que el usuario los cambie" (cables always stay connected to their module unless the user changes them). So every audio cable (automatic or by hand), CV cable, trim and setting stays, and the sound is the same before and after. The front's drag by the title is unchanged (it redoes the audio cables); whether it should follow the same rule is asked separately. The arrows sit where no jack, label, trim or serial plate is, on every kind of plate, and stay visible and clickable where a cable crosses them, without taking the clicks of the jacks. The header, meters, MASTER IN and MASTER OUT have none. The up arrow of the first movable module and the down arrow of the last are drawn off and do nothing. They follow the skin and the zoom, light up under the pointer and have a tooltip. While a cable or a module is in the hand they do nothing. After a click the view follows the module, so that clicking again keeps moving the same one.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Each movable module has the two arrows on its back, centered, at every skin and at 0.75x, 1x and 1.5x, overlapping no jack, label, trim or serial plate (a test over all kinds)
- [x] #2 A click moves the module exactly one place and changes no cable, trim or setting; the audio is sample-equal before and after; a saved .rbr round-trips the rack; the change reaches the player and marks the rack Custom (tests with real pointer events and engine tests)
- [x] #3 The first module's up arrow, the last one's down arrow, and all of them while something is held, do nothing; the fixed plates have none (tests)
- [x] #4 Repeated clicks without moving the pointer keep moving the same module, the view following it (test)
- [x] #5 The front of the rack and the dragging of jacks and cables are unchanged (tests)
- [x] #6 docs/master_rack.md describes the arrows; a 1x screenshot of the back is given for the user
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. New masterrack/arrows.rs: two 22x10 arrows at the top edge of every module plate of the back, centered (the one strip free of jacks, labels, trims and serial plates on every kind); painted by back_ui after all cables.
2. A click calls MasterRack::reorder_module(m, pos-1/pos+1): RackSettings::reorder changes only the order (the index after the move, so no off-by-one), no cable; returns changed like any rack edit (show -> send_rack).
3. View follows: in the same frame scroll the rack's ScrollArea by the passed plate's height (x zoom). Where the scroll range clamps, until the pointer moves (or the wheel turns) only the module just moved answers.
4. Off: first up, last down, anything in the hand. Tests: column/tests.rs (Win harness), routing_tests.rs (cables, plan, sample equality); docs/master_rack.md; 1x screenshot with ORB_UI_CONFIG in the scratchpad.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-a5b8ef60ceb3b1b2e (rebased on main ac7b284).

Rule changed by the user (2026-12-22), relayed by the supervisor while working: "la idea que los cables no se cambien de orden siempre esten conectados al modulo correspondiente salvo que el usuario los cambie". An arrow no longer goes through move_module (auto-route): new RackPatch::reorder / RackSettings::reorder (orb-engine master_rack/patch.rs, order only, no DSP change) and MasterRack::reorder_module. Description and AC #2 updated. The front drag is unchanged.
Findings: RunPlan::compile runs ready modules in rack order, so a reorder gives the same plan for a chain in series and another step order for parallel paths (splitter/mixer). Module state (filters, delay lines) is per module slot, not per step, and the latency sums along cables, so the audio is bit-equal (test a_reorder_leaves_the_audio_as_it_was: from the start, and swapped in live except the 2*SWAP_FADE = 128-sample duck that any plan change has). The .rbr writer always writes the audio array, so no writer change (round trip tested after an arrow click).
Placement: 22x10 pt keys, 4 pt apart, centered, 1 pt under the plate's top edge: the only strip free on every kind (jack labels start about 12 pt down on the small plates, LFO group labels about 33 pt). View follows by scrolling the neighbour plate's height (x zoom) in the same frame; where the scroll clamps, another module's arrow is ignored until the pointer moves > 4 px or the wheel turns.

Evidence: column/tests.rs every_module_has_its_arrows_clear_of_the_rest, an_arrow_moves_its_module_one_place, the_end_arrows_do_nothing, the_arrows_are_off_while_something_is_held, repeated_clicks_keep_moving_the_same_module, a_click_at_the_same_spot_never_moves_another_module, the_front_has_no_arrows; patch/routing_tests.rs a_reorder_changes_the_order_and_no_cable, a_reorder_leaves_the_audio_as_it_was. cargo test -p orb-ui: all pass (lib 287 pass, 3 ignored); cargo test -p orb-engine: all pass (lib 336, 1 ignored); cargo test --release -p orb-engine --test corpus_golden: 4 pass; cargo test --release -p orb-player --test no_alloc: 3 pass; clippy --all-targets -D warnings and nightly fmt check clean.
Screenshot (scratchpad shot/arrows.png, 1x, --demo --rack-back, ORB_UI_CONFIG/ORB_UI_LOG_DIR in the scratchpad, %APPDATA%/OpenRB-338 listing unchanged): taken from a throwaway build with the rack window's height cap (WINDOW_H) raised and the rack scrolled 300 pt, since the command line cannot scroll; both edits reverted before the commit.
Follow-up for the supervisor: docs/modular_rack.md and the front drag still redo the audio cables on a move; whether the drag should keep them too is the user's question.

Review round 1 (supervisor; the user approved the arrows' size and place).
1. No duck on a move: RunPlan::compile now takes the ready modules by ModuleRef::node (MASTER IN first, MASTER OUT last) instead of rack position, so a reorder compiles to an equal plan; latency compensation is per plan step and the LFO list is already by instance, so both are equal too. Default patch and series chains unchanged. a_reorder_leaves_the_audio_as_it_was: plan equal, no swap pending, output bit-equal with no window excluded, for four reorders. Two tests pinned the old tie-break (design 3.4 [D]) and were updated: the_plan_runs_parallel_paths_in_topological_order (ORB-EQ1 now before STEREO) and the_plan_runs_in_topological_order (the module without cables now after the chain). This replaces the earlier note about the 128-sample duck.
2. menu::rack_tests::an_arrow_reaches_the_player_as_a_drag_does: the app with a player, the front drag and the back arrow both reach the audio callback's rack (new Audio::master_rack accessor, orb-player) and leave the same modified mark.
3. docs/modular_rack.md (2.1, 3.4, 10) and docs/master_rack.md updated. 4. README.md: one sentence in The back of the rack.
Numbers: orb-engine all pass (lib 336, 1 ignored); orb-ui all pass (lib 288, 3 ignored); corpus_golden release 4 pass; no_alloc release 3 pass; clippy -D warnings and nightly fmt clean.

Merged by @supervisor on 2026-12-22 after review (MERGE, round 3). The supervisor's checks: 1139 tests pass, 0 fail, 11 ignored (80 programs); clippy and nightly fmt clean; corpus_golden 4 and no_alloc 3 pass in release. The user approved the arrows' size and place.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
The back of the Master Rack has two small arrows at the top center of every movable module's plate (masterrack/arrows.rs). A click moves the module one place and changes no cable, trim or setting (new RackSettings::reorder, the user's rule of 2026-12-22). The run plan no longer depends on rack position (ready modules by node), so the move gives an equal plan: audio bit-equal, no duck, also with parallel paths. The .rbr round-trips it. The view follows the module; where the scroll cannot, another module's arrow is ignored until the pointer moves. The front drag is unchanged. Branch worktree-agent-a5b8ef60ceb3b1b2e, one commit. Tests: orb-engine and orb-ui all pass, corpus_golden 4, no_alloc 3, clippy and fmt clean.
<!-- SECTION:FINAL_SUMMARY:END -->
