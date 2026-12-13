---
id: TASK-205
title: 'Master Rack registry: parameter keys per module instance'
status: To Do
assignee:
  - '@agent-complex'
created_date: '2026-12-12T22:41:46Z'
updated_date: '2026-12-13T17:30:04Z'
labels:
  - engine
milestone: m-9
dependencies:
  - TASK-204
  - TASK-213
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

## From the design (task-202)

- Banks (docs/modular_rack.md 7.1): instance n uses banks[n-1], a MasterRackSettings, so Param, apply_cv and the file's table readers stay as they are; ParamRef { id: ParamId, inst } selects the bank.
- Keys (7.2): eq#1.x is read as eq.x and always written eq.x; input.trim_db has no instances (MASTER IN, task-212 option A). CV output keys: lfo1.out1 for instance 1, lfo#2.lfo1.out1 for the second (7.3); CvPatch grows to 68 slots, one per output of each LFO instance.
- The mixer's keys are added by task-204.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Instance 1 keeps every key in FROZEN_KEYS unchanged; instance n>1 prints and parses as kind#n.<rest> (e.g. eq#2.band3.freq)
- [ ] #2 CV cables connect any ORB-LFO2000 instance's output to any instance's control, and apply_cv applies to that instance only (test with two EQ instances)
- [ ] #3 The registry coverage test covers every control of every instance kind
- [ ] #4 docs/master_rack.md section 3b and docs/modular_rack.md section 7 describe the instance keys
<!-- AC:END -->
