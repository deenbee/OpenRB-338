---
id: TASK-231
title: 'AI song format: the default prompt and the correction prompt'
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-18T00:19:29Z'
labels:
  - cli
  - docs
milestone: m-11
dependencies:
  - TASK-227
references:
  - docs/ai_song_format.md
priority: medium
type: feature
ordinal: 241000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why
m-11. The user wants a default prompt to give any AI so it writes a valid, musical ReBirth song on the first try.

## What to do
- Generate the prompt from schema/ai_song.schema.json and docs/ai_song_format.md (a Rust function the app and the CLI share, and orb song prompt [--idea TEXT] [-o FILE]), so it never drifts from the format. It contains:
  - the role and the rules: answer with the JSON only, in one fenced block, version 1;
  - the format, compactly;
  - every knob with its range and its one-line effect on the sound, so values are musical;
  - pattern and step notation with a worked example;
  - the arrangement and automation with ramps;
  - common mistakes to avoid (row length versus the pattern's length, ranges, undefined patterns);
  - one complete short example;
  - a place for the user's idea, and optionally the current song as JSON for "vary this".
- A correction prompt built from a list of import problems: "fix only these and return the whole JSON".
- Kept small enough for common AI context windows; state its size in tokens (approximate) in the docs.
- Test: the generated prompt mentions every field of the schema (no field forgotten) and its example validates.
- Optional evidence in notes: the prompt given to one or two AIs and whether their answers imported (by the user or by hand; no network calls from tests).
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 A shared function and orb song prompt [--idea] build the default prompt from the schema and the spec
- [ ] #2 The prompt covers every schema field (test) and its example validates (test)
- [ ] #3 A correction prompt is built from a list of import problems (test); the prompt's approximate size is documented
<!-- AC:END -->
