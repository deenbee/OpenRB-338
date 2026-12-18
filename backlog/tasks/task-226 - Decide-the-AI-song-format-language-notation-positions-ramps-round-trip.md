---
id: TASK-226
title: 'Decide: the AI song format (language, notation, positions, ramps, round trip)'
status: Done
assignee:
  - '@pingw33n'
created_date: '2026-12-18T00:17:59Z'
updated_date: '2026-12-18T00:22:09Z'
labels:
  - decision
  - cli
milestone: m-11
dependencies: []
references:
  - docs/RBS42.txt
  - crates/rbs/src/lib.rs
priority: medium
type: spike
ordinal: 236000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why
The user (2026-12-17) wants a song format that any AI agent (ChatGPT, Claude, others) can write so a ReBirth song can be made by an AI and loaded in OpenRB-338: complete (knobs, patterns, the song-mode pattern changes, automation), simple to write, validated with clear errors. Milestone m-11. This task holds the choices the design (the next task) builds on.

## Scope of the format (settled with the user)
Everything an .rbs holds (docs/RBS42.txt; crates/rbs/src/lib.rs models it) except the Master Rack: globals (mode, tempo, shuffle, loop, vintage), the mod name, song info (title, text, web page, show on open), the two TB-303s, TR-808 and TR-909 (enabled, every knob, 32 patterns each), the mixer (level, pan, delay send, dist per channel; compressor and PCF routing), Delay, Dist, PCF and Compressor knobs, the song-mode arrangement (the "selected pattern" controller 0x01 events of each machine's track) and every automation event of every track.

## Options to decide

1. **Language.** A: JSON with a published JSON Schema (recommended: every AI writes it well and it validates strictly). B: YAML (easier for people, looser). C: TOML.
2. **TB-303 steps.** A: one short string per step, e.g. "C2 acc slide", "D#2 up", "tie", "-" for a rest (recommended: compact, easy to align). B: an object per step ({"note":"C2","accent":true,...}).
3. **Drum patterns.** A: one string per instrument row with one character per step: "x" hit, "." rest, "f" flam (909 only), plus an "ACC" row (recommended: 16 aligned characters, which AIs count far better than long arrays). B: a list of hit step numbers per instrument.
4. **Positions in time** (arrangement and automation; .rbs stores 32nd notes). A: "bar.beat.16th" strings counted from 1 as the panel shows them, with an optional fourth field 1 or 2 for the 32nd (recommended). B: a number of bars as a decimal. C: raw 32nd-note ticks.
5. **Automation ramps.** A: a ramp between two points expands to one event per 32nd note, with repeated values dropped (recommended: the finest the format stores). B: one event per 16th.
6. **Pattern names.** A: as on the panel, banks A to D and 1 to 8 ("A1".."D8") (recommended). B: numbers 1 to 32.
7. **File extension.** A: .orb.json (recommended: any JSON tool opens it). B: .rbj.
8. **Round trip of what the format does not model** (reserved bytes, unknown chunks, the mod's ftp and www strings, bytes after the last event). A: export writes them into an optional "preserve" object (base64) that an AI can leave out; with it, .rbs to JSON to .rbs is byte for byte; without it, the song is rebuilt from defaults and renders the same (recommended). B: no preserve; the round trip is checked as equal render and equal modeled fields only.

## Recommendation
1A, 2A, 3A, 4A, 5A, 6A, 7A, 8A.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 The user chose an option for each of the 8 points
<!-- AC:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Decided by @pingw33n on 2026-12-17: all eight recommendations. 1A JSON with a published JSON Schema; 2A TB-303 steps as short strings ("C2 acc slide", "tie", "-"); 3A drum rows as one character per step ("x" hit, "." rest, "f" flam on the 909) with an ACC row; 4A positions "bar.beat.16th" from 1 with an optional fourth field for the 32nd; 5A ramps expand to one event per 32nd note, repeated values dropped; 6A pattern names A1..D8 as on the panel; 7A extension .orb.json; 8A an optional "preserve" object makes the .rbs round trip byte for byte. Applied by task-227 onward.
<!-- SECTION:FINAL_SUMMARY:END -->
