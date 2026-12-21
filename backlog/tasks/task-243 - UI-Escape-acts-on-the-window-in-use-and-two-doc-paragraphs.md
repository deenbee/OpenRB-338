---
id: TASK-243
title: 'UI: Escape acts on the window in use, and two doc paragraphs'
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-21T02:10:39Z'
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
- [ ] #1 With the AI Song window open but not in use, Escape leaves the tracker's fullscreen, cancels a rack column drag and closes the About window above it, and the AI Song window stays open (tests)
- [ ] #2 With the AI Song window in use, Escape closes it and keeps its text (test)
- [ ] #3 The two documents are reflowed and section 20 names the close box
<!-- AC:END -->
