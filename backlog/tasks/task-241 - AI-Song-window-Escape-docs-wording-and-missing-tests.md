---
id: TASK-241
title: 'AI Song window: Escape, docs wording and missing tests'
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-20T22:54:05Z'
labels:
  - ui
  - tests
milestone: m-11
dependencies: []
references:
  - crates/orb-ui/src/ai_song.rs
  - crates/orb-ui/tests/ai_song.rs
priority: low
type: task
ordinal: 248000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why
The task-232 review (2026-12-20) left small gaps in the File > AI Song window.

## What to do
- Escape closes the AI Song window (like the app's other windows, if they do; else as egui windows usually do), keeping its text.
- docs/ai_song_format.md section 20 (~:949) says the menu item is second after New and Open...; it is the third item (menu.rs ~1403). Reword.
- Tests: an imported song resets the Master Rack to default (menu.rs ~639) even when the previous song had a cabled rack or bypass on; no .rbr is written beside the previous song's file; the panel's Copy and Paste shortcuts still work when no text box is focused (app.rs ~1408, ~1418).
- menu.rs ~508-512: when there is no player link, the import returns early with ai.mark_modified left set and import_now reports Failed with no message; give it a message or clear the flag.
- Rename tests/ai_song.rs tests_never_open_a_window_without_a_player to what it checks.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Escape closes the AI Song window and its text stays
- [ ] #2 The section 20 wording names the right menu position
- [ ] #3 Tests cover the rack reset, no .rbr beside the old song, and Copy/Paste with no text box focused
- [ ] #4 The no-link import path reports a message
<!-- AC:END -->
