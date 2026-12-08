---
id: TASK-193
title: 'Master Rack: a parameter registry with stable ids for every control'
status: To Do
assignee:
  - '@agent-complex'
created_date: '2026-12-08T23:03:47Z'
labels:
  - engine
milestone: m-8
dependencies:
  - TASK-191
references:
  - crates/orb-engine/src/master_rack.rs
  - docs/master_rack.md
priority: high
type: feature
ordinal: 207000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why

CV patching needs every Master Rack knob and switch to be addressable: a stable id that the `.rbr` file, the cables, the back-panel jacks and the engine's modulation all use, with its range, its curve and how to read and write it in `MasterRackSettings`. Today each control is a plain struct field reached by hand-written UI code (crates/orb-ui/src/masterrack.rs, `knob()`), so there is no list to build jacks from.

## Context

- Settings: `orb_engine::master_rack::MasterRackSettings` and its per-unit structs (crates/orb-engine/src/master_rack.rs, master_rack/rotary.rs, master_rack/classcomp.rs).
- task-191 (Decide) fixes how a CV input maps onto a continuous control and onto a switch; implement that rule.
- The rack is not part of the original's sound, but it computes in f64 like the rest of the rack.

## Scope

- A registry in `orb_engine::master_rack` (e.g. `params.rs`): `ParamId` with a stable string key such as `eq.band3.freq`, `limiter.ceiling_db`, `rotary.fast`; per id the unit it belongs to, the label printed on its jack, the kind (continuous, switch, stepped), the range, the curve (linear, logarithmic, the control's own power curve), and `get`/`set` on `MasterRackSettings` through a normalized 0..1 value.
- Every knob and switch of every unit is in it (input, sub clean, EQ with its six bands and cuts, stereo, vinyl, bitcrusher, ORB-Rotary, saturation, compressor, ORB-ClassComp, limiter), plus the LFO unit's own controls when task-194 adds them (the cross knob is CV-addressable too).
- `apply_cv(settings, id, cv, trim) -> value` implementing task-191's rule, clamped to range.
- No behavior change: nothing uses the registry yet except the tests.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Every knob and switch of every Master Rack unit has a ParamId with a stable string key, label, kind, range and curve (a test walks the list and checks each id round-trips get/set through its normalized value)
- [ ] #2 apply_cv implements task-191's rule for continuous, switch and stepped controls and clamps to range (tests at cv -1, 0, +1 and trims -100, 0, +100 %)
- [ ] #3 A test fails when a field is added to a unit's settings struct without a registry entry or an explicit exclusion
- [ ] #4 No audio change: corpus_golden passes and the Master Rack tests pass
<!-- AC:END -->
