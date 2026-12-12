---
id: TASK-212
title: 'Decide: the input plate (trim, Sub Clean, stereo) in the modular rack'
status: Done
assignee:
  - '@pingw33n'
created_date: '2026-12-12T22:54:23Z'
updated_date: '2026-12-12T23:07:36Z'
labels:
  - decision
  - engine
  - ui
milestone: m-9
dependencies: []
references:
  - docs/modular_rack.md
  - docs/master_rack.md
  - crates/orb-engine/src/master_rack.rs
priority: high
type: spike
ordinal: 223000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why

In the modular Master Rack (m-9, decisions in task-201) every unit becomes a module that can be moved and copied, and the default patch must give the same samples as today's fixed chain. Today one plate, "INPUT / SUB CLEAN / STEREO" (`crates/orb-ui/src/masterrack/back.rs` NAMES[3]), holds three units that are not neighbors in the signal chain: `MasterRack::run` (`crates/orb-engine/src/master_rack.rs`) runs input trim, Sub Clean, then ORB-EQ1, then STEREO. A module is one block of the chain with one stereo input and one output, so this plate cannot be one ordinary module without moving the EQ, and reordering EQ and STEREO changes the samples (the default patch would no longer be sample-equal, a standing constraint of task-201). task-201 also says the rack keeps its current size and look; splitting the plate changes how the default rack looks, which is why this is the user's call. docs/modular_rack.md (task-202) section 1.3 describes the options in detail.

## Options

A. (recommended) Split the plate. The input trim moves to the fixed MASTER IN unit (the rack's input level; the IN meter stays after the trim, exactly as today), and SUB CLEAN and STEREO become two small modules with their own plates, each movable and copyable like the others. The default patch is MASTER IN, (ORB-LFO2000), SUB CLEAN, ORB-EQ1, STEREO, ORB-Vinyl, ... in today's order, sample-equal. Cost: the default rack shows two narrower plates where there was one (the total height grows by about one plate edge and two screw rows).

B. Keep one plate as a dual module: one plate with two independent sections, section A (trim + Sub Clean, its own IN/OUT) and section B (STEREO, its own IN/OUT), cabled A -> EQ -> B in the default patch. The look stays exactly as today. Cost: the only module with two signal sections, so auto-route (insert, move, remove) needs a special case, moving the plate moves both sections, a copy copies both, and the input trim is in a movable module, so the IN meter can no longer be "after the trim" for every patch.

C. Keep one plate as one module with the order trim, Sub Clean, STEREO, and move ORB-EQ1 below it in the default patch. Simplest, but the default patch is no longer sample-equal to today's rack when EQ and STEREO are both on (task-201 rules this out unless the user relaxes it).

## Recommendation

A: it keeps every module a plain one-in/one-out block, keeps the IN meter exact, and costs only a small change of the default look.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 The user's choice for the input plate is recorded with its date in the final summary
<!-- AC:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Decided by @pingw33n on 2026-12-12: option A. The input plate is split: the input trim moves to the fixed MASTER IN unit (the IN meter stays after the trim, as today), and SUB CLEAN and STEREO become two small modules with their own plates, movable and copyable like the others; the default patch sounds identical. The user accepted the change of the default look (two narrower plates where there was one); this narrows task-201 item 5's 'keeps its current size and look' for this plate only. Recorded in docs/modular_rack.md section 1.2 (task-202).
<!-- SECTION:FINAL_SUMMARY:END -->
