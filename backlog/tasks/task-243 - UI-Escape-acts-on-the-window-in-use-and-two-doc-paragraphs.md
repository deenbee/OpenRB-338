---
id: TASK-243
title: 'UI: Escape acts on the window in use, and two doc paragraphs'
status: Done
assignee:
  - '@agent-worker'
created_date: '2026-12-21T02:10:39Z'
updated_date: '2026-12-22T23:56:08Z'
labels:
  - ui
  - docs
milestone: m-11
dependencies:
  - TASK-241
  - TASK-239
references:
  - crates/orb-ui/src/ai_song.rs
  - crates/orb-ui/src/app.rs
  - crates/orb-ui/src/tracker.rs
  - docs/master_rack.md
  - docs/ai_song_format.md
priority: low
type: enhancement
ordinal: 250000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Found by the reviews of task-241 and task-239.

Escape: ai_song_ui (crates/orb-ui/src/ai_song.rs, about line 295) consumes Escape whenever the AI Song window is open, even when another window is in use. It runs in App::show before about_ui, key_help_ui and mod_info_ui, before the tracker's fullscreen exit (tracker.rs, about line 868) and before the cancel of a Master Rack column drag (masterrack/column.rs, about line 626). So one Escape closes the AI Song window instead of the About window above it, the tracker's fullscreen or the drag. About, File > Info, Key help and Mod info take Escape the same way. The file browser, the save prompt and the error box already come first and are right. Escape must go to the topmost or focused window only, for all of these windows.

Docs: docs/master_rack.md, the held cable color sentence (about line 607) and the CV INPUT paragraph (about lines 617-623) have lines of 150 to 174 columns: reflow them to 100. docs/ai_song_format.md section 20 (about line 949) says the window is closed by its button; it has only the title bar's close box: say so and reflow (keep the file LF, the prompt embeds it).
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 With the AI Song window open but not in use, Escape leaves the tracker's fullscreen, cancels a rack column drag and closes the About window above it, and the AI Song window stays open (tests)
- [x] #2 With the AI Song window in use, Escape closes it and keeps its text (test)
- [x] #3 The two documents are reflowed and section 20 names the close box
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. New crates/orb-ui/src/escape.rs: take(ctx, window id) consumes Escape only if that window is the topmost visible egui window (Order::Middle layer, egui's own order: a click or an open raises a window). A window on top that has no use for Escape leaves the ones below alone.
2. Use it in AI Song, About, File > Info, Key help, Mod info, the tracker's fullscreen exit, the rack's column drag cancel; add the same for a cable in the hand (it had no Escape: it is let go where it was, as flip does).
3. Browser, prompt and error box unchanged (modals, they consume first).
4. Tests in src/escape/tests.rs on the whole App::show with real input events.
5. Docs: the reflows, ui_spec Escape rule, key help row.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-abbfcaec2758acdbb (based on main 50e7053).

Research: AI Song, Info, About, Key help, Mod info, tracker fullscreen and the rack's column drag each consumed Escape unconditionally, in App::show's call order. A held cable (audio or CV) had no Escape at all. No extra egui viewports (tracker.rs show_viewport is a ScrollArea). The browser, prompt and error box are modals and run first: unchanged.
Rule (crates/orb-ui/src/escape.rs): only the topmost visible Order::Middle layer consumes Escape (egui raises on open and on click); a window on top with no use for it (tracker in a window, idle rack, editors) leaves it and the windows below do not get it. New: Escape lets a held cable go where it was.
Evidence: 8 tests in src/escape/tests.rs on App::show with real pointer/key events. With take() ignoring the top window (the old behavior) 6 of the 8 fail; the focused-text-box and window-over-fullscreen-tracker tests also pass with it (guards).
Not covered: an open menu or context-menu popup is not a window here; by reading the code, one Escape still closes a popup and reaches the top window, as before. Not tried in the real app window.

Review round 1: added test escape_leaves_a_plugged_cable_picked_up_where_it_was (src/escape/tests.rs): Escape with a plugged cable's end in the hand, then release over a free jack, leaves the cables, the rack's settings and doc.modified unchanged. The rack has no undo (masterrack/patch.rs module doc), so no undo entry exists to check. It fails with the held cable's Escape disabled in patch.rs (stops at the '!holding' assertion), code restored. The Keyboard Shortcuts Escape row now names Mod Information and the Master Rack. cargo test -p orb-ui: 24 suites, 485 passed, 0 failed, 5 ignored; cargo +nightly fmt --all --check clean. Full suite and clippy left to the supervisor.

Merged by @supervisor on 2026-12-22 after review (MERGE, round 2). Supervisor checks on fd578ff (on 50e7053): cargo test 80 programs, 1129 passed, 0 failed, 11 ignored (orb-ui and the rest of the workspace as two parallel runs); clippy -D warnings clean; nightly fmt clean. No engine change.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Escape now goes to the floating window on top only (crates/orb-ui/src/escape.rs), for AI Song, About, File > Info, Key help, Mod info, the tracker's full screen, the rack's column drag and (new) a held cable. Docs: the two reflows, section 20 names the close box, ui_spec states the rule. Branch worktree-agent-abbfcaec2758acdbb, one commit. First round: cargo test 1128 passed, 0 failed, 11 ignored (ORB_CD_ISO unset), clippy -D warnings and nightly fmt check clean. After review round 1 (one more test, Key help row): cargo test -p orb-ui 485 passed, 0 failed, 5 ignored, fmt check clean; full suite and clippy not rerun here. Not tried in the real app window.
<!-- SECTION:FINAL_SUMMARY:END -->
