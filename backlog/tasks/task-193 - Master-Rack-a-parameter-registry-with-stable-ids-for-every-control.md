---
id: TASK-193
title: 'Master Rack: a parameter registry with stable ids for every control'
status: Done
assignee:
  - '@agent-complex'
created_date: '2026-12-08T23:03:47Z'
updated_date: '2026-12-09T00:55:30Z'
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
- [x] #1 Every knob and switch of every Master Rack unit has a ParamId with a stable string key, label, kind, range and curve (a test walks the list and checks each id round-trips get/set through its normalized value)
- [x] #2 apply_cv implements task-191's rule for continuous, switch and stepped controls and clamps to range (tests at cv -1, 0, +1 and trims -100, 0, +100 %)
- [x] #3 A test fails when a field is added to a unit's settings struct without a registry entry or an explicit exclusion
- [x] #4 No audio change: corpus_golden passes and the Master Rack tests pass
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. New module crates/orb-engine/src/master_rack/params.rs (pub mod params, items re-exported from master_rack): Unit (input, sub_clean, eq, stereo, vinyl, bitcrush, rotary, saturation, compressor, classcomp, limiter; task-194 adds lfo), Kind (Continuous, Switch, Stepped{steps}), Curve (Linear, Log, ClassCompRatio: the RATIO knob's log-between-marks curve), Param (key, unit, jack label, kind, min, max, curve, accessor), ParamId (a runtime index into the static table; files store the key, ParamId::from_key).
2. One static table PARAMS, one section per unit, one row per control, written with row macros (f32 field, bool field, enum field, custom get/set), so a unit's controls are added as one block of rows. Ranges and curves are the UI knob specs (crates/orb-ui/src/masterrack*.rs), not the wider .rbr clamps. Special controls: compressor.release_ms (AUTO = negative) split into compressor.release_ms and compressor.release_auto; rotary.auto_s is one knob 4.6..30 s whose bottom is OFF (0) as in the UI; rotary.fast for RotorSpeed; enums (EQ target, cartridge, crush mode, ClassComp key) are stepped.
3. get/set in native units and get_norm/set_norm through 0..1 in the control's curve, f64 math, one f32 store per set, clamped.
4. apply_cv(settings, id, cv, trim, &mut CvHold) -> value: continuous t = knob_t + cv*trim, clamped to 0..1, mapped back through the curve (span = full range in its own curve, task-191). Switch: toggled from the front position while cv*trim is above an on threshold, released below a lower off threshold (hysteresis; state in CvHold, carried by the caller per cable, for task-194's 32-sample blocks). Stepped: the continuous rule in step space, the held step changes only when the position passes the boundary by a hysteresis margin.
5. Explicit exclusions: NOT_CV_TARGETS = [active] (the global power: bypass must stay the original sound bit for bit and is not a modulation target).
6. Tests (params tests): unique keys and labels, every id round-trips get/set via its normalized value (defaults and a non-default settings set, plus idempotence over a grid), apply_cv at cv -1/0/+1 x trim -100/0/+100 % for continuous, switch and stepped, clamping, hysteresis; coverage test: flattens the Debug output of MasterRackSettings into field paths and requires each path to be changed by some registry entry or listed in NOT_CV_TARGETS (a new field fails it).
7. docs/master_rack.md: a section on the registry, its keys and the CV rule constants. No DSP change; corpus_golden and the Master Rack tests must pass unchanged.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-af9611eaf9897a25f (rebased onto main 8b265bc).

Implementation (crates/orb-engine/src/master_rack/params.rs, tests in master_rack/params/tests.rs):
- 110 controls in one static table PARAMS (no allocation, usable on the audio thread), units Input 1, SubClean 2, Eq 38 (on, 2 cuts x3, 6 bands x5, output), Stereo 4, Vinyl 11, Bitcrush 6, Rotary 15, Saturation 4, Compressor 11, ClassComp 12, Limiter 7. Rows written with macros knob!/switch!/stepped! over the field path (closures coerced to fn pointers); custom rows for compressor.release_ms / compressor.release_auto (release_ms < 0 is AUTO), rotary.auto_s (one knob 4.6..30 s, below 4.8 s is OFF = 0, as the UI's AUTO knob), rotary.fast (RotorSpeed). Ranges/curves taken from the UI knob Specs (orb-ui/src/masterrack.rs lines 1370-2516, masterrack/rotary.rs 231-320, masterrack/classcomp.rs 22-54 ratio marks), not the wider .rbr clamps (rack_file.rs from_text).
- ParamId is an index (u16) valid only in a build; files store the key (from_key). ids_of(unit) gives a unit's controls in jack order for task-196.
- apply_cv(settings, id, cv, trim, &mut CvHold) -> value: continuous t = knob_t + cv*trim clamped to 0..1 (span = whole range in its curve, task-191). Switch: toggled (inverted from the front) while cv*trim > CV_SWITCH_ON 0.25, released when < CV_SWITCH_OFF 0.15. Stepped: continuous rule in steps, held step changes only when |x - held| > 0.5 + CV_STEP_HYSTERESIS 0.1. Thresholds chosen so the default trim 50 % still toggles a switch (cv > 0.5); a rule that treated a switch as a 0..1 knob (toggle past the middle) was rejected because at trim 50 % it could never move an off switch and a positive cv could never turn an on switch off, which is not a toggle.
- Exclusions: NOT_CV_TARGETS = ["active"] (global POWER; bypass is the original sound bit for bit). Unit ON switches are CV targets (task-191 names bypass as a switch target).
- Field coverage test flattens the Debug form of MasterRackSettings into paths (eq.bands[2].freq) and requires each path to be changed by some row's set (min/max or every step) or listed in NOT_CV_TARGETS. Probe: added a temporary field LimiterSettings::probe_field -> the test failed with 'the settings field limiter.probe_field has no registry entry and is not in NOT_CV_TARGETS'; probe reverted.
- keys_never_change freezes the 110 keys (a removed or renamed key fails; a new key must be appended).
- First test run: values_are_clamped failed on eq.band1.q get_norm = 1.13e-8 at min because f32(0.3) > 0.3; that test now compares settings set beyond the range with settings set at the range end, and norms within 1e-6. from_norm returns min/max exactly at t<=0 / t>=1 (lo + 1*(hi-lo) was off by an ulp for limiter.ceiling_db).
- docs/master_rack.md: new section 3b (registry, keys, exclusions, CV rule constants) and the tests list in section 8.

Correction: the table has 111 controls (Input 1, SubClean 2, Eq 38, Stereo 4, Vinyl 11, Bitcrush 6, Rotary 15, Saturation 4, Compressor 11, ClassComp 12, Limiter 7), not 110.

Verification: cargo test (debug) 838 passed, 0 failed, 9 ignored; cargo clippy --all-targets -- -D warnings clean; cargo +nightly fmt --all --check clean; cargo test --release -p orb-engine --test corpus_golden 4 passed (diag, app at fitted N, shipped, out-of-corpus shipped): unchanged. Registry tests: cargo test -p orb-engine --lib params (10 tests). Main still at 8b265bc: no rebase needed; git diff main --stat lists only the task file, master_rack.rs, docs/master_rack.md and the two new files.
AC evidence: #1 every_control_round_trips_through_its_normalized_value (defaults and varied(): set_norm(get_norm) leaves the whole settings equal; 41-point grid idempotent, continuous within 1e-6) plus the_table_is_well_formed (key, label <= 10 chars unique per unit, kind, range, curve, default in range). #2 cv_moves_a_continuous_control_by_trim_times_its_range, cv_toggles_a_switch_with_hysteresis, cv_steps_a_stepped_control_with_hysteresis: tables at cv -1/0/+1 x trim -1/0/+1 with clamping, NaN, hysteresis runs. #3 a_field_without_a_control_or_an_exclusion_fails (probe field failed it, see above). #4 corpus_golden and the master_rack tests pass; nothing outside the tests calls the registry.
<!-- SECTION:NOTES:END -->

## Comments

<!-- COMMENTS:BEGIN -->
author: @supervisor
created: 2026-12-09T00:55:30Z

---

Merged by @supervisor on 2026-12-09 after the reviewer's merge verdict. Supervisor run on the branch: cargo test 838 passed, 0 failed; corpus_golden 4 passed. Reviewer notes for later tasks: switch and stepped thresholds act on cv*trim (to confirm with the user); compressor.release_auto off writes 200 ms, losing the previous release value.

---
<!-- COMMENTS:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
A parameter registry for the Master Rack, crates/orb-engine/src/master_rack/params.rs (pub mod master_rack::params), for m-8's CV patching. Branch worktree-agent-af9611eaf9897a25f, one commit.

- 111 controls of all 11 units in one static table (no allocation), each with a stable key (eq.band3.freq, limiter.ceiling_db, rotary.fast...), unit, jack label, kind (continuous, switch, stepped), range and curve (linear, log, ORB-ClassComp's ratio marks) taken from the front-panel knobs, and get/set in its own units and through a normalized 0..1 position. ParamId is a runtime index; files store the key (from_key). ids_of(unit) lists a unit's jacks for task-196.
- apply_cv(settings, id, cv, trim, &mut CvHold) implements task-191: continuous knob position + cv*trim of the whole range in its curve, clamped; switches toggle above cv*trim 0.25 and release below 0.15; stepped controls step with a 0.1-step hysteresis. The state is a CvHold the caller keeps per cable (task-194, per 32-sample block).
- Exclusions: NOT_CV_TARGETS = [active] (the rack's POWER). Special rows: compressor.release_ms + compressor.release_auto, rotary.auto_s with OFF at the bottom, rotary.fast.
- Tests: 10 registry tests, including a frozen key list (keys never change) and a field-coverage test over the Debug form of MasterRackSettings that fails on a new field without an entry or exclusion (checked with a probe field).
- docs/master_rack.md section 3b and the test list.
- No audio change: cargo test 838 passed / 9 ignored, clippy and nightly fmt clean, corpus_golden 4/4 passed.

For task-194: add Unit::Lfo and its rows (including the LFO2 to LFO1 rate cross knob) and append their keys to FROZEN_KEYS. The UI keeps its own knob specs and ClassComp ratio marks; it could use the registry later (no change made here).
<!-- SECTION:FINAL_SUMMARY:END -->
