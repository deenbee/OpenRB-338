---
id: TASK-204
title: 'Master Rack engine: the patch model, auto-route and patch swap (part 1)'
status: To Do
assignee:
  - '@agent-complex'
created_date: '2026-12-12T22:41:41Z'
updated_date: '2026-12-13T17:28:53Z'
labels:
  - engine
  - player
milestone: m-9
dependencies:
  - TASK-203
references:
  - docs/modular_rack.md
  - crates/orb-engine/src/master_rack.rs
  - crates/orb-player/src/lib.rs
priority: high
type: feature
ordinal: 218000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why

With the units as modules (task-203), the engine needs the patch itself: which modules are in the rack, in which order, and how audio flows between them, as decided in task-201 (several copies with a limit, auto-route plus hand cables, splitter and mixer, fixed MASTER IN / meters / MASTER OUT).

## Context

- Design: `docs/modular_rack.md` (task-202), sections 3 to 6 and 9.
- Limits: 4 copies per module kind, 24 modules in total; memory reserved up front; the audio thread never allocates (orb-player `no_alloc` test).
- Latency: today `delay_paths()` and the sidechain key delay keep the timeline fixed; the export compensates `latency_samples`. With free routing, parallel paths that join must be aligned.
- Instance keys in the registry are task-205; here instances may be addressed by index only.

## Scope

- Patch model in orb-engine: module instances, audio cables, CV cables per instance, the run order (topological), refusal of a cycle, auto-route operations (insert, move, remove) as engine-side functions the UI will call.
- The splitter and the 4-channel mixer modules.
- Per-path latency compensation and the total latency for the export; the sidechain key routed from MASTER IN to every ORB-ClassComp instance.
- Building the run plan off the audio thread and swapping it in without allocation or locks, as the design states.

## From the design (task-202)

- Settings: RackSettings { active, banks: [MasterRackSettings; 4], patch: RackPatch, cv } (docs/modular_rack.md 3.1); active and cables leave MasterRackSettings, which becomes one bank.
- One cable per input and one per output; fan-out only through the splitter (3.3). MASTER OUT without a cable is silence (2.2). Auto-route rules: section 4 (no auto flag on cables).
- The mixer: 4 stereo inputs with LEVEL (-60 off to +6 dB) and balance PAN, an exact sum at defaults; its registry keys mixer.chN.level_db and mixer.chN.pan are appended to the frozen list here (1.5).
- Latency: section 5 (L_in, A, d, L_out; computed on the audio thread per slice from fixed arrays; compensation lines of 2048 samples for the mixer inputs and the ClassComp key).
- Real time: Command::MasterRack(Box<RackUpdate>) carries settings and a RunPlan compiled off the audio thread; a topology change ducks the output 2 x 64 samples, a settings change does not; one extra garbage slot is kept while a swap is pending; state lives per (kind, instance) slot (section 6). The rack's memory (under 1 MB) is reserved at creation, built on the heap, not the stack (6.5).

## Split (2026-12-13, at the user's request)

The user asked to split the original task-204 into two smaller tasks, each with its own commit, review and merge. This task is **part 1: the patch model and the series graph**: RackSettings with the per-instance banks, the instance limits, auto-route (insert, move, remove), hand cables with one cable per port and cycle refusal, the run plan in topological order, the per-instance meters, the real-time patch swap (the RunPlan compiled off the audio thread, the duck on a topology change, every command replacing the pending one), and the sidechain key and the export latency kept right for any patch without parallel paths. **task-213 (part 2)** adds the splitter, the 4-channel mixer and the latency compensation where parallel paths join. Leave the splitter and mixer kinds out (or present but not insertable) here.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 A patch holds up to 4 instances per module kind and 24 in total; a request beyond the limits is refused with an error
- [ ] #2 Insert, move and remove operations auto-route as the design states; hand cables can be added and removed; an input and an output each take one cable; a cable that would close a cycle is refused
- [ ] #3 An auto-route cable that would close a cycle through existing hand cables is skipped on insert and on move (the operation succeeds with that port free), as docs/modular_rack.md section 4 rule 4 states (test with its example)
- [ ] #4 Modules run in topological order; tests cover a reordered series chain, copies of one kind in series, and an unconnected module
- [ ] #5 For any patch without parallel paths the sidechain key is aligned at every ORB-ClassComp instance and the export compensates the total latency (tests with the delaying modules moved before and after ORB-ClassComp)
- [ ] #6 A patch change reaches the audio thread without allocation or locks (no_alloc test extended to a patch swap), a module kept across the swap keeps its state, and a topology change ducks the output as docs/modular_rack.md 6.3 states (test)
- [ ] #7 Every Command::MasterRack replaces the pending update: a settings-only command queued after a plan change in the same drain is applied with that plan and nothing is lost (test, docs/modular_rack.md 6.3)
- [ ] #8 MasterRackMeters::modules publishes each module instance's meters (GR of the compressor, ORB-ClassComp and limiter, the bitcrusher's peak, the vinyl and rotary turns, each LFO's outputs and cv), and the legacy fields are filled from the lowest-numbered instance present (docs/modular_rack.md 1.5; deferred from task-203)
- [ ] #9 The default patch is still sample-equal to the task-203 test; corpus_golden passes in release; docs/modular_rack.md records what part 1 implements
<!-- AC:END -->
