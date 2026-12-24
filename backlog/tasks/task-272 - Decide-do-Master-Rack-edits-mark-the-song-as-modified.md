---
id: TASK-272
title: 'Decide: do Master Rack edits mark the song as modified'
status: Done
assignee:
  - '@pingw33n'
created_date: '2026-12-24T18:15:14Z'
updated_date: '2026-12-24T19:31:57Z'
labels:
  - decision
  - ui
milestone: m-9
dependencies: []
references:
  - crates/orb-ui/src/app.rs
priority: low
type: spike
ordinal: 279000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Context (found in task-260, 2026-12-24): task-260 asks that a cable's color change mark the song as modified 'as another rack edit does', but no other Master Rack edit does: a knob, a cable, a module or a preset changes the sound and is sent to the player (App::send_rack) without setting doc.modified, so closing the app or opening another song drops it without asking, although Save writes it to NAME.rbr. task-260 follows the requirement for colors only (MasterRack::recolored sets doc.modified in app.rs).

Options:
1. Every rack edit marks the song modified (consistent; the save question also appears for a rack tried out and not wanted).
2. Only colors, as now.
3. No rack edit marks it, colors included (remove MasterRack::recolored).

Recommendation: 1, because the rack is saved with the song and an unsaved edit is lost silently.
<!-- SECTION:DESCRIPTION:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Decided by the user on 2026-12-24: option 1, every Master Rack edit marks the song as modified, so the app asks to save before it is lost. Built in task-274.
<!-- SECTION:FINAL_SUMMARY:END -->
