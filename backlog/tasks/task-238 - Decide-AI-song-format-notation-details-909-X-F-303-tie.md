---
id: TASK-238
title: 'Decide: AI song format notation details (909 X/F, 303 tie)'
status: Done
assignee:
  - '@pingw33n'
created_date: '2026-12-20T14:04:22Z'
updated_date: '2026-12-20T18:21:12Z'
labels:
  - decision
  - docs
milestone: m-11
dependencies: []
references:
  - docs/ai_song_format.md
type: spike
ordinal: 246000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why
The AI song format (docs/ai_song_format.md, task-227) needed two notation details that task-226 did not spell out.

## Options
1. **TR-909 levels.** The 909 stores two hit levels (byte 1 normal x0.8, byte 2 high x2.0) and flam (3), and plays 4 as a high flam (docs/initial_investigation.md 7.2). A: add X (high hit) and F (high flam) next to x, . and f (recommended: every byte the 909 plays gets a character). B: only x . f, with the high level kept by preserve only.
2. **TB-303 tie.** The 303 has no tie flag: a slide into the same pitch holds the note (docs/initial_investigation.md 6.4). A: "tie" repeats the previous step's note, transpose and accent and sets slide on the previous step; export writes the explicit steps (recommended). B: no tie word.

## Recommendation
1A, 2A.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 The user chose an option for both points
<!-- AC:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Decided by @pingw33n on 2026-12-20: 1A and 2A. Asked whether to accept X for a high hit and F for a high flam in the 909 rows, the user answered "Sí, X y F (Recomendado)". Asked whether "tie" means repeating the previous step's note joined with a slide, with export writing the full steps, the user answered "Sí, así (Recomendado)". Applied in docs/ai_song_format.md and schema/ai_song.schema.json by task-227.
<!-- SECTION:FINAL_SUMMARY:END -->
