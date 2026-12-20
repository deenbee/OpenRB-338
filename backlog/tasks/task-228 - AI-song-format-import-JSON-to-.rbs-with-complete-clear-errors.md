---
id: TASK-228
title: 'AI song format: import JSON to .rbs with complete, clear errors'
status: Done
assignee:
  - '@agent-worker'
created_date: '2026-12-18T00:18:39Z'
updated_date: '2026-12-20T19:55:52Z'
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
The format is docs/ai_song_format.md (task-227) and schema/ai_song.schema.json; section 17 lists the errors and warnings.
- A crate module (for example crates/rbs/src/ai.rs, or a new crate orb-aisong if it fits better; say why) that reads the format of docs/ai_song_format.md into rbs::Song, without the arrangement's and automation's ramp expansion details if task "arrangement and automation" owns them (coordinate: this task reads the static parts, the arrangement and automation task adds the time-based parts; whichever lands first leaves a clear hook).
- Validation that collects ALL problems, not the first: each with the JSON path (e.g. tr808.patterns.A1.rows.BD), what was found and what was expected. Errors (stop the import) apart from warnings (a value taken from the default, an unknown key ignored, a pcf.wave above 54).
- The checks the schema cannot make and the import must (docs/ai_song_format.md section 17, "What only the import checks"): a word repeated in a 303 step ("C2 acc acc"); tie on step 1 or after a rest; steps or rows whose count is neither length nor 16, and rows of one pattern with different lengths; two arrangement entries or two automation points at one position; entries or points out of time order; ramp on the last point; loop.start + loop.length - 1 above 999; the info text's 400 bytes with a line break counting 2; characters outside Latin-1; the size of a preserve member.
- Tolerate how AIs answer: the JSON inside a ```json fenced block, or text before and after it; a trailing comma is an error with its line and column.
- orb song import IN.json -o OUT.rbs and orb song check IN.json (exit 1 on any error; --json prints the problems as JSON for tools).
- Tests: the two example songs (tests/ai_song/) import; one test per error kind (out of range, wrong row length, unknown pattern in the arrangement, unknown knob, bad note, bad position, malformed JSON, and each import-only check above); the output .rbs reads back with crates/rbs and plays in orb (render with no error).
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 orb song import IN.json -o OUT.rbs writes an .rbs that crates/rbs reads back and orb renders
- [x] #2 Validation reports every problem with its JSON path, what was found and what was expected; errors apart from warnings (one test per error kind)
- [x] #3 A fenced or text-wrapped answer imports; orb song check exits 1 on errors and has --json
- [x] #4 Every check the schema cannot make (docs/ai_song_format.md section 17: repeated step word, tie placement, row and step counts, two points or entries at one position, time order, ramp on the last point, loop overflow, text length, Latin-1, preserve sizes) is an import error with its path (one test each)
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. Module crates/orb-cli/src/ai_song/ (no new crate: rbs stays dependency-free, orb-cli already has serde_json and is the library orb-ui shares; tables.rs = the format's field tables, import.rs = validate+build in one pass collecting every problem, mod.rs = public Problem/Report types, fenced/wrapped JSON extraction, base64 size check, CLI runners).
2. Problem{severity,path,found,expected} public (Severity enum, strings); Report{problems,song}.
3. Static parts + arrangement + automation (ramp expansion exactly as spec 12) are all implemented here; writer order of same-position events: descending controller (as tick 0).
4. orb song import IN -o OUT / orb song check IN [--json] in main.rs.
5. Tests: crates/orb-cli/tests/ai_song_import.rs, one per error kind and per import-only check; examples import, read back with rbs and render with built-in kit; schema defaults cross-check.
6. Notes in task-230's description of what is already done.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-a7e285ecddff74814 (based on main 2c9032c).

Design and decisions. No new crate: the import lives in crates/orb-cli/src/ai_song/ (mod.rs problems, text extraction, base64 size check, the two commands; import.rs one pass that validates and builds; tables.rs the field tables). Why orb-cli: crates/rbs stays dependency-free (no serde_json), orb-cli already has serde_json and is the library orb-ui shares (info.rs), and task-232's UI window will call orb_cli::ai_song::import_text. Public API: Severity {Error, Warning}, Problem {severity, path, found, expected} (plain strings; Display, to_json), Report {problems, song} (errors(), warnings(), to_json(), to_text()), import_text, import_value, parse_text, base64_len. task-231's correction prompt takes problems through its own struct plus a From impl.
The time-based parts were simple, so they are done here, not deferred: arrangement entries, automation points, the exact section 12 ramp expansion, the position-0 events (point at 1.1.1 replaces the static value) in descending controller order, events of one position in descending controller order (an unverified choice; task-230 checks it against the original's save). task-230's description now says what is left.
Spec points settled by reading: unknown automation target = the 'unknown knob' error; unknown key (a section, a pattern, a row name like HH) = warning, ignored; an empty-pattern warning only for a machine present in the document and on (else every default machine warns); preserve is read and checked (base64 and sizes) then ignored with a warning (task-229 applies it); a tie error does not cascade: a failed step stays a rest so the next tie reports 'after a rest' (wording says 'or an unreadable step'). No Decide task needed.
Evidence: orb song check on a hostile fenced answer (tempo 900, repeated word, tie after a rest, 909 ACC F, arrangement 5.2, entry without keys, unknown target, unknown key) printed 8 error(s), 4 warning(s) with paths and exit 1. Examples: both import (acid_loop 0 problems, song_32_bars 2 warnings for the F3 shortcut), read back with rbs, every event passes orb_engine::load::control_range and the 767231-tick limit, render with the built-in kit and are not silent (test the_examples_import_read_back_and_render); orb song import then orb render then orb info on the acid loop works (test song_import_writes_a_song_that_renders). The ramp of the spec (40 to 120 over 8 bars) gives 41 at pos32 2, 42 at 5, 80 events between, 120 at 256 (test).
Environment trap: the scratchpad target dir was shared with a sibling agent (same session folder), so a link failed with LNK1104 on a running test exe; the final full run used a private target dir (t228-private).
Testing: cargo test --no-fail-fast exit 0, 77 programs ran, 1066 passed, 0 failed, 11 ignored (those that need ORB_CD_ISO and similar); crates/orb-cli/tests/ai_song_import.rs 50 tests; cargo clippy --all-targets -- -D warnings clean; cargo +nightly fmt --all --check clean.

Review round 1 (send back), fixed in the amended commit: (1) import.rs gated the patterns of a section on sec.patterns, so delay.patterns is only an ignored unknown key (test patterns_in_an_effect_section_are_ignored: song unchanged); (2) rows of one pattern are compared among themselves also when length is set (rows_differ; test with length 8 and rows of 16 and 8); the existing example test that wrongly allowed that was corrected; (3) every changed .rs line is at most 100 columns (awk length > 100 prints nothing); strings split with concat!; (4) docs/ai_song_format.md sections 14 and 17 tag the descending same-position event order [G], task-230 checks it. Rerun: cargo test --no-fail-fast exit 0, 77 programs, 1067 passed, 0 failed, 11 ignored; clippy and nightly fmt --check clean.

Merged by @supervisor on 2026-12-20 after review (round 1 SEND BACK, round 2 MERGE). Supervisor checks on c7b505f (on 2c9032c): cargo test --no-fail-fast exit 0, 77 programs, 1067 passed, 0 failed, 11 ignored; no changed .rs line over 100 columns; clippy -D warnings clean; nightly fmt clean. No engine change, so no corpus run.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
orb song import IN.json -o OUT.rbs and orb song check IN.json [--json] are in (crates/orb-cli/src/main.rs, crates/orb-cli/src/ai_song/). The import reads the whole format: globals, info, the four machines with patterns (303 steps with tie, flats and pitch shortcuts; 808 and 909 rows with x X f F), the mixer, the four effects, the arrangement, the automation with the exact ramp expansion, and the position-0 events; preserve is validated and then ignored with a warning (task-229). Every problem is collected with its JSON path, what was found and what was expected, as errors apart from warnings; a fenced or text-wrapped answer imports and malformed JSON gives the line and column. All checks of docs/ai_song_format.md section 17 are import errors with a test each (crates/orb-cli/tests/ai_song_import.rs, 50 tests). Both examples import, read back with crates/rbs and render. Tests: cargo test --no-fail-fast 1066 passed, 0 failed (77 programs), clippy and nightly fmt clean. Left for task-230: the writer order check against the original, the export folding, per-bar pattern test, round trip (its description says so). Branch worktree-agent-a7e285ecddff74814, one commit on main 2c9032c.
<!-- SECTION:FINAL_SUMMARY:END -->
