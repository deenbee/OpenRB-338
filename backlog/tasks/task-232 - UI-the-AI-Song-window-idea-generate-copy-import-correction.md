---
id: TASK-232
title: 'UI: the AI Song window (idea, generate, copy, import, correction)'
status: Done
assignee:
  - '@agent-worker'
created_date: '2026-12-18T00:19:39Z'
updated_date: '2026-12-20T22:54:03Z'
labels:
  - ui
milestone: m-11
dependencies:
  - TASK-228
  - TASK-230
  - TASK-231
references:
  - crates/orb-ui/src/menu.rs
priority: medium
type: feature
ordinal: 242000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why
m-11. The user (2026-12-17) wants all of this in the app: a window in the menu where they write their idea, generate the prompt, copy or save it, then import the AI's answer; when it fails, the window says what is missing or wrong and builds the correction prompt for the AI.

## What to do
- A window "AI Song…" opened from the menu (File, beside New and Open; say where in docs).
- **Idea:** a multi-line text box for the user's idea (style, tempo, machines, bars, filter sweeps, mood), and a check "Start from the open song" (adds the open song as JSON so the AI varies it).
- **Generate:** builds the default prompt (the shared function of the prompt task) with the idea. Copy (to the clipboard) and Save… (.txt).
- **Import:** paste the AI's answer in a text box, or Open… a .json/.txt file. Import accepts a fenced block or text around the JSON.
  - If valid: opens as a new song (asks to save the open song if modified, as File > New does), ready to play and save as .rbs; warnings listed.
  - If invalid: nothing is opened. The problems are listed, each with its path and what was expected, errors apart from warnings, and a button "Copy correction for the AI" that copies the correction prompt. The user pastes the corrected answer and imports again.
- File > Open also accepts .orb.json directly (the same import; on error it opens this window with the problems).
- The window keeps its text while the app runs (not saved to ui.toml: task-215 keeps only visual preferences).
- Tests through the app (headless, no visible window): generate gives the prompt with the idea; a valid answer opens the song; a broken answer lists the problems and the correction prompt contains them; a fenced answer with text around it imports.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 File > AI Song... opens a window with the idea box, Start from the open song, Generate, Copy and Save...
- [x] #2 Import of a pasted or opened answer opens a valid song as a new song; an invalid one opens nothing and lists the problems with Copy correction for the AI (tests through the app, headless)
- [x] #3 File > Open accepts .orb.json; docs describe the window
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. New module orb-ui/src/ai_song.rs: window state (idea, use_current, prompt, answer, problems, outcome) and App methods ai_generate / ai_copy_prompt / ai_save_prompt / ai_import / import_now / ai_copy_correction / ai_load_answer, with a Sink abstraction for the clipboard (memory sink for headless tests).
2. Menu: File > AI Song... (after Open...), Then::Import for the unsaved-changes prompt, File > Open takes NAME.orb.json (browser lists it; open_song intercepts it), browser modes OpenAnswer and SavePrompt.
3. Imported song = Untitled, marked modified, default rack, no .rbr written.
4. Tests crates/orb-ui/tests/ai_song.rs (headless); docs ai_song_format.md section 20 and ui_spec.md; dev options --ai-song/--ai-idea/--ai-answer for screenshots.
5. cargo test, clippy, fmt, two screenshots.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-a9fe68f54be4c4a08

Plan recorded after the first code pass (late). Decisions made inside the task text: menu item placed right after Open...; imported song is marked modified (never saved, closing asks); Open... in the window loads the file into the box and imports at once; Copy correction is shown only after a failed import and lists errors and warnings; correction prompt carries the answer exactly as in the box (a fenced answer with prose around it keeps them). Copy/Paste app shortcuts now skip when a text box has focus (a pasted answer must not also trigger the panel's Paste).

Evidence: cargo test --no-fail-fast exit 0, 80 programs, 1111 passed, 0 failed, 11 ignored; clippy -D warnings clean; nightly fmt --check clean. New tests: crates/orb-ui/tests/ai_song.rs (8, headless) and main.rs parse test. Screenshots (debug build, --ai-song): C:/Users/dnbst/AppData/Local/Temp/claude/s/312240598610/scratchpad/ai_song_idea.png (idea typed, prompt generated: 19681 characters) and C:/Users/dnbst/AppData/Local/Temp/claude/s/312240598610/scratchpad/ai_song_problems.png (broken answer: tempo 900 and shuffle 140, 2 errors listed, Copy correction button). Not done / limits: the correction prompt carries the answer text as typed (prose around a fenced answer included); a real system-clipboard Copy was not exercised in tests (memory sink), only compiled. Follow-up idea (not created): Escape does not close the window (text focus).

Merged by @supervisor on 2026-12-20 after review (MERGE, round 1; non-blocking items moved to task-241). Supervisor checks on 0986197 (on 72147f5): no CR byte in changed files; the two lines over 100 columns (main.rs:397, session.rs:101) predate this task; cargo test --no-fail-fast exit 0, 80 programs, 1111 passed, 0 failed, 11 ignored; clippy -D warnings clean; nightly fmt clean.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
File > AI Song... (after Open...) opens the window in crates/orb-ui/src/ai_song.rs: idea box, Start from the open song, Generate (default_prompt; Copy to clipboard, Save... as .txt), answer box with Import and Open..., problem list (errors then warnings, path/found/expected) and Copy correction for the AI (correction_prompt). A valid answer opens as a new Untitled song marked modified, asking to save the open modified song first (Then::Import), writing no .rbr; an invalid one opens nothing. File > Open lists and takes NAME.orb.json (same import; on error the window opens with the problems); the command line also opens it as a never-saved song. Docs: docs/ai_song_format.md section 20, docs/ui_spec.md File table. Tests: 8 headless in crates/orb-ui/tests/ai_song.rs (generate with idea, valid, fenced-with-text, unsaved prompt with Cancel/Don't Save, broken + correction contains the problems, Open file and File > Open .orb.json, window draws); full cargo test 1111 passed 0 failed. Branch worktree-agent-a9fe68f54be4c4a08.
<!-- SECTION:FINAL_SUMMARY:END -->
