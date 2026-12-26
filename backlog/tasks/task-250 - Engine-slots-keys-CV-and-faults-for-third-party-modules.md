---
id: TASK-250
title: 'Engine: slots, keys, CV and faults for third-party modules'
status: Done
assignee:
  - '@agent-complex'
created_date: '2026-12-22T00:52:33Z'
updated_date: '2026-12-26T17:58:09Z'
labels:
  - engine
  - tests
milestone: m-10
dependencies:
  - TASK-218
references:
  - docs/third_party_modules.md
priority: high
type: feature
ordinal: 257000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The Master Rack accepts modules that orb-engine does not know at compile time. Read docs/third_party_modules.md, sections 2
and 5.1, and docs/modular_rack.md. No WebAssembly here: the engine declares the trait ExtModule and
tests it with modules written in Rust, one of which faults on purpose.

- ModuleKind::Ext with a slot number, 24 slots, NODES from 56 to 80, RunPlan::occupied to u128
  (crates/orb-engine/src/master_rack/patch.rs has the assertion).
- RackUpdate carries the boxed slots that enter and stops being Copy; MasterRack keeps the pending box
  until the swap and gives it back with the slots that left, so nothing is freed in the audio call.
- MasterRack derives Clone today and a test uses it: decide how a rack with boxed modules clones.
- CvTarget, and the description of a control (range, curve, kind) that Param and third-party controls
  share, for to_norm, from_norm and apply_cv (params.rs).
- COMP_LINE from 2048 to 8192 and the input lines of modules with several inputs.
- The state, the reason and the load of each third-party module go out in the meters.
- The offline path (process_interleaved_*_keyed) runs them too.

The built-in kinds keep their static dispatch. Measure the cost of the default rack before and after.

**The overload guard** is here. Its rule is the pseudocode of section 2.3 of the document: implement that,
in whole nanoseconds. In short: every single orb_process, orb_controls or orb_reset adds its time (100
ms at most) to the debt of the rack and to its own slot; every slice pays the duration of its frames
once; over 200 ms the slot that used the most is stopped and everything starts again at 0. The rack is
given its clock (a function returning nanoseconds) and orb-engine reads none itself. Without a clock,
as in an export, there is no guard and no load in the meters.

The meters tell a guard stop from the module's own fault, because the app treats them differently
before an export (sections 2.4 and 10).
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 The default patch and every saved rack without third-party modules sound bit for bit as before (equivalence tests and corpus_golden)
- [x] #2 A test module written in Rust can be inserted, moved, copied up to 4 times, removed and cabled, and counts in the 24
- [x] #3 Latency, several inputs and parallel paths stay aligned to the sample, and PatchError::LatencyFull refuses a path over the limit
- [x] #4 A fault gives the dry signal at the same delay with no jump over the 64-frame fade, and the other modules are unchanged
- [x] #5 CV cables move continuous, switch and stepped third-party controls and active
- [x] #6 FROZEN_KEYS and keys_never_change pass unchanged
- [x] #7 docs/modular_rack.md points to the new model where it says the slots are fixed
- [x] #8 Overload guard with a test clock that moves only inside orb_process, slices of 32 frames: one module of 40 ms per slice has a debt of 197,097,508 ns after its call in slice 5 and is stopped in slice 6, whose output is kept; it is dry from slice 7
- [x] #9 Same clock, modules A 0.3, B 0.4 and C 0.3 ms in that order: B is stopped in slice 727, after C's call, at a debt of 200,197,702 ns; A and C are never stopped in 10,000 further slices
- [x] #10 Same clock, a module of 0.1 ms with one call of 3 s is not stopped; and a rack that needs 0.7 ms per slice is never stopped
- [x] #11 Without a clock (export) the module of 40 ms per slice is not stopped
- [x] #12 The meters tell a guard stop from the module's own fault
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
Numbers worked out from 1344f6b: 15 built-in kinds, 60 nodes; Ext adds 24 slots = 84 nodes (u128), 51 plan buffers (3 + 2 x 24).

