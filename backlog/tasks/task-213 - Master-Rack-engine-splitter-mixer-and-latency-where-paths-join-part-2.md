---
id: TASK-213
title: 'Master Rack engine: splitter, mixer and latency where paths join (part 2)'
status: To Do
assignee:
  - '@agent-complex'
created_date: '2026-12-13T17:29:13Z'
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
- [ ] #1 The splitter (1 to 2) and the 4-channel mixer are module kinds within the copy limits, insertable and auto-routed as docs/modular_rack.md states
- [ ] #2 The mixer at -60 dB is an exact zero gain and at 0 dB centered an exact sum (test)
- [ ] #3 Modules run in topological order with parallel paths; a test covers splitter to two paths to mixer
- [ ] #4 Parallel paths of different latency are aligned where they join (a test sums a dry path and a delayed path at the mixer with no comb: the impulse response is a single impulse), the sidechain key is aligned at every ORB-ClassComp, and the export compensates the total latency (the worked example of docs/modular_rack.md 5.5 as a test)
- [ ] #5 The registry keys mixer.chN.level_db and mixer.chN.pan are in the frozen list and the coverage test covers them
- [ ] #6 The no_alloc test covers a patch with a splitter and a mixer; the default patch is still sample-equal to the task-203 test; corpus_golden passes in release; docs/modular_rack.md records what part 2 implements
<!-- AC:END -->
