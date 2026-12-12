---
id: TASK-202
title: 'Modular Master Rack: design document'
status: Done
assignee:
  - '@agent-complex'
created_date: '2026-12-12T22:41:30Z'
updated_date: '2026-12-12T23:08:52Z'
labels:
  - engine
  - ui
  - docs
milestone: m-9
dependencies:
  - TASK-201
  - TASK-212
references:
  - docs/master_rack.md
  - crates/orb-engine/src/master_rack.rs
  - crates/orb-ui/src/masterrack/back.rs
  - crates/orb-ui/src/rack_file.rs
priority: high
type: spike
ordinal: 216000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why

m-9 turns the fixed Master Rack into a modular rack (decisions in task-201). The engine, file format and UI tasks that follow need one written design to agree on before code: how a module looks to the engine, how the graph is built and run without allocating, how latency is compensated, how instances are keyed, and what `.rbr` version 3 holds. Writing it first avoids three agents inventing three models.

## Context

- Fixed chain today: `MasterRack::run` in `crates/orb-engine/src/master_rack.rs` (one per-sample loop; smoothing, meters accumulated in `Acc`; per-unit state in `MasterRack`), `delay_paths()` and `DelayPaths`, the sidechain key delayed by `VINYL_DELAY` + `ROTARY_DELAY` before ORB-ClassComp, `latency_samples` used by the export.
- Units with their own files: `master_rack/rotary.rs`, `classcomp.rs`, `lfo.rs`; registry `params.rs` with `FROZEN_KEYS` (stable string keys such as `eq.band3.freq`) and `apply_cv`.
- CV: `CvPatch` (17 output slots), `delay_paths()` keeps a CV-switched delaying unit in the path.
- UI: `crates/orb-ui/src/masterrack.rs` (fronts), `masterrack/back.rs` (UNITS = 12, fixed list), `masterrack/patch.rs` (cable drag), `rack_file.rs` (.rbr v2), `settings.rs` (ui.toml `rack_*`).
- docs/master_rack.md sections 1-3d, 5, 8.

## Scope: write `docs/modular_rack.md` (Spanish, like docs/master_rack.md) covering

1. Module model: a `RackModule` trait (or an enum of module kinds, whichever keeps no-alloc and no dynamic dispatch cost acceptable; justify), its audio ports (stereo in/out; splitter 1→2; mixer 4→1 with per-channel level and pan or none: specify), its CV ports, its latency, reset, meters, and how existing units map onto modules (which current "unit" becomes which module: e.g. input trim + Sub Clean + stereo, today one plate).
2. Fixed modules: MASTER IN (ReBirth mix out, 808 and 909 key buses out), meters, MASTER OUT (one stereo in). ORB-LFO2000 becomes a movable module with CV outputs only.
3. Patch model: module instances (max 4 per kind, 24 total), audio cables (an input takes one cable; an output can feed several or not: decide and state), CV cables as today but addressed per instance; the processing order is a topological sort; a cable that would make a cycle is refused.
4. Auto-route rules (task-201 item 2): what happens on insert between two modules, on remove (reconnect neighbours?), on move, and when the user has re-cabled by hand (auto-route touches only the cables it would have made).
5. Latency compensation: per-path delay so that paths joining at a mixer (and the sidechain key) are aligned; the rack's total latency for the export; how a CV-switched delaying module keeps the timeline fixed (generalize `delay_paths()`).
6. Real time: the patch is compiled to a run plan off the audio thread and swapped in without locks or allocation (e.g. preallocated slots plus an atomic swap, or the existing settings handoff in orb-player: find and describe it); state of a module survives a re-patch when the module stays; what happens to audio during a swap (no click: state a rule).
7. Instance keys in the registry: instance 1 keeps today's keys (`eq.band3.freq`), instance n>1 is `eq#n.band3.freq`; migration of v1/v2 `.rbr` and ui.toml.
8. `.rbr` version 3 and ui.toml: modules with kind, instance, position and settings; audio cables; CV cables and trims; how v1/v2 load as the default patch; factory presets as patches.
9. The equivalence test: the default patch with any settings gives the same samples as the current fixed chain (compare against a frozen copy of the current `run`, or against renders captured before the refactor: choose and state).
10. A task breakdown check: confirm or adjust the split into task-203..task-208 and their dependencies, and list anything they miss.

