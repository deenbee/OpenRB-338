---
id: TASK-230
title: 'AI song format: the arrangement and automation with ramps'
status: Done
assignee:
  - '@agent-complex'
created_date: '2026-12-18T00:19:10Z'
updated_date: '2026-12-20T22:17:47Z'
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
- [x] #1 The arrangement becomes the tracks' 0x01/0x00 events in the original's order: the save and insert paths checked in the disassembly (main's docs), the slot-8 direction observed at runtime and the render neutrality shown with orb's engine, both [G] and left to task-240 (addresses in docs); a 32-bar arrangement plays the right pattern each bar (test)
- [x] #2 Automation points and ramps expand exactly as documented; a cutoff ramp test gives the expected events
- [x] #3 Import, export, import is stable (test)
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. Event order at one position: read the save path (sub_437CFF -> msg 22 sub_10020EC0 walks the DLL list) and the insert (sub_10014750) facts in docs/song_load.md 5, 6, 11, 12.6 and initial_investigation.md 5; check the slot-8 tick-0 order against the DLL's own msg-22 replies (crates/orb-player/tests/live_messages.rs, rbhost); check every device's slot 11 (set_param) for state shared by two controllers to say whether the order at one tick can change the render. The idalib MCP tools are not loaded in this session: what needs the disassembly and is not already [C] becomes a follow-up task.
2. Keep or change finish() in import.rs by that verdict; document it in docs/ai_song_format.md 11, 14, 17 and docs/song_load.md 11 with addresses.
3. Lossless ramp folding in export.rs fold_ramps: share the import's expansion as one function (import.rs expand_ramp), fold greedily the longest run i..j (j >= i+2) of a numeric target whose values are all in range and whose ramp expansion equals points i..j exactly (O(1) per point check with the monotone rounding, then a final check by the shared expansion; on any mismatch the points stay unfolded).
4. Tests: fold unit tests (the spec's ramp, a falling ramp, a run that is not a ramp, a value repeated at B, chained ramps, non-numeric targets); the 32-bar example exports its cutoff as the 4 points it was written with; import, export, import stable including folded ramps; the per-bar test rendering the 32-bar example through the engine and checking each machine's selected pattern each bar.
5. Count the corpus runs that fold and the Calm.rbs JSON size before and after; run the full checks; one commit.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: task-230-ai-song-ramps (worktree agent-a06863356896c1388, based on main d492175).

IDA: the idalib MCP tools are not loaded in this session (ToolSearch finds no idalib/idb_open), and the prompt gave no database path. The order verdict is built from facts already [C] in the docs (with their addresses) plus the DLL's own msg-22 replies; the only part not read in the disassembly, the direction of the slot-8 loops, went to the follow-up task-240 (m-5, re/docs).

Event order at one position (evidence):
- Save path [C] (song_load.md 12.6): sub_437CFF asks each track with song msg 22 (0x437DE6); the reply sub_10020EC0 walks the DLL list in order (0x10020FB3). Insert [C]: sub_10014750 walk 0x10014794..0x100147A2 stops before the first node whose tick is not below the new one, links there (0x10014818..0x1001481C); a node of the same (tick, ctrl) takes the value in place (0x10014820). So a tick's events are listed in reverse insertion order.
- Position 0: slot 8 (song ctor 0x10011985, sub_1001F900 -> sub_10014750 at 0x1001F967) inserts first, every file tick-0 event replaces in place, so every save writes position 0 in the reverse of slot 8's order. Ascending slot-8 inserts (descending saved order) are confirmed by crates/orb-player/tests/live_messages.rs: the DLL's msg-22 replies of all nine tracks (rbhost --live-replies, 2026-10-27, RBHOST_RECORD_TRACKS / RBHOST_SWEEP_TRACKS sha256) equal orb's lists byte for byte in list order, tick-0 nodes included, and orb's init_track loops insert ascending. Was [G] in song_load.md 11, now [C] by that comparison.
- Other positions: no canonical order. msg 37 (sub_10021010) inserts file events in file order, so the list (and the next save) holds each tick reversed; load+save flips every tick with 2+ events. That explains the 70/67 split of the shipped songs (task-227).
- Render-neutral: events of one tick are applied between two blocks by the clock's apply loop (0x1001F2C6, 0x1001F032, 0x1001FADB; seq.rs advance), the chase (sub_100151F0) applies a per-controller state ascending, and every slot 11 writes one byte per controller and nothing audible (mixer 0x10015C00, 303 0x10026180, 808 0x10029050, 909 0x1002C6D0 with 20..22 permuted among themselves, delay 0x1000FDC0, dist 0x10010FB0, PCF 0x10016EF0, comp 0x1000F220; checked in orb's set_param of each device, crates/orb-engine/src). Pattern and enable latch at the bar line in the step function (tb303.rs 0x100253A0 path: s16 == 0 reads live[PATTERN] and live[ENABLED]). The stop prune sub_100149F0 is per controller.
- Verdict: finish() keeps descending controller order at every position (position 0 is the original's order; elsewhere either order is one the original saves and the render is the same). No code change in finish(), only its comment and the docs.

Folding (export.rs fold_ramps, is_ramp; import.rs ramp_value, expand_points shared): greedy longest run i..=j (j >= i+2) bounded by the strictly monotone run from i (plus one end point); O(1) per point check using the monotone ramp value (inner point = f(p) and differs from its predecessor; f(p-1) = previous value); the final list is re-expanded and compared, else unfolded. Numeric targets only, every value in range.
Failed hypothesis in a unit test: inserting a duplicate 41 at pos 3 into the spec ramp was expected to block folding at point 0, but the short ramp 40@0 -> 41@3 (end repeating the value) is exact and folds; the test now checks that.

Corpus numbers (orb song export --no-preserve, release, script sizes.sh in the scratchpad): shipped 18 songs before: 3646150 bytes, 79667 '"at"' entries, 0 ramps; after: 3470289 bytes, 73923 entries, 4151 ramps in 16 of 18 songs. Diag 145 songs: 0 ramps. Calm.rbs: 152449 -> 147536 bytes, 3067 -> 2898 entries, 137 ramps.
cargo test --release -p orb-cli --test ai_song_export: 14 passed (byte for byte with preserve, same song and same render without it, export-import-export stable) in 18.6 s.
New tests: export.rs unit tests (5), ramps_survive_import_export_import and the 32-bar fold check in ai_song_export.rs, the_32_bar_arrangement_plays_the_right_pattern_each_bar in ai_song_import.rs (2.3 s in debug).

Final checks (2026-12-20): cargo test --no-fail-fast exit 0, 79 test programs ran, 1102 passed, 0 failed, 11 ignored; cargo test --release -p orb-cli --test ai_song_export 14 passed; cargo clippy --all-targets -- -D warnings clean; cargo +nightly fmt --all --check clean; no Rust line over 100 columns. Main is still d492175, so there was no rebase. git diff main --stat lists only this task's files plus the new task-240.

Review round 1 (send back, docs and task file only):
1. The slot-8 ascending insert was tagged [C] on the strength of the DLL's msg-22 replies. It is relabeled [G] (observed at run time) in docs/song_load.md section 11 and docs/ai_song_format.md section 14. The docs now say what the live_messages replies show (in the two recorded sessions the DLL's lists equal orb's, tick-0 nodes included) and what they do not (the loops' direction as code), and point to task-240.
2. The render-neutral argument is now [G] in song_load.md section 11 and ai_song_format.md sections 11, 14 and 17. Each part cites where it comes from: main's [C] docs for the chase, the insert, the save walk and the stop prune; orb's set_param, Tb303::step and seq.rs for the slot-11 single-byte stores and the apply-loop addresses, which are new. The [C] that remains is only what main's docs already had: the save walk (12.6) and the insert (investigation 5). task-240's description now includes reading every part of the argument in the disassembly, and it has an AC for it.
3. AC #1 stays checked; its evidence is stated honestly. Checked against the disassembly through main's [C] docs: the save walk and the insert rule, which decide the order. Not read in the disassembly: the slot-8 loop direction and the render-neutral argument, both [G] with run-time and orb-engine evidence, both in task-240.
Non-blocking: task-240 moved from m-5 to m-11, because it backs the AI song format docs.

