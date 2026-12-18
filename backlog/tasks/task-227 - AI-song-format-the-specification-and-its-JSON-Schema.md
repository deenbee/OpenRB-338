---
id: TASK-227
title: 'AI song format: the specification and its JSON Schema'
status: To Do
assignee:
  - '@agent-complex'
created_date: '2026-12-18T00:18:15Z'
labels:
  - docs
  - cli
milestone: m-11
dependencies:
  - TASK-226
references:
  - docs/RBS42.txt
  - crates/rbs/src/lib.rs
  - docs/song_load.md
priority: medium
type: docs
ordinal: 237000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why
m-11 (AI song format). The user wants AI agents to write complete ReBirth songs in a simple, validated format. This task writes the format's specification and its JSON Schema, which every other m-11 task implements. It follows the user's choices in the Decide task it depends on.

## What to do
- docs/ai_song_format.md: the full specification, written for two readers, a developer and an AI. Cover every field of everything an .rbs holds except the Master Rack (docs/RBS42.txt, crates/rbs/src/lib.rs):
  - globals and song info;
  - the TB-303s, TR-808 and TR-909: enabled, every knob by its panel name, 32 patterns with length, scale, steps, accent, slide, tie, octave and flam;
  - the mixer: level, pan, delay send, dist per channel, compressor and PCF routing;
  - Delay, Dist, PCF and Compressor;
  - the arrangement and automation, including ramps, enabling and disabling a machine, and changing the routing over time.
- For each knob: its range, its default in a new song (orb-ui's new song), and what it does to the sound in one line. The default prompt reuses these lines.
- Defaults: every field is optional except "format" and "version". A missing field takes the new song's value. Say exactly what a missing pattern or missing arrangement means.
- What is pattern mode and what is song mode; how the arrangement maps to the controller 0x01 events and automation to the tracks' events (positions in 32nd notes, engine tick = pos * 24). Point out the original's quirks that matter (docs/song_load.md).
- schema/ai_song.schema.json (JSON Schema 2020-12), with ranges, enums and descriptions. It is the source the default prompt and the validator use.
- Two complete example songs under tests/ai_song/ (a short acid loop in pattern mode; a 32-bar song with arrangement changes, a filter ramp and a mute), valid against the schema.
- Split the rest of m-11 if the design shows a different split than the tasks already in the milestone; update their descriptions through the backlog CLI only if they are still unassigned or To Do and say so in notes.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 docs/ai_song_format.md specifies every field of an .rbs except the Master Rack, with each knob's range, new-song default and one-line effect
- [ ] #2 schema/ai_song.schema.json (2020-12) has ranges, enums and descriptions for every field
- [ ] #3 Two example songs under tests/ai_song/ validate against the schema (test)
<!-- AC:END -->