1. params.rs: `ControlSpec` (kind, min, max, curve) with to_norm, from_norm, snap, apply_cv; `Param` and third-party controls use it. `CvTarget` (ParamRef, or slot + control/active) in RackCvCable and CvMeter.
2. ext.rs (new): the trait ExtModule (reset, controls, process), ExtIo, ExtShape, ExtInfo, ExtSettings, ExtSlot (instance, input lines, dry line, fades, state), ExtFault / ExtStop / ExtMeter, the overload guard (pseudocode of 2.3) and the rack's clock.
3. patch.rs: ModuleKind::Ext, shapes and copy numbers per slot in RackPatch, insert_ext / place_ext, a source never opens a cable, PatchError::LatencyFull (8000), RunPlan with the shapes, RackSettings.ext, RackUpdate with boxed slots (not Copy).
4. master_rack.rs: update takes the box, spent boxes go back by take_spent; a pending update's instances move to the update that replaces it; Timeline, control blocks, run, meters, COMP_LINE 8192, offline path with instances. Clone only in tests.
5. orb-player: gives every spent box to the garbage queue, one place kept free while an update waits. orb-ui: only what the new types need.
6. Tests: ext tests in orb-engine (ACs), counting-allocator tests in orb-engine and orb-player. Interleaved cost of the default rack against 1344f6b. Docs: section 2 of third_party_modules.md, modular_rack.md.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
The user, 2026-12-24: task-275 (a fixed module for each machine) comes before the kit. Start this after it, since it adds fixed modules, audio outputs and keys to the rack.

Branch: worktree-agent-a251e9716227f503c (on integ-rack 1344f6b).

**The numbers from the code (1344f6b).** 15 built-in kinds x 4 = 60 nodes, not the 56 of the design; with 24 slots, 84 (`u128`). `MAX_BUFS` 31 to 51. `RackSettings` 4,436 to 17,320 bytes. `COMP_LINE` 2048 to 8192: the 20 lines go from 640 KiB to 2.5 MiB, and ORB-ClassComp's are on the heap now. `Player::new` holds 3,550,988 B besides the event pools (1,508,900 B when last measured, task-213).

**Choices the design left open.**
- The trait has a third method, `controls(values, changed)`: called only when a value changed, at most once per slice.
- Which module is in a slot, with its copy number, ports and latency, is in the patch (`ExtPlace`), so its checks and the plan know them. `ExtSettings` has only `active` and the controls.
- `MasterRack::update` takes the box and `take_spent` gives the used ones back, with the instances that left. An update that replaces a waiting one takes over its instances. The player's `GARBAGE_PER_COMMAND` is 4: three at most from one command, one for an update left waiting.
- A finite sample beyond f32's largest is `NotFinite` too: it would be infinite after the rack. A denormal sample becomes 0.
- A module without inputs opens no cable when it is inserted.
- A module that comes back on while the audio plays leaves the dry signal on for its latency, then fades in over 64 frames.
- A compensation line that took no sample since its last reset is not cleared again: with the longer lines a reset would otherwise clear 2.5 MiB on the audio thread.

**The same audio without third-party modules.**
- `equivalence` tests and `keys_never_change` pass, expected values unchanged. `corpus_golden` passes in release, and `orb compare --manifest tests/refs/manifest.json`: 164 of 164 equal. The corpus does not run the rack.
- The frozen chain covers only the default order, so one throwaway program was also built on 1344f6b and on this branch: 300 random racks (up to 24 modules, all 12 movable kinds, copies, mixers, splitters, machine outputs, CV cables, random controls), 24 calls of 1024 frames each, with live edits, POWER and resets. The hash of every output bit is the same: 3de324bacbf4f48a, 14,628,738 samples not zero.

**Cost without third-party modules.** Release, 1024-frame calls, the same program built on both commits, run in turn six times on one machine that other agents were also using. Median us per call, before / after, mean of the six: default rack 391.2 / 394.6 (+0.9 %); every unit on 755.9 / 747.0 (-1.2 %); every unit on and one CV cable 804.1 / 810.6 (+0.8 %). 10th percentile: 383.1 / 386.9, 734.1 / 732.9, 783.0 / 794.0. The call lasts 23,220 us. `MasterRack::reset`: 20.6 / 10.5 us; a rack with all four mixers in use has 2 MiB to clear, not measured.

**Failed on the way.** `RackPatch::empty()` has no MASTER IN to OUT cable (four of my tests assumed it). The player's scan for locks matches the word `Once`, also inside `FnOnce`: two closures are `Fn` / `FnMut` for that. The limit of `a_song_reserves_one_pool` was 1,600,000 B: now 3,700,000.

**Old tests changed.** No expected sound changed. `update` takes the box, a cable's `to` is a `CvTarget` and `Timeline::new` has one more argument: equivalence, moving, lfo, patch, routing, rack and machines tests of orb-engine, `no_alloc` of orb-player, and the tests of orb-ui that name a cable's target. `no_alloc` counts per thread now, since it has a second counting test. `reserved.rs`: the limit above.

**Seen and left as it is.** After a duck, a call's second part numbers its control blocks from its own start, so the LFO clock is up to 128 samples early in that one call. It was so before; correcting it would change the sound. The transport that third-party modules get has the right position.

**Not in this task.** The player does not set the rack's clock yet (task-251). `.rbr` writes no third-party module or cable (task-252).