Mark what is decided by the user (task-201) and what is a design choice of this document. A question that only the user can answer becomes a `Decide:` task (`--type spike -l decision,engine -a @pingw33n`) that this task depends on; do not decide it yourself.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 docs/modular_rack.md exists and covers the ten points of the scope, each marked as the user's decision (task-201) or a design choice
- [x] #2 The real-time section names the existing settings handoff between the UI and orb-player's audio thread, with file and function, and shows how a patch swap allocates nothing on the audio thread
- [x] #3 The latency section gives the compensation rule with a worked example (two parallel paths of different latency joining at the mixer, and the sidechain key)
- [x] #4 The equivalence-test section states how the default patch is proven sample-equal to today's fixed chain
- [x] #5 The task breakdown task-203..task-208 is confirmed or adjusted, with any change applied to those tasks through the backlog CLI and listed in the notes
- [x] #6 Any question only the user can answer is a Decide: task assigned to @pingw33n that this task depends on
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. Read task-201 (binding decisions), task-202..208, docs/master_rack.md and the code: MasterRack::run / process_stereo_keyed / control_block / delay_paths / latency_samples / process_interleaved_f32_keyed (orb-engine master_rack.rs), params.rs (Param access, ParamId, apply_cv), lfo.rs (CvPatch), rotary.rs, classcomp.rs; orb-player lib.rs (Command::MasterRack, Audio::apply, Garbage, no_alloc test); orb-ui back.rs (UNITS), menu.rs send_rack, rack_file.rs (v2), settings.rs (rack_*).
2. Write docs/modular_rack.md (Spanish) with the ten points, each item marked [U] (user, task-201) or [D] (design choice): module model (trait + enum dispatch, per-kind pools), fixed modules, patch model, auto-route, latency (rule + worked example), real time (the existing rtrb command + garbage handoff), instance keys, .rbr v3 + ui.toml, the equivalence test, the task breakdown check.
3. A question only the user can answer becomes a Decide task (task-202 and the blocked task depend on it).
4. Adjust task-203..208 with the backlog CLI; list each change in the notes.
5. Check the ACs, final summary, Done; one commit docs: ..., rebased on main; git diff main --stat check.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-ae07e02006698bf39 (worktree .claude/worktrees/agent-ae07e02006698bf39, based on main e4fcb4f).

Research (main e4fcb4f):
- MasterRack::run (master_rack.rs 1946-2396) is one per-sample loop; every smoother (sm_trim .. sm_cc_out) steps each sample even when its unit is off; one global `primed`; the limiter's delay line is fed even when the limiter is off (lim_path decides only the output); key_delay = VINYL_DELAY + ROTARY_DELAY from delay_paths() per run call; meters: input peak after the trim, output/LUFS/correlation after the limiter (Acc, finish_meters). These are the rules of docs/modular_rack.md 1.4.
- The input plate (back.rs NAMES[3] "INPUT / SUB CLEAN / STEREO") holds units that are not neighbors in the chain (trim, Sub Clean, then ORB-EQ1, then STEREO): it cannot be one in/out module without moving the EQ, which breaks sample equality. Made task-212 (Decide) for the user.
- Settings handoff: Player::set_master_rack -> Command::MasterRack(Box<MasterRackSettings>) over rtrb (COMMANDS 1024) -> Audio::call drains while garbage.slots() >= GARBAGE_PER_COMMAND -> Audio::apply copies settings, recalculate_filters, throw(Garbage::MasterRack) -> Player::collect_garbage drops it on the UI thread (orb-player/src/lib.rs 257-260, 608-610, 692-756, 891-895; orb-ui menu.rs send_rack 823).
- Gap found: crates/orb-player/tests/no_alloc.rs sends no Command::MasterRack and never activates the rack (no "rack" in the file), so the rack's no-alloc claim is untested today. Added to task-203.
- Registry Param access is fn(&MasterRackSettings) -> &f32: the design keeps it by using one MasterRackSettings per instance ("banks", 7.1).
- Today the export rebuilds a rack per export (process_interleaved_f32_keyed) and compensates latency_samples; MasterRack::default() builds on the stack (must move to the heap with the pools, 6.5).

