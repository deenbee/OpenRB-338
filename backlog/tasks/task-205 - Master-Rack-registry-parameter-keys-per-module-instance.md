---
id: TASK-205
title: 'Master Rack registry: parameter keys per module instance'
status: To Do
assignee:
  - '@agent-complex'
created_date: '2026-12-12T22:41:46Z'
labels:
  - engine
milestone: m-9
dependencies:
  - TASK-204
references:
  - docs/modular_rack.md
  - crates/orb-engine/src/master_rack/params.rs
  - crates/orb-engine/src/master_rack/lfo.rs
priority: medium
type: feature
ordinal: 219000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why

With several copies of a module (task-201, up to 4 per kind), every control of every copy needs a stable id for CV cables, automation of the rack and the saved files. The registry from task-193 (`crates/orb-engine/src/master_rack/params.rs`) has one key per control (`eq.band3.freq`); it must grow an instance number without breaking the keys already saved in `.rbr` v2 and ui.toml.

## Context

- Design: `docs/modular_rack.md` (task-202) section 7: instance 1 keeps today's key, instance n>1 is `kind#n.` (e.g. `eq#2.band3.freq`).
- `FROZEN_KEYS` and the coverage test from task-193 guard the keys; `apply_cv` applies the CV rule (task-191).
- CV cables (`CvPatch` in `master_rack/lfo.rs`) target a `ParamId`; ORB-LFO2000 itself can now have copies, so CV sources need an instance too.

## Scope

- Instance-aware `ParamId` and key parsing and printing, with the frozen keys of instance 1 unchanged.
- CV sources and targets per instance; CV cables keep working in the patch from task-204.
- The coverage test extended to every instance.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Instance 1 keeps every key in FROZEN_KEYS unchanged; instance n>1 prints and parses as kind#n.<rest> (e.g. eq#2.band3.freq)
- [ ] #2 CV cables connect any ORB-LFO2000 instance's output to any instance's control, and apply_cv applies to that instance only (test with two EQ instances)
- [ ] #3 The registry coverage test covers every control of every instance kind
- [ ] #4 docs/master_rack.md section 3b and docs/modular_rack.md section 7 describe the instance keys
<!-- AC:END -->
