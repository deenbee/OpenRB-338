---
id: TASK-204
title: 'Master Rack engine: the patch graph, splitter, mixer, latency per path'
status: To Do
assignee:
  - '@agent-complex'
created_date: '2026-12-12T22:41:41Z'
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
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 A patch holds up to 4 instances per module kind and 24 in total; a request beyond the limits is refused with an error
- [ ] #2 Insert, move and remove operations auto-route as the design states; hand cables can be added and removed; a cable that would close a cycle is refused
- [ ] #3 Modules run in topological order; tests cover series, splitter to two paths to mixer, and an unconnected module
- [ ] #4 Parallel paths of different latency are aligned where they join (a test sums a dry path and a delayed path at the mixer with no comb: the impulse response is a single impulse), the sidechain key is aligned at every ORB-ClassComp, and the export compensates the total latency
- [ ] #5 A patch change reaches the audio thread without allocation or locks (no_alloc test extended to a patch swap), and a module kept across the swap keeps its state
- [ ] #6 The default patch is still sample-equal to the task-203 test; corpus_golden passes in release
<!-- AC:END -->
