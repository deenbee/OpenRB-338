---
id: TASK-214
title: 'Decide: the preview sound and the rack-active master meters'
status: Done
assignee:
  - '@pingw33n'
created_date: '2026-12-15T00:32:42Z'
updated_date: '2026-12-15T00:32:57Z'
labels:
  - decision
  - player
milestone: m-5
dependencies: []
references:
  - crates/orb-player/src/lib.rs
type: spike
ordinal: 224000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Context (task-211 review round 1): the preview (startup / pre-listen) sound is mixed into the player's buffer BEFORE the Master Rack (crates/orb-player/src/lib.rs, around the SafeSoundCallback step 4 comment). With the rack active, ReBirth's master meters measure the rack's output, so they would show the preview; in the original and in bypass the meters never show it, because the original mixes the preview after its meter stage.

Options:
A. Mix the preview after the rack and after the meter measurement, as the original does: the meters never show it, but the preview no longer goes through the rack's units.
B. Keep the preview before the rack: it is heard through the rack, and the meters move with it only while the rack is active.

Recommendation: A.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 The user chose an option
<!-- AC:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Decided by @pingw33n on 2026-12-14: option A. The preview sound is mixed after the Master Rack and after the master meter measurement, as in the original; the meters never show it, and the preview no longer goes through the rack's units. Applied by task-211.
<!-- SECTION:FINAL_SUMMARY:END -->
