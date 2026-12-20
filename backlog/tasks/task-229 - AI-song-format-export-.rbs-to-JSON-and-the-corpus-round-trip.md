---
id: TASK-229
title: 'AI song format: export .rbs to JSON and the corpus round trip'
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-18T00:18:59Z'
updated_date: '2026-12-20T14:06:20Z'
labels:
  - cli
  - tests
milestone: m-11
dependencies:
  - TASK-228
references:
  - docs/ai_song_format.md
  - tests/refs/manifest.json
priority: medium
type: feature
ordinal: 239000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why
m-11. To let an AI read and change an existing song, and to prove the format covers everything an .rbs holds, orb must write any .rbs as the JSON format and get the same song back.

## What to do
- orb song export IN.rbs [-o OUT.orb.json] [--no-preserve]: writes the format of docs/ai_song_format.md (section 15), readable: patterns as the format's strings, the arrangement and automation as the format's lists, only non-default values unless --full. Ramps follow the one rule of section 15: each event is written as a point, and a run is folded into a ramp only when expanding that ramp gives exactly the same events. This task writes the points; task-230 adds the lossless folding.
- The "preserve" object (decision task-226 8A), with the import rules of section 15: what the format does not model, so that import(export(song)) is byte for byte the same .rbs.
- Round-trip test over the reference corpus (tests/refs/manifest.json songs, and the shipped songs from ORB_CD_ISO when set, skipping with a message otherwise): .rbs to JSON to .rbs is byte for byte equal with preserve; without preserve, the rebuilt song's modeled fields are equal and its render equals the original's render.
- Also ReBirth 1.x songs (crates/rbs/src/rb1x.rs) export: say what is kept.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 orb song export IN.rbs writes the format, readable, non-default values only unless --full
- [ ] #2 Every corpus song round-trips byte for byte with preserve; without it the render is equal (test; shipped songs with ORB_CD_ISO, skipped with a message otherwise)
- [ ] #3 ReBirth 1.x songs export; docs say what is kept
<!-- AC:END -->
