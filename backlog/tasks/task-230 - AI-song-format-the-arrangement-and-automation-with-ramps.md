---
id: TASK-230
title: 'AI song format: the arrangement and automation with ramps'
status: To Do
assignee:
  - '@agent-complex'
created_date: '2026-12-18T00:19:10Z'
labels:
  - cli
  - re
milestone: m-11
dependencies:
  - TASK-228
references:
  - docs/ai_song_format.md
  - docs/song_load.md
priority: medium
type: feature
ordinal: 240000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why
m-11. The user insisted the AI format must cover the song's evolution over time: the patterns each machine plays as the song goes on, and the automation of every knob, without the AI writing hundreds of events by hand.

## What to do
- The arrangement: per machine, a list of [position, pattern or "off"] that becomes the track's controller 0x01 (selected pattern) and 0x00 (enabled) events, as the original writes them when a song is recorded (docs/song_load.md, docs/initial_investigation.md; check against the disassembly for the event order at one position and what the original does with a pattern change mid-bar).
- Automation: per target (machine knob, mixer channel control, effect knob, compressor and PCF routing), a list of points [position, value], each a jump, or with "ramp": true a linear ramp to the next point expanded as the Decide task chose (repeated values dropped). The expansion is exact and documented (rounding of each step).
- Positions as the Decide task chose; the song length follows the last event plus the loop.
- Export (orb song export) writes events back as points, and folds runs that are exactly a ramp back into a ramp only if that is lossless.
- Tests: an arrangement over 32 bars plays the right pattern on each bar (render and the engine's selected pattern per bar); a ramp of cutoff 40 to 120 over 8 bars gives the expected events; import then export then import is stable.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 The arrangement becomes the tracks' 0x01/0x00 events in the original's order (checked against the disassembly, addresses in docs); a 32-bar arrangement plays the right pattern each bar (test)
- [ ] #2 Automation points and ramps expand exactly as documented; a cutoff ramp test gives the expected events
- [ ] #3 Import, export, import is stable (test)
<!-- AC:END -->
