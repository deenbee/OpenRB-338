---
id: TASK-213
title: 'Master Rack engine: splitter, mixer and latency where paths join (part 2)'
status: Done
assignee:
  - '@agent-complex'
created_date: '2026-12-13T17:29:13Z'
updated_date: '2026-12-14T02:11:57Z'
labels:
  - engine
  - player
milestone: m-9
dependencies:
  - TASK-204
references:
  - docs/modular_rack.md
  - crates/orb-engine/src/master_rack.rs
  - crates/orb-engine/src/master_rack/modules.rs
priority: high
type: feature
ordinal: 218500
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why

The user decided (task-201) that the modular Master Rack offers a splitter (1 input, 2 outputs) and a 4-channel mixer, so that audio can run in parallel paths. On 2026-12-13 the user asked to split the original task-204 into two smaller tasks; this is **part 2**. Part 1 (task-204) builds the patch model, auto-route, the run plan and the real-time swap for patches without parallel paths. This task adds the routing modules and the latency compensation where parallel paths join.

## Context

- Design: `docs/modular_rack.md` (task-202), sections 1.5 (the mixer: 4 stereo inputs with LEVEL -60 off to +6 dB and balance PAN, an exact sum at defaults; registry keys mixer.chN.level_db and mixer.chN.pan appended to the frozen list), 3.3 (one cable per input and output; fan-out only through the splitter), 5 (latency: L_in, A, d, L_out per slice from fixed arrays; compensation lines of 2048 samples for the mixer inputs and the ClassComp key; the worked example in 5.5) and 6.5 (memory reserved at creation).
- task-204 (part 1) leaves the splitter and mixer kinds out or not insertable, and keeps the key and export latency right only for patches without parallel paths.
- Engine rules (AGENTS.md): f64 inside, f32 where stored, no FMA, operand order; the audio thread allocates nothing.

## Scope

