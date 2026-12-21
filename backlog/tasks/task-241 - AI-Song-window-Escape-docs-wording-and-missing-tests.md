---
id: TASK-241
title: 'AI Song window: Escape, docs wording and missing tests'
status: Done
assignee:
  - '@agent-worker'
created_date: '2026-12-20T22:54:05Z'
updated_date: '2026-12-21T01:43:16Z'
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
- [x] #1 Escape closes the AI Song window and its text stays
- [x] #2 The section 20 wording names the right menu position
- [x] #3 Tests cover the rack reset, no .rbr beside the old song, and Copy/Paste with no text box focused
- [x] #4 The no-link import path reports a message
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. ai_song.rs: Escape consumed at the top of ai_song_ui (as about.rs, info.rs) closes the window, text kept; import_now without a player fails with a message and Failed outcome (the early return in menu.rs adopt_as was silent). 2. docs/ai_song_format.md section 20: third item. 3. tests/ai_song.rs: rename the misnamed test; add Escape, rack reset, no .rbr beside previous song, Copy/Paste with no text box focused, no-link message. 4. cargo test, clippy, fmt.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-a25372659f0bcbf88 (on main 9d87320)

Escape: ai_song_ui consumes Escape first, as about.rs/info.rs do (text kept in App.ai). Docs: section 20 says third item, mentions Escape. No-link import: the silent return was adopt_as's (menu.rs ~531); import_now now checks the link first, sets Outcome::Failed and fails with 'There is no player to open the song in.' Tests: tests/ai_song.rs escape, copy/paste shortcuts (Copied Pattern / Pasted status with no text box focused), no-link message, renamed misnamed test to copy_and_clipboard_do_nothing_before_there_is_something_to_copy; rack reset + no .rbr beside the old song is in menu.rs rack_tests (master_rack is private to the crate). Evidence: cargo test --no-fail-fast exit 0, 80 programs, 1114 passed 0 failed 11 ignored; clippy and nightly fmt clean.

Merged by @supervisor on 2026-12-21 after review (MERGE, round 1; the Escape focus point moved to a follow-up task). Supervisor checks on bc2d3e2 (on 9d87320): cargo test --no-fail-fast exit 0, 80 programs, 1115 passed, 0 failed, 11 ignored; clippy -D warnings clean; nightly fmt clean.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Escape closes the AI Song window keeping its text (ai_song.rs:289); section 20 names the third menu item (docs/ai_song_format.md:949); an import with no player now fails with a message (ai_song.rs:242-247); new tests in crates/orb-ui/tests/ai_song.rs (escape, copy/paste, no-link) and menu.rs rack_tests (rack reset, no .rbr). cargo test: 1114 passed, 0 failed, 11 ignored.
<!-- SECTION:FINAL_SUMMARY:END -->
