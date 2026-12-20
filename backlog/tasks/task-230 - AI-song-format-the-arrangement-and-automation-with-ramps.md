---
id: TASK-230
title: 'AI song format: the arrangement and automation with ramps'
status: To Do
assignee:
  - '@agent-complex'
created_date: '2026-12-18T00:19:10Z'
updated_date: '2026-12-20T20:40:13Z'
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
The format is specified in docs/ai_song_format.md (task-227): the arrangement in section 11, the automation and the exact ramp expansion in section 12, the position-0 events in section 14, export and preserve in section 15. Implement it as written there; a change to the format goes back into the specification and the schema (schema/ai_song.schema.json) in the same commit.
- The arrangement: per machine, a list of entries {"at": bar start, "pattern": "A1".."D8", "on": bool} (pattern, on, or both) that becomes the track's controller 0x01 (selected pattern) and 0x00 (enabled) events. Fix the writer's order of the two events at one position (the shipped songs hold both orders, docs/song_load.md section 11; check what the original's save writes against the disassembly) and document it.
- Automation: per target (section.key, the 105 targets of the schema), points {"at", "value", "ramp"?}, each a jump, or with "ramp": true a linear ramp to the next point expanded exactly as section 12 says (one event per 32nd note, integer rounding half away from zero, repeated values dropped).
- The position-0 events of every automatable controller from the static values or the points at 1.1.1 (section 14).
- Positions as the spec says; the song length follows the last event plus the loop.
- Export (orb song export) writes events back as points, and folds runs that are exactly a ramp back into a ramp only if that is lossless.
- Tests: an arrangement over 32 bars plays the right pattern on each bar (render and the engine's selected pattern per bar; tests/ai_song/song_32_bars.orb.json is such a song); a ramp of cutoff 40 to 120 over 8 bars gives the events of the spec's example; import then export then import is stable.

## Done by task-228 (read this first)
task-228 (the import) already implements, in crates/orb-cli/src/ai_song/import.rs, everything the static import needs AND the time-based parts as the spec writes them: the arrangement entries (controller 1 pattern, controller 0 on, at (bar-1)*32), the automation points, the exact ramp expansion of section 12 (function `expand`; tests the_ramp_of_the_specification_expands_as_documented and a_falling_ramp_rounds_half_away_from_zero in crates/orb-cli/tests/ai_song_import.rs), the position-0 events of every automatable controller in descending controller order with the point or entry at 1.1.1 replacing the static value (`finish`), and every validation (order, duplicates, ramp on the last point or a non-numeric target, bar starts). The two example songs import, read back and render. What is left for this task: (1) fix the writer order of the two events of one arrangement entry and of events sharing a position against the original save and the disassembly (task-228 writes descending controller order, as the tick-0 block, and sorts by position; change `finish` if the original differs) and document it; (2) the export direction: events back to points and the lossless ramp folding (`orb song export` is task-229, the folding is here); (3) the per-bar test that renders the 32-bar example and checks the engine selects the right pattern each bar; (4) import, export, import stability. Acceptance criteria 1 and 2 need only the order check and the extra tests; 3 needs the export.

## Done by task-229 (the export; read this too)
`orb song export` and `preserve` are in (crates/orb-cli/src/ai_song/export.rs, preserve.rs, docs/ai_song_format.md section 15). What is left for the folding and the order:
- **The folding hook.** `fold_ramps(points: Vec<(pos, value)>, target) -> Vec<(pos, value, ramp)>` in export.rs is called for every automation target and today writes each event as a point (ramp false). Fold a run into a ramp there only when expanding it with the import's `expand` (import.rs) gives exactly the same events (the one rule of section 15). Export, import, export must stay stable and the corpus round trip must still pass (crates/orb-cli/tests/ai_song_export.rs: byte for byte with preserve, the same song and the same render without it). The corpus' automation (the shipped songs hold thousands of events) is the real test data; the 32-bar example's cutoff ramp is 80 points today (test the_examples_export_import_export_is_stable).
- **The writer's order.** Export reads the order of the events of one position as no input (it writes a set of points by position and controller), so the order is decided only by `finish` in import.rs (descending controller order, [G]). The round trip with preserve needs no order, because an unchanged track keeps its body; without preserve the corpus songs are the same song for the engine and render the same, with that order. Checking it against the original's save (section 12.6 of docs/song_load.md says the original saves the DLL's list order, each tick's events reversed after a reopen) stays task-230's.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 The arrangement becomes the tracks' 0x01/0x00 events in the original's order (checked against the disassembly, addresses in docs); a 32-bar arrangement plays the right pattern each bar (test)
- [ ] #2 Automation points and ramps expand exactly as documented; a cutoff ramp test gives the expected events
- [ ] #3 Import, export, import is stable (test)
<!-- AC:END -->
