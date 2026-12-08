---
id: TASK-192
title: 'Decide: CV from the LFO into the ReBirth devices'' controls'
status: Done
assignee:
  - '@pingw33n'
created_date: '2026-12-08T23:03:33Z'
updated_date: '2026-12-08T23:09:45Z'
labels:
  - decision
  - ui
  - engine
milestone: m-8
dependencies: []
references:
  - docs/master_rack.md
  - docs/RBS42.txt
priority: low
type: spike
ordinal: 206500
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why

The user asked that the LFO cable can go to the back of any module. The Master Rack units are covered by m-8. The ReBirth devices (the two TB-303s, the TR-808, the TR-909, delay, distortion, PCF, compressor, mixer) are a different case and need the user's decision.

## Context

- The ReBirth path must match the original sample for sample (AGENTS.md); docs/master_rack.md section 1 says the engine's sound is never touched by the rack.
- The devices have no rear view: they are drawn on ReBirth's panel, not as rack units.
- The `.rbs` format (docs/RBS42.txt) cannot hold cables or trims; they would have to go in the `.rbr` or a new side file.
- Knob automation already exists in the song (pattern automation, crates/orb-ui/src/pattern_automation.rs); an LFO would write knob values at control rate, which an export would then not reproduce in the original.

## Options

A. No: CV only into the Master Rack (m-8 as planned).
B. Yes, later: a rear view for the devices, LFO values applied to the device knobs live in the player only, and in orb's own export, with a clear rule that a song with device cables no longer renders like the original. Saved in the `.rbr`.
C. Yes, through automation: a tool that records an LFO into the song's knob automation, so the `.rbs` stays a valid ReBirth song.

## Recommendation

A for m-8; revisit B or C after the Master Rack version ships.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 The final summary says A, B or C (or another), with the date, and any follow-up task is created
<!-- AC:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Decided by @pingw33n on 2026-12-08: option A. CV goes only into the Master Rack units (m-8); the ReBirth devices get no CV inputs and the original sound stays exact. No follow-up task.
<!-- SECTION:FINAL_SUMMARY:END -->
