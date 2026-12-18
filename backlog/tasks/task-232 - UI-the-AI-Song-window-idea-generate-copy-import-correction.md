---
id: TASK-232
title: 'UI: the AI Song window (idea, generate, copy, import, correction)'
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-18T00:19:39Z'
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
- [ ] #1 File > AI Song... opens a window with the idea box, Start from the open song, Generate, Copy and Save...
- [ ] #2 Import of a pasted or opened answer opens a valid song as a new song; an invalid one opens nothing and lists the problems with Copy correction for the AI (tests through the app, headless)
- [ ] #3 File > Open accepts .orb.json; docs describe the window
<!-- AC:END -->
