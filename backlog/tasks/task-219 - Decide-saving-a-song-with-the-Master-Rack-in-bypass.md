---
id: TASK-219
title: 'Decide: saving a song with the Master Rack in bypass'
status: Done
assignee:
  - '@pingw33n'
created_date: '2026-12-17T23:41:14Z'
updated_date: '2026-12-17T23:41:20Z'
labels:
  - decision
  - ui
milestone: m-9
dependencies: []
references:
  - crates/orb-ui/src/menu.rs
priority: medium
type: spike
ordinal: 229000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Context (task-207 review): saving a song with the rack in bypass writes no NAME.rbr and leaves an older one as it was; reopening the song loads that older rack, turned on.

Options:
A. Saving in bypass writes NAME.rbr with the rack as it is, marked as bypassed; reopening gives the rack in bypass with its cables and settings.
B. Saving in bypass deletes NAME.rbr; reopening gives the default rack.

Recommendation: A.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 The user chose an option
<!-- AC:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Decided by @pingw33n on 2026-12-17: option A. The bypass state is saved too: a song saved in bypass reopens in bypass with its rack (modules, cables, trims, settings) as it was. Applied by task-220.
<!-- SECTION:FINAL_SUMMARY:END -->