- The splitter and the 4-channel mixer as module kinds (copies within the limits), insertable and auto-routable as the design states.
- Their registry keys (mixer.chN.level_db, mixer.chN.pan) added to the frozen list.
- Per-path latency compensation where paths join at the mixer, for the sidechain key at every ORB-ClassComp, and the total latency for the export, for any patch.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 The splitter (1 to 2) and the 4-channel mixer are module kinds within the copy limits, insertable and auto-routed as docs/modular_rack.md states
- [x] #2 The mixer at -60 dB is an exact zero gain and at 0 dB centered an exact sum (test)
- [x] #3 Modules run in topological order with parallel paths; a test covers splitter to two paths to mixer
- [x] #4 Parallel paths of different latency are aligned where they join (a test sums a dry path and a delayed path at the mixer with no comb: the impulse response is a single impulse), the sidechain key is aligned at every ORB-ClassComp, and the export compensates the total latency (the worked example of docs/modular_rack.md 5.5 as a test)
- [x] #5 The registry keys mixer.chN.level_db and mixer.chN.pan are in the frozen list and the coverage test covers them
- [x] #6 The no_alloc test covers a patch with a splitter and a mixer; the default patch is still sample-equal to the task-203 test; corpus_golden passes in release; docs/modular_rack.md records what part 2 implements
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. patch.rs: ModuleKind gains Splitter (1 in, 2 out, no unit) and Mixer (4 in, 1 out, Unit::Mixer) before MasterOut (COUNT 15, NODES 60 <= 64); MOVABLE 13 kinds; MAX_INPUTS 4; MAX_BUFS = 3 + 24 + 4 (the splitters' second outputs). Insert/move/remove/auto-route already use the main ports (output 0, input 0), healing X -> Y from in1/out_a; tests for the limits, auto-route, the design's 4 examples with a splitter, fan-out only through the splitter.
2. params.rs: Unit::Mixer (key mixer, plate MIXER), MixerSettings { ch: [MixerChannel { level_db, pan }; 4] } in MasterRackSettings; rows mixer.chN.level_db (-60..+6 dB, linear) and mixer.chN.pan (-1..1) appended at the end of the table and of FROZEN_KEYS; varied() moves them.
3. modules.rs: SplitterModule (copies), MixerModule: per channel smoothed L/R gains (target 0.0 exactly at <= -60 dB, snapped to 0.0 below 1e-30; balance pan gl = min(1, 1-p), gr = min(1, 1+p)), out = in1*g1 + in2*g2 + in3*g3 + in4*g4 in f64 in that order, and its four compensation lines of COMP_LINE stereo f64 on the heap (reset in place, no allocation on the audio thread). SliceCtx gains in_delay per input.
4. master_rack.rs: Timeline gives per step and input d = A - L_in (5.1); run() gathers up to 4 input buffers and up to 2 output buffers per step; Slots gets splitter and mixer slots; the ClassComp key keeps d_key = A.
5. Equivalence: the legacy conversion and the random settings skip Unit::Mixer (same scenarios as before, the frozen copy has no mixer); orb-ui: unit_name gets Mixer, and the two UI tests that count one CV jack per registry control exclude the mixer until its plate exists (task-208).
6. Tests: mixer -60 dB exact zero, 0 dB centered exact sum; plan order with splitter -> two paths -> mixer; impulse through dry + limiter (64) paths summed as one impulse; two ClassComps in parallel paths with SOLO keyed in time; the 5.5 worked example (L_out, d, d_key, latency 256, export drop) ; no_alloc with splitter and mixer inserted while playing.
7. docs/modular_rack.md: section 12 'what part 2 implements'; run cargo test, corpus_golden release, clippy, nightly fmt; rebase; one commit.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-a201d446175e80f85 (worktree .claude/worktrees/agent-a201d446175e80f85), based on main d0f4668.

Implementation notes (task-213):
- patch.rs: ModuleKind::Splitter (1 in, 2 out, unit None) and ModuleKind::Mixer (4 in, 1 out, Unit::Mixer) before MasterOut; COUNT 15, NODES 60 (<= 64, RunPlan::occupied u64), MOVABLE 13; MAX_INPUTS 4; MAX_BUFS 3 + 24 + 4 = 31; SPLITTER_OUT_A/B. Insert/move/remove/auto-route needed no change: they already use output 0 and input 0 (out_a, in1); healing of a mixer is in1's source -> out's target, of a splitter in -> out_a's target, the other cables come off.
- master_rack.rs: MixerSettings { ch: [MixerChannel { level_db, pan }; 4] } as bank field mixer; MixerChannel::gains (0.0 exactly at <= -60 dB, 1.0 exactly at 0 dB centered); Timeline::delay per step and input d = A - L_in, passed as SliceCtx::in_delay; run() gathers the step's 4 input buffers and hands all of its own output buffers; Slots gains splitter and mixer slots. The ClassComp key keeps key_delay = A (already the max over inputs).
- modules.rs: SplitterModule (copies), MixerModule (8 smoothed gains, 4 lines of COMP_LINE stereo f64 in one heap Box<[[f64;2]]> of 4*2048, reset in place).
- Failed hypothesis: the design's zero snap only (1e-30) was not enough for 'exact sum at 0 dB' after a glide: the one-pole step cur += (t - cur)*k stalls about 5e-14 short of 1.0 (step below half an ulp; k = 1 - exp(-1/441) ~ 0.00227), so a channel back at 0 dB gave 0.6435726 vs 0.6435727 at the tail. A relative 1e-15 threshold still failed (stall point is ~5e-14). Fix: snap to the target when the step no longer moves the gain (g == before), plus the 1e-30 zero snap. Recorded in docs/modular_rack.md 12.
- Test bug fixed: the glide test first primed the rack at -60 (priming takes the first slice's target); it now runs 64 frames at 0 dB first.
- Equivalence (task-203 test): frozen_params() leaves Unit::Mixer out of the random settings, the random CV targets and to_legacy, so the 200 scenarios are those of task-203; the Debug comparison drops ', mixer: ...'. Passes unchanged.
- orb-ui: unit_name gets Mixer; every_control_has_one_jack and the hole-count test exclude the mixer's controls (no plate until task-208).
- Tests: crates/orb-engine/src/master_rack/patch/routing_tests.rs (7 tests), FROZEN_KEYS + varied() in params/tests.rs, no_alloc with splitter + mixer + a limiter on out_b inserted while playing, mixer levels/pans moved, then removed.

Verification (2026-12-13):
- Disk: L: was full (os error 112) during the first full run; removed this worktree's own target/ (5.8 GB, regenerable) and built with CARGO_TARGET_DIR in the session scratchpad on C:.
- First full run: 916 passed, 2 failed, both consequences of this task: orb-ui the_free_jacks_light_up_while_a_cable_is_dragged (counted one jack per registry control: 137 vs 129, the 8 mixer controls have no jack until task-208) -> excludes Unit::Mixer; orb-player tests/reserved.rs a_song_reserves_one_pool (Player::new 4708900 B, the rest above 4 pools 1508900 B > bound 1000000; the four mixers' lines are 512 KiB of the growth, reserved up front by design 6.5) -> bound 1_600_000 with the measured number in its comment.
- Final: cargo test --no-fail-fast: 918 passed, 0 failed, 10 ignored. cargo test --release -p orb-engine --test corpus_golden: 4 passed (diag, app, shipped). cargo clippy --all-targets -- -D warnings: clean. cargo +nightly fmt --all --check: clean. The task-203 equivalence test (master_rack::equivalence) passes unchanged. ORB_CD_ISO not set (CD-gated tests skip as designed).

Review round 1 (send back, 2026-12-13): three fixes, amended into the one commit.
1. docs/modular_rack.md 6.5 still said the rack reserves under 1 MB. It now gives the measured total from reserved.rs: Player::new 4708900 B = 4 x 800000 B event pools + 1508900 B rest; of the rest 524288 B are the four mixers' 16 compensation lines (4 x 4 x 2048 x 16 B) and about 984612 B what part 1 already reserved. That justifies the test bound 4 pools + 1600000 B. Section 12 points to it.
2. MixerModule::process (modules.rs): a debug_assert that every in_delay < COMP_LINE before the release clamp; the const assert by COMP_LINE in master_rack.rs stays.
3. Follow-up for task-208, whose description does not say it: the orb-ui tests every_control_has_one_jack (crates/orb-ui/src/masterrack/patch.rs) and the hole count and lit-jack count tests (crates/orb-ui/src/masterrack.rs) pin the 8 Unit::Mixer controls to zero CV jacks. task-208 must give the mixer's controls their CV jacks and flip those tests back to one jack per registry control. Also recorded in docs/modular_rack.md section 12.

Review round 1 checks: cargo test --no-fail-fast 918 passed, 0 failed, 10 ignored; corpus_golden release 4 passed; clippy -D warnings clean; nightly fmt --check clean.
<!-- SECTION:NOTES:END -->

## Comments

<!-- COMMENTS:BEGIN -->
author: @supervisor
created: 2026-12-14T02:11:57Z

---

Merged by @supervisor on 2026-12-13 after review round 2 (merge verdict). Supervisor checks on 7f7dae2: cargo test --no-fail-fast 73 binaries, 918 passed, 0 failed, 10 ignored; corpus_golden release 4 passed; clippy -D warnings clean; nightly fmt --check clean. Open non-blocking: params/tests.rs keys_never_change checks FROZEN_KEYS by membership, not order; task-208 must flip the orb-ui jack-count tests for the mixer (docs/modular_rack.md section 12).

---
<!-- COMMENTS:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Part 2 of the Master Rack engine. It adds the splitter and the 4-channel mixer, and it aligns the latency where paths join, for any patch. Branch worktree-agent-a201d446175e80f85, one commit on main d0f4668.

AC1: ModuleKind::Splitter (1 in, 2 out) and ModuleKind::Mixer (4 in, 1 out) are movable kinds, 4 copies each within the 24 (patch.rs). They are auto-routed on their main ports (out_a, in1), with healing on remove. Fan-out goes only through the splitter. Tests: the limits, the auto-route and the design's section 4 examples with a splitter, including the rule 4 cycle example as written.

AC2: MixerChannel::gains gives exactly 0.0 at -60 dB or below and exactly 1.0 at 0 dB centered. Output = in1*g1 + in2*g2 + in3*g3 + in4*g4 in f64, in that order. The gain smoothers snap to the target at the end of a glide, so a channel brought back to 0 dB gives the exact sum again (the design's zero snap alone was not enough; docs 12). Test: the_mixer_is_an_exact_sum_and_off_is_an_exact_zero.

AC3: Kahn ordering with a splitter feeding two paths into a mixer, plus the sound of it (twice the program, bit for bit).

AC4: Timeline::delay gives d = A - L_in per input, and MixerModule has 4 heap compensation lines of COMP_LINE. Tests: a dry path and a limiter path (64) leave the mixer as one impulse (calls of 1024, 7, 32 and 333 frames), and the export returns it to its own frame. Two ORB-ClassComp in parallel paths with SOLO (A = 64 and 0) give one key impulse. The worked example of section 5.5 gives A per module, d(in2) = 88, d_key = 192 and latency 256, 152 with LIMAX #1 off and 88 again with a CV cable on its ON, and the export equals the live render moved 256 frames earlier.

AC5: Unit::Mixer and the 8 keys mixer.chN.level_db/pan are appended to the table and to FROZEN_KEYS, and the field coverage test covers them.

AC6: the no_alloc test inserts a splitter, a mixer and a limiter on out_b while playing, then moves the levels and pans and removes them. The task-203 equivalence test passes unchanged (mixer controls left out of its scenarios). corpus_golden passes in release. docs/modular_rack.md section 12 records part 2.

Also changed: two orb-ui tests count the CV jacks without the mixer controls, which get no plate until task-208. orb-player reserved.rs bound raised to 4 pools + 1.6 MB (measured 1508900 B; the mixers' lines account for 512 KiB of it, design 6.5).

Tests: cargo test 918 passed, 0 failed, 10 ignored. corpus_golden release 4 passed. clippy clean. nightly fmt clean.
<!-- SECTION:FINAL_SUMMARY:END -->