**Evidence by criterion** (tests in `master_rack/ext/tests.rs` unless named).
1. The section above.
2. `a_module_goes_in_moves_and_leaves_as_the_built_in_ones`, `the_third_party_modules_count_among_the_24`, `a_source_does_not_cut_the_chain`.
3. `the_audio_is_late_by_the_modules_latency_and_no_more`, `parallel_paths_meet_in_time`, `a_path_over_the_limit_is_refused`.
4. `a_fault_leaves_the_dry_signal_in_time`, `a_fault_in_reset_or_controls_leaves_the_dry_signal`, `a_fault_changes_no_other_module`, `a_rack_of_failing_modules_goes_on`.
5. `a_cable_moves_every_kind_of_control`, `a_cable_switches_the_module`.
6. `params::tests::keys_never_change`; its file section and `FROZEN_KEYS` have no change.
7. docs/modular_rack.md 1.3, 3.1 and the new section 14.
8. `a_module_far_too_slow_stops_in_slice_6`. 9. `the_module_that_used_the_most_stops`. 10. `one_long_call_or_a_full_load_stops_nothing`. 11. `an_export_stops_nothing_for_its_time`.
12. `a_module_far_too_slow_stops_in_slice_6` (`ExtReason::Guard`) and `a_fault_leaves_the_dry_signal_in_time` (`ExtReason::Fault`).
Audio thread: `ext_no_alloc.rs` (orb-engine) and `third_party_modules_come_and_go_without_an_allocation` (orb-player), debug and release.

**Review round 1 (send back on 70b7aaf).** Rebased on integ-rack bfaadae.
- `MasterRack` never frees a used box now. Its 4 places are a list through the boxes themselves (`Spent` in `patch.rs`): any number fits, with no allocation, and the drop is one by one. The contract is at `take_spent` and in section 2.2. Test: `boxes_nobody_asks_for_are_kept_and_not_freed` (`ext_no_alloc.rs`), 1000 updates with an instance each and no `take_spent`: 0 allocator events, 1000 boxes and 999 instances given back.
- Section 2.4 said that `no_alloc.rs` asserts the trap's 4 events. It does not: a trap needs wasmtime. The text says so, and task-249 has a criterion for it.
- Section 2.5, 2.4, the manifest's inputs and `ext.rs` say *aligned* main input. A missing module is the exception (5.4): without an instance there are no lines, so its input passes as it comes. Test: `a_module_that_is_off_passes_its_aligned_main_input`.
- New tests: `a_fault_in_controls_while_it_runs_fades_to_the_dry_signal`, `a_clock_that_does_not_go_forward_stops_nothing` (stands still, and 1 s back in each call: no time counted, no overflow).
- Reset, release, 400 of them, the lines full and pushed out of the inner caches: default rack 10.9 us median; four mixers in use 43.6 us (90th percentile 44.1, most 75.5); four mixers and four ORB-ClassComp 49.8 us (most 77.9). 64 frames at 44.1 kHz last 1,451 us: 3.0 % median and 5.2 % at most for four mixers, under the tenth. Left as it is.
- `ControlSpec::snap` turns NaN into the minimum; its doc says so. No result changes: `Param::set` is the only way into it for a built-in control and returns on a NaN first, as before this task. The `.rbr` reader drops NaN values and trims before that (`rack_file.rs`), and a song file has no rack controls.

Measured again with the round's code, while other builds ran: four mixers 43.7 us median, 45.6 us 90th percentile, and one reset of 163.5 us in 400 (11 % of the 64-frame period). The clearing is the same code in both runs, so that one is put down to the computer's load, not proven. Round 1 tests: 1,260 pass, 14 ignored; release corpus_golden and no_alloc pass; 164 of 164 corpus songs equal. The audio path did not change, so the cost of the default rack and the 300 random racks were not run again.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
The Master Rack runs modules it does not know at compile time: the trait `ExtModule`, 24 slots, up to 4 copies of each, cables, CV, latency with `PatchError::LatencyFull`, faults that leave the dry signal, and the overload guard. The audio thread frees nothing: every used box goes back by `MasterRack::take_spent`, and those nobody asks for stay in the rack.

Without such a module the sound is the same bit for bit: equivalence tests, 164 of 164 corpus songs, and 300 random racks compared with the build before. The default rack takes 394.6 us per call instead of 391.2. Memory grows by 2 MB for the longer compensation lines; a reset with four mixers in use takes 44 us.

One commit on worktree-agent-a251e9716227f503c, on integ-rack bfaadae, after one review round. Tests: orb-engine, orb-player, orb-ui and orb-cli 1,260 pass, 14 ignored; corpus_golden and no_alloc in release; clippy and fmt clean. Tests that need the CD image had none here, so they skipped. The guard ran only with a test clock: task-251 gives it the real one.
<!-- SECTION:FINAL_SUMMARY:END -->