Design choices (all marked [D] in docs/modular_rack.md): static trait + enum dispatch over per-kind pools of 4; f64 StereoBuf between modules; slices of LFO_BLOCK; one cable per input and per output (fan-out only via the splitter); auto-route without an auto flag; latency rule L_in/A/d/L_out computed per slice on the audio thread; RunPlan compiled off-thread and carried with the settings in one Command::MasterRack(Box<RackUpdate>); 2 x 64-sample duck on topology change only; banks for instances; .rbr v3 with rack array, per-instance tables, [[audio]]; ui.toml keeps today's rule plus rack_patch; equivalence via a frozen self-contained legacy copy in a cfg(test) module.

Considered and rejected: Box<dyn RackModule> (allocates on insert); one enum of module states in 24 slots (every slot as big as Vinyl, state moves with the module); fan-out from any output (makes the user's splitter pointless and differs from the CV cables); comparing only against captured hashes (fixed cases only); compiling the plan on the audio thread (possible without allocation, but keeps work and validation off the callback).

Backlog changes (task-203..208):
- task-212 created (Decide, @pingw33n): the input plate; options A (split, trim to MASTER IN; recommended), B (dual-section plate), C (reorder, not sample-equal).
- task-202: depends on task-201, task-212.
- task-203: description + "From the design" (1.4 rules, task-212, frozen copy, no_alloc gap); depends on task-202, task-212; AC2 reworded (frozen copy, bit for bit samples and meters); new AC4 (no_alloc with the rack active and Command::MasterRack).
- task-204: description + design section (RackSettings with banks, one cable per jack, MASTER OUT silence, mixer keys added here, latency, RackUpdate/RunPlan, duck, garbage slot, memory); AC2 adds one cable per input and output; AC4 adds the worked example of 5.5 as a test; AC5 adds the duck test.
- task-205: description + design section (banks, ParamRef, eq#1 read rule, CV output keys, 68 CvPatch slots; mixer keys are task-204's).
- task-206: description + design section (section 8 schema, ui.toml rack_patch/rack_lfos, presets); new AC5 (v3 without audio -> series chain; bad modules and cables dropped and counted).
- task-207: description + design section (fixed order, input plate per task-212, instance labels, METERS shows the lowest instance); depends on task-205, task-212.
- task-208: description + design section (one cable per jack, key808/key909 ordinary jacks, internal key not drawn, mixer front controls).
- Nothing missing that needs a task in m-9; ideas outside m-9 listed in doc section 10 (KEY IN jack, undo, CPU load test with 24 modules, removing the legacy copy).

AC evidence:
- AC1: docs/modular_rack.md sections 1-10 = the ten scope points; every item carries [U] (task-201), [D] (design) or [?] (task-212).
- AC2: section 6.1 names Player::set_master_rack, Command::MasterRack, Audio::call, Audio::apply, Garbage::MasterRack, Player::collect_garbage (crates/orb-player/src/lib.rs) and menu.rs send_rack; 6.2-6.5 show the swap: the box is allocated and freed on the UI thread, the audio thread only swaps (mem::swap) fixed-size Copy data and resets preallocated slots.
- AC3: section 5.1 the rule, 5.5 the default patch (232 key delay, 296 total = today's) and the splitter/mixer/key example (d = 0 and 88 at the mixer, key 192, total 256).
- AC4: section 9 (frozen self-contained copy of main e4fcb4f in master_rack/legacy/, 200 seeded scenarios, bit for bit samples and meters, latency_samples, export path).
- AC5: changes applied with the backlog CLI (script adjust_tasks.sh in the scratchpad) and listed above; git diff shows task-203..208 changed.
- AC6: task-212 (Decide, @pingw33n, spike, labels decision,engine,ui, m-9); task-202, task-203 and task-207 depend on it.

Review round 1 (send back), fixes in docs/modular_rack.md, amended into the one commit:
- task-212 decided by the user on 2026-12-12 (option A): task-212 final summary, AC checked, Done; the doc states A as [U] in the marks list (l.13-14), table 1.1, 1.2 (rewritten as the decision, the one approved exception to the size-and-look rule), 1.3 (13 kinds, SUB CLEAN and STEREO separate), 2.2 MASTER IN, 7.2, the 8.1 example and section 10.
- 1. Added task-201's "the rack keeps its current size and look" to the [U] constraints (l.18-20), and 1.2 names the input plate split as the one user-approved exception.
- 2. 6.3 rewritten: every Command::MasterRack replaces `next` (settings and plan travel together, last wins, FIFO), compared after the drain; a swap finishes within the same 1024-frame call, so none is half-done when the next command arrives. task-204 new AC7 tests it.
- 3. Section 4 rule 4 [D]: an auto-route cable that would close a cycle through hand cables is skipped, the operation is not refused (input cable tried first, then output), with an example; "Mover" applies the same rule. task-204 new AC3 tests it.
- 4. 2.1: a paragraph on the module column (left, show/hide, widens the window, drag to insert/move/remove, Remove action, copy limits shown, fixed modules locked), pointing to task-207.
- 5. 2.1 says METERS above MASTER IN keeps today's look and departs from task-201's word order.
- 6. Markers added: 5.2 [D], 5.3 [D], 5.4 [D], 5.5 [D], 6.1 (today's code, kept [D]), 6.6 and 6.7 ([U] rule, [D] how), 7.3 [D], 7.4 ([U] v1/v2 sound the same, [D] how), section 10 [D].
- 7. Section 10: task-212's dependents are task-202, task-203 and task-207.
- 8. 1.3: Vinyl about 9 KiB = 8 KiB of its two 512-f64 buffers (2 x 512 x 8 B) plus its 12 filters, phases and smoothers.
- 9. 1.5: -60 dB on the mixer is an exact zero gain (target 0.0, the smoother snaps to 0.0 below 1e-30); 0 dB centered is an exact sum. task-204 new AC8 tests it.
<!-- SECTION:NOTES:END -->

## Comments

<!-- COMMENTS:BEGIN -->
author: @supervisor
created: 2026-12-12T23:08:52Z

---

Merged by @supervisor on 2026-12-12 after review round 1 (send back: the look constraint and task-212's decision, the pending-swap rule, auto-route cycles, the module column, five low items; all fixed) and the reviewer's merge verdict on 37aca94. Based on main 5b450f4. Docs and backlog only; no tests run.

---
<!-- COMMENTS:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Wrote docs/modular_rack.md (Spanish), the design of the modular Master Rack (m-9), covering the ten scope points with every item marked [U] (task-201, task-212) or [D] (design): module model (static RackModule trait + enum dispatch over per-kind pools of 4, f64 stereo ports, the rules that keep the split sample-equal), fixed modules (MASTER IN with the input trim, mix and 808/909 key outputs; METERS; MASTER OUT; the internal sidechain key) and the module column, patch model (RackSettings with per-instance banks, one cable per jack, cycle refusal, topological order), auto-route rules for insert/remove/move (a cable that would close a cycle is skipped), latency rule with worked examples (default patch gives today's 232/296; a splitter/mixer patch gives d = 88 and a 256 total), real time through the existing rtrb command/garbage handoff (Command::MasterRack(Box<RackUpdate>) with a RunPlan compiled off the audio thread, every command replaces the pending one, a 2 x 64 duck on topology changes only, under 1 MB reserved up front), instance keys (eq#2.band3.freq; instance 1 unchanged), .rbr v3 with a TOML example and ui.toml, and the equivalence test (a frozen self-contained copy of the fixed chain, 200 seeded scenarios, bit for bit).

The user's question, task-212 (the input plate), was decided on 2026-12-12: option A (trim to MASTER IN, SUB CLEAN and STEREO separate plates); task-212 is Done in this commit. Adjusted task-203..208 (descriptions, ACs, deps; listed in the notes). Found that orb-player's no_alloc test never activates the rack (added to task-203). Review round 1 fixed (notes).

Branch worktree-agent-ae07e02006698bf39, one commit. Tests: none (docs and backlog only).
<!-- SECTION:FINAL_SUMMARY:END -->
