---
id: TASK-203
title: 'Master Rack engine: each unit as a module, default patch sample-equal'
status: To Do
assignee:
  - '@agent-complex'
created_date: '2026-12-12T22:41:36Z'
updated_date: '2026-12-12T22:59:45Z'
labels:
  - engine
milestone: m-9
dependencies:
  - TASK-202
  - TASK-212
references:
  - docs/modular_rack.md
  - crates/orb-engine/src/master_rack.rs
priority: high
type: feature
ordinal: 217000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why

The modular rack (m-9, task-201) needs each Master Rack unit to be a self-contained module that the engine can run in any order. Today all units live in one per-sample loop (`MasterRack::run` in `crates/orb-engine/src/master_rack.rs`). This task splits that loop into modules and runs them as a fixed default patch, without changing a single output sample, so the graph work (task-204) starts from modules that are already proven equal.

## Context

- The design is `docs/modular_rack.md` (task-202): follow its module model (section 1) and fixed modules (section 2).
- Today's order and behaviour: docs/master_rack.md section 3; smoothing per sample, meters through `Acc`, `delay_paths()`, the sidechain key delayed before ORB-ClassComp, CV through the effective settings copy every 32 samples (section 3c).
- Engine rules (AGENTS.md): f64 inside, f32 where stored, no FMA, keep operand order; the audio thread allocates nothing.

## Scope

- One module per unit as the design names them, each owning its state and smoothing.
- The rack runs the default patch (today's order) through the module interface.
- No graph, no instances, no UI or format change yet.

## From the design (task-202)

- docs/modular_rack.md section 1.4 lists the rules that keep the split sample-equal (smoothers step every sample even when a unit is off, priming per module, the limiter feeds its delay line even off, idempotent per-slice setup, filters per module, f64 between modules, the two branches of process_stereo_keyed unchanged).
- The input plate depends on task-212 (Decide): with option A (recommended) the input trim goes to MASTER IN and SUB CLEAN and STEREO are separate modules; with option B one dual module.
- The equivalence test (section 9) compares with a frozen, self-contained copy of today's processor (main e4fcb4f) in a test-only module master_rack/legacy/, over 200 seeded scenarios, bit for bit on samples and meters.
- orb-player's tests/no_alloc.rs does not send Command::MasterRack today (the rack stays in bypass there): this task adds it with the rack active (section 6.6).
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Every audio unit of the rack is a module as docs/modular_rack.md defines it, owning its state, smoothing and meters
- [ ] #2 A test renders the default patch against a frozen self-contained copy of today's fixed chain (docs/modular_rack.md section 9: seeded scenarios over every unit, CV cables, the sidechain key, call sizes and the export path), and every sample and meter is equal bit for bit
- [ ] #3 All existing master_rack tests pass unchanged; corpus_golden passes in release; orb-player's no_alloc test passes
- [ ] #4 orb-player's no_alloc test runs with the rack active (every unit on and a CV cable) and sends Command::MasterRack while playing
- [ ] #5 docs/master_rack.md section 3 and docs/modular_rack.md describe the module split
<!-- AC:END -->
