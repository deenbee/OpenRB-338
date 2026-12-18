---
id: TASK-228
title: 'AI song format: import JSON to .rbs with complete, clear errors'
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-18T00:18:39Z'
labels:
  - cli
milestone: m-11
dependencies:
  - TASK-227
references:
  - docs/ai_song_format.md
  - crates/rbs/src/lib.rs
priority: medium
type: feature
ordinal: 238000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why
m-11. An AI's JSON song must become a normal .rbs song (openable in the original ReBirth as well), and when it is wrong the user and the AI need to know exactly what to fix.

## What to do
- A crate module (for example crates/rbs/src/ai.rs, or a new crate orb-aisong if it fits better; say why) that reads the format of docs/ai_song_format.md into rbs::Song, without the arrangement's and automation's ramp expansion details if task "arrangement and automation" owns them (coordinate: this task reads the static parts, the arrangement and automation task adds the time-based parts; whichever lands first leaves a clear hook).
- Validation that collects ALL problems, not the first: each with the JSON path (e.g. tr808.patterns.A1.BD), what was found and what was expected. Errors (stop the import) apart from warnings (a value taken from the default, an unknown key ignored).
- Tolerate how AIs answer: the JSON inside a ```json fenced block, or text before and after it; a trailing comma is an error with its line and column.
- orb song import IN.json -o OUT.rbs and orb song check IN.json (exit 1 on any error; --json prints the problems as JSON for tools).
- Tests: the two example songs import; one test per error kind (out of range, wrong row length, unknown pattern in the arrangement, unknown knob, bad note, bad position, malformed JSON); the output .rbs reads back with crates/rbs and plays in orb (render with no error).
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 orb song import IN.json -o OUT.rbs writes an .rbs that crates/rbs reads back and orb renders
- [ ] #2 Validation reports every problem with its JSON path, what was found and what was expected; errors apart from warnings (one test per error kind)
- [ ] #3 A fenced or text-wrapped answer imports; orb song check exits 1 on errors and has --json
<!-- AC:END -->