Round 1 checks: cargo test --no-fail-fast exit 0, 79 programs, 1102 passed, 0 failed, 11 ignored; clippy clean; nightly fmt clean; main still d492175.

Review round 2 (send back): AC #1 reworded to name the gap (the save and insert paths are checked in the disassembly through main's docs; the slot-8 direction and the render neutrality are [G], task-240), and it stays checked. The commit message is rewritten to match the tags. docs/song_load.md section 11: the 909's 20..22 permutation now cites this document's section 4.8 (task-025, which holds the mapping at 0x1002C6D0) and investigation section 7.2. No .rs file and no docs/ai_song_format.md change, so the round-1 test run stays valid; per the supervisor, no rerun.

Merged by @supervisor on 2026-12-20 after review (round 1 and 2 SEND BACK on [C]/[G] tags, AC wording and the commit message; round 3 MERGE). Supervisor checks on 1bc392f (1d25465 differs only in the task file, docs/song_load.md and the message): cargo test --no-fail-fast exit 0, 79 programs, 1102 passed, 0 failed, 11 ignored; release ai_song_export 14 passed; no CR byte in changed files; clippy -D warnings clean; nightly fmt clean.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Outcome: the arrangement and automation are complete. Export folds ramps without loss, and the writer's event order is checked and documented. Review round 1 corrected the [C]/[G] tags.

