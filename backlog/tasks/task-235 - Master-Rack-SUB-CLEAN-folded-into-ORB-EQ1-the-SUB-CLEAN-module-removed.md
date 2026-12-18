---
id: TASK-235
title: 'Master Rack: SUB CLEAN folded into ORB-EQ1, the SUB CLEAN module removed'
status: To Do
assignee:
  - '@agent-complex'
created_date: '2026-12-18T23:52:32Z'
labels:
  - engine
  - ui
milestone: m-9
dependencies:
  - TASK-234
references:
  - crates/orb-engine/src/master_rack/modules.rs
  - crates/orb-engine/src/master_rack/patch.rs
  - crates/orb-ui/src/rack_file.rs
  - docs/modular_rack.md
priority: medium
type: enhancement
ordinal: 244000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why
The user decided on 2026-12-18 (task-234) to fold SUB CLEAN into ORB-EQ1 and remove the SUB CLEAN module. This reverses task-212's split for SUB CLEAN only; STEREO stays a module of its own.

## Context
- Engine: `SubCleanModule` in crates/orb-engine/src/master_rack/modules.rs (about line 379): two cascaded biquad high-passes per channel, `bank.sub_clean.enabled` and `cutoff_hz`. It is in the path when enabled or when a CV cable targets it.
- `ModuleKind::SubClean` is in patch.rs (`ALL`, `MOVABLE`, COUNT 15). Its parameters `sub_clean.enabled` and `sub_clean.cutoff_hz` are in params.rs (about line 831), with `Unit::SubClean` "SUB CLEAN".
- The default order is MASTER IN, LFO, SUB CLEAN, EQ, so the EQ follows SUB CLEAN directly.
- Other uses: crates/orb-engine/src/master_rack/{equivalence.rs, legacy/, tests.rs, params/tests.rs, patch/tests.rs}, crates/orb-player/tests/{master_meters.rs, no_alloc.rs}, crates/orb-ui/src/masterrack/{back.rs, column.rs, patch.rs, plate.rs}, crates/orb-ui/src/masterrack.rs (factory presets), crates/orb-ui/src/rack_file.rs (.rbr v3), and docs master_rack.md, master_rack_dsp.md, modular_rack.md (section 1.2 records task-212).

## What to do
1. **Engine.** The EQ module runs SUB CLEAN first, with the same filters, numerics and operand order, then its cuts and bands.
   - Each EQ copy has its own SUB CLEAN state.
   - Remove `ModuleKind::SubClean` and `SubCleanModule`.
   - The parameters become per-EQ keys, for example `eq.sub_clean.enabled` / `eq#2.sub_clean.cutoff_hz` under the ParamRef scheme of task-205, and they stay CV targets.
   - The EQ is in the path when its own rule holds or its SUB CLEAN is on.
   - The default patch stays bit-for-bit equal (equivalence.rs) and the corpus golden passes. Check the no_alloc and reserved-memory tests.
2. **.rbr and settings migration.** Old files open with the same sound.
   - A v3 file's SUB CLEAN instance folds into the EQ that follows it in the patch, which is the default case.
   - With no EQ after it, an EQ with flat settings is inserted in its place. If a flat EQ is not exactly transparent, find the bit-exact way, for example a bypassed band stage, and document it; if there is none, create a `Decide:` task rather than choosing.
   - CV cables to `sub_clean.*` are remapped to that EQ's keys.
   - Files of version 1 and 2 and the legacy (pre-modular) settings fold into the first EQ.
   - Decide with the version rules of rack_file.rs whether this needs .rbr v4. Writing old versions is not required.
   - The factory presets keep their sound.
3. **UI.** The SUB CLEAN controls (ON and cutoff, with the same look as today) go on the EQ's plate, front and back. The back also gets CV INPUT jacks for the new keys.
   - The module column no longer lists SUB CLEAN; the plate count and the 24-module limit follow.
   - Keep the EQ plate tidy: the user dislikes clutter (task-222). If the plate needs to grow, say so and include a screenshot.
4. **Docs.**
   - docs/modular_rack.md section 1.2: record the reversal with the date and task-234.
   - Update docs/master_rack.md and docs/master_rack_dsp.md.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 ORB-EQ1 runs SUB CLEAN at its input with the same numerics, one per EQ copy, its keys are per-EQ CV targets; ModuleKind::SubClean and SubCleanModule are gone
- [ ] #2 The default patch is bit-for-bit equal (equivalence), corpus_golden and no_alloc pass
- [ ] #3 Old .rbr files (v1, v2, v3 with SUB CLEAN before an EQ, without an EQ after it, with CV cables to sub_clean) and the factory presets open with the same sound (render-equal tests)
- [ ] #4 The EQ plate shows SUB CLEAN's ON and cutoff (front) and their CV jacks (back); the column no longer lists SUB CLEAN; screenshot or test evidence
- [ ] #5 docs record the reversal of task-212 with the date and task-234
<!-- AC:END -->
