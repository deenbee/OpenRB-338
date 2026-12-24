---
id: TASK-250
title: 'Engine: slots, keys, CV and faults for third-party modules'
status: To Do
assignee:
  - '@agent-complex'
created_date: '2026-12-22T00:52:33Z'
updated_date: '2026-12-24T23:29:18Z'
labels:
  - engine
  - tests
milestone: m-10
dependencies:
  - TASK-218
references:
  - docs/third_party_modules.md
priority: high
type: feature
ordinal: 257000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The Master Rack accepts modules that orb-engine does not know at compile time. Read docs/third_party_modules.md, sections 2
and 5.1, and docs/modular_rack.md. No WebAssembly here: the engine declares the trait ExtModule and
tests it with modules written in Rust, one of which faults on purpose.

- ModuleKind::Ext with a slot number, 24 slots, NODES from 56 to 80, RunPlan::occupied to u128
  (crates/orb-engine/src/master_rack/patch.rs has the assertion).
- RackUpdate carries the boxed slots that enter and stops being Copy; MasterRack keeps the pending box
  until the swap and gives it back with the slots that left, so nothing is freed in the audio call.
- MasterRack derives Clone today and a test uses it: decide how a rack with boxed modules clones.
- CvTarget, and the description of a control (range, curve, kind) that Param and third-party controls
  share, for to_norm, from_norm and apply_cv (params.rs).
- COMP_LINE from 2048 to 8192 and the input lines of modules with several inputs.
- The state, the reason and the load of each third-party module go out in the meters.
- The offline path (process_interleaved_*_keyed) runs them too.

The built-in kinds keep their static dispatch. Measure the cost of the default rack before and after.

**The overload guard** is here. Its rule is the pseudocode of section 2.3 of the document: implement that,
in whole nanoseconds. In short: every single orb_process, orb_controls or orb_reset adds its time (100
ms at most) to the debt of the rack and to its own slot; every slice pays the duration of its frames
once; over 200 ms the slot that used the most is stopped and everything starts again at 0. The rack is
given its clock (a function returning nanoseconds) and orb-engine reads none itself. Without a clock,
as in an export, there is no guard and no load in the meters.

The meters tell a guard stop from the module's own fault, because the app treats them differently
before an export (sections 2.4 and 10).
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 The default patch and every saved rack without third-party modules sound bit for bit as before (equivalence tests and corpus_golden)
- [ ] #2 A test module written in Rust can be inserted, moved, copied up to 4 times, removed and cabled, and counts in the 24
- [ ] #3 Latency, several inputs and parallel paths stay aligned to the sample, and PatchError::LatencyFull refuses a path over the limit
- [ ] #4 A fault gives the dry signal at the same delay with no jump over the 64-frame fade, and the other modules are unchanged
- [ ] #5 CV cables move continuous, switch and stepped third-party controls and active
- [ ] #6 FROZEN_KEYS and keys_never_change pass unchanged
- [ ] #7 docs/modular_rack.md points to the new model where it says the slots are fixed
- [ ] #8 Overload guard with a test clock that moves only inside orb_process, slices of 32 frames: one module of 40 ms per slice has a debt of 197,097,508 ns after its call in slice 5 and is stopped in slice 6, whose output is kept; it is dry from slice 7
- [ ] #9 Same clock, modules A 0.3, B 0.4 and C 0.3 ms in that order: B is stopped in slice 727, after C's call, at a debt of 200,197,702 ns; A and C are never stopped in 10,000 further slices
- [ ] #10 Same clock, a module of 0.1 ms with one call of 3 s is not stopped; and a rack that needs 0.7 ms per slice is never stopped
- [ ] #11 Without a clock (export) the module of 40 ms per slice is not stopped
- [ ] #12 The meters tell a guard stop from the module's own fault
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
The user, 2026-12-24: task-275 (a fixed module for each machine) comes before the kit. Start this after it, since it adds fixed modules, audio outputs and keys to the rack.
<!-- SECTION:NOTES:END -->
