---
id: TASK-254
title: 'UI: third-party modules on the back of the rack, jacks and CV'
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-22T00:52:58Z'
labels:
  - ui
  - tests
milestone: m-10
dependencies:
  - TASK-253
references:
  - docs/third_party_modules.md
priority: medium
type: feature
ordinal: 261000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The back of a third-party module is drawn by orb from the manifest: docs/third_party_modules.md, section 7.4.

- crates/orb-ui/src/masterrack/back.rs places the audio jacks by hand for each built-in kind; here
  they are spaced evenly, outputs at the left and inputs at the right.
- crates/orb-ui/src/masterrack/patch.rs lays out the CV strip from the registry; it must take the
  manifest's controls. The plate grows to the height the back needs.
- Hit tests, cable colors and the hand-cable tests follow the built-in modules.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Every port of the example has its stereo jacks with their label, and dragging a cable works in both directions
- [ ] #2 Every control with cv = true and active has a jack and a trim knob; cv = false has none
- [ ] #3 A module with 4 inputs, 2 outputs and 64 controls fits on its plate without overlaps
- [ ] #4 A CV cable moves the live ring of the front's knob
- [ ] #5 The cables to a missing module are drawn and stay
<!-- AC:END -->