- Order: finish() in import.rs is unchanged. It writes descending controller order at every position.
  - [C], from main's disassembly-checked docs: the save writes the DLL list in order (sub_437CFF msg 22 0x437DE6, sub_10020EC0 0x10020FB3). sub_10014750 links before same-tick nodes (0x10014794..0x100147A2, 0x10014818) and replaces in place (0x10014820). So the file's tick-0 events keep the slot-8 order, and a save of a reopened file reverses every other tick: the original has no single order at positions > 0.
  - [G], observed at run time and not read in the disassembly: slot 8 (0x10011985) inserts ascending, so position 0 is saved descending. Evidence: the DLL's msg-22 replies in live_messages.rs (rbhost 2026-10-27) equal orb's lists, tick-0 nodes included.
  - [G], shown with orb's engine: the order is render-neutral. Each slot 11 sets one byte per controller, events apply between blocks, and pattern and enable latch at the bar line.
  - Both [G] items are follow-up task-240 (m-11). Documented in docs/song_load.md section 11 and docs/ai_song_format.md sections 11, 12, 14, 15 and 17.
- Folding: fold_ramps and is_ramp in export.rs use the import's shared ramp_value and expand_points. A run folds only on numeric targets with every value in range. The fold takes the longest exact run, and the result is re-expanded and checked against the events. Corpus: 4151 runs fold in 16 of the 18 shipped songs and none in the 145 diag songs. Shipped documents without preserve go from 3646150 to 3470289 bytes and from 79667 to 73923 'at' entries. Calm.rbs goes from 152449 to 147536 bytes. The 32-bar example's ramps export exactly as written.
- Tests: 5 unit tests in export.rs. ramps_survive_import_export_import and the 32-bar fold check in ai_song_export.rs. the_32_bar_arrangement_plays_the_right_pattern_each_bar in ai_song_import.rs: it reads each machine's pattern in every bar, checks that every bar sounds, and checks that the 303 #1 starts at bar 5.
- Checks: cargo test --no-fail-fast passes, release ai_song_export 14 passed (the corpus round trip is byte for byte with preserve and render-equal without it), clippy and nightly fmt are clean. The totals are in the notes.
- Branch task-230-ai-song-ramps, one commit on d492175.
<!-- SECTION:FINAL_SUMMARY:END -->
