---
id: TASK-231
title: 'AI song format: the default prompt and the correction prompt'
status: Done
assignee:
  - '@agent-worker'
created_date: '2026-12-18T00:19:29Z'
updated_date: '2026-12-20T20:21:01Z'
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
- [x] #1 A shared function and orb song prompt [--idea] build the default prompt from the schema and the spec
- [x] #2 The prompt covers every schema field (test) and its example validates (test)
- [x] #3 A correction prompt is built from a list of import problems (test); the prompt's approximate size is documented
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. crates/orb-cli/src/ai_prompt.rs: shared module (orb-ui already depends on orb-cli; same pattern as info.rs) building the prompt at run time from include_str! of the schema (ranges, defaults, enums) and the spec (knob order and one-line effects, first example). 2. orb song prompt [--idea|--idea-file] [--current] [--correction --with-format] [-o] (a SongCmd enum in main.rs). 3. Correction prompt from a minimal Problem struct. 4. tests/ai_prompt.rs: every schema field mentioned, example/fragments validate with boon, correction prompt, markers, size bound. 5. docs/ai_song_format.md section on the prompt and its size.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-ab97dd25e296d6679

Design: crates/orb-cli/src/ai_prompt.rs is a module of orb-cli (orb-ui already depends on orb-cli for info.rs; no new crate/dependency). It include_str!s the schema and the spec and builds the prompt at run time: ranges/defaults/enums from the schema, order and one-line effects from the spec tables (parse of 'What it does' columns, internal references dropped), the complete example = the spec's first json block, automation targets from the schema. Hand-written text: role, musical advice, notation, arrangement/automation rules, mistakes, two fragments (ARRANGEMENT_EXAMPLE, AUTOMATION_EXAMPLE, validated by the test). Problem struct is minimal (path, found, expected, severity); task-228 adds From. CLI: orb song prompt [--idea|--idea-file] [--current F] [--correction P --current F [--with-format]] [-o]; only a SongCmd enum and one match arm in main.rs, logic in ai_prompt::run. Size: 19384 characters, about 4850 tokens (chars/4); sample: scratchpad sample_prompt.txt. Not done: optional evidence of AI answers (no AI access here). Failed first try: the spec rows had no order in serde_json maps (BTreeMap), so the knob order comes from the spec tables.

Review round 1 (SEND BACK, 6 blocking): 1) tests/ai_prompt.rs: every_knob_has_its_own_line_in_its_section requires the line '- key (' in the knob's own section for every knob of the schema, and a_dropped_knob_line_is_caught removes five lines (cutoff, flam, loop.start, delay pan, comp ratio) from a generated prompt and sees exactly that knob reported; 2) long prose moved to crates/orb-cli/src/ai_prompt_text/*.txt (include_str!), the Rust long strings use concat!; a test fails any Rust line over 100 columns; 3) with_format correction uses format_text() with no idea or song place (test); 4) neutralize() on idea, song and problem texts (test with evil markers and fences); 5) tie wording as spec 6.1/task-238; 6) only a closed hi-hat cuts an open one. Non-blocking: size measured 19507 chars (~4876 tokens) in docs; the_written_constants_agree_with_the_schema asserts 16 steps, A1..D8, bars 999, the 13 keys and the drum row names against the schema.

Review round 2 (SEND BACK): the song was run through neutralize() and a fence or marker inside a JSON string came back changed. Now guard_song() leaves the song byte for byte and only neutralizes a line that is exactly a marker; neutralize() stays for the idea and the problem texts; test checks a song with fences and markers in strings survives in default_prompt and correction_prompt; docs section 19 and the module doc line fixed.

Rebased onto main 4137f14 (task-228): merged the two SongCmd enums (Import, Check, Prompt) and the match arms, both modules in lib.rs. Added From<&ai_song::Problem>/From<ai_song::Problem>/From<ai_song::Severity> for the prompt's types; Problem::list_from_json reads either an array or the object of 'orb song check --json' (its problems array). Test import_problems_become_a_correction_prompt: a broken song through ai_song::import_text and through the real 'orb song check --json' gives the same problem list, and the correction prompt contains every path.

Merged by @supervisor on 2026-12-20 after review (round 1 and 2 SEND BACK, round 3 MERGE, round 4 MERGE on the rebase onto task-228). Supervisor checks on 221d51b (on 4137f14): cargo test --no-fail-fast exit 0, 78 programs, 1082 passed, 0 failed, 11 ignored; no changed .rs line over 100 columns; clippy -D warnings clean; nightly fmt clean. Left: the section 19 line of about 110 columns in docs/ai_song_format.md (rewrap with the next spec change).
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Branch worktree-agent-ab97dd25e296d6679, one commit (amended after review round 1). crates/orb-cli/src/ai_prompt.rs (+ ai_prompt_text/*.txt, *.json) builds the default and correction prompts at run time from the compiled-in schema and spec; orb song prompt in main.rs. Tests crates/orb-cli/tests/ai_prompt.rs (14): every knob has its own line in its section and a dropped line is caught, every field in the prompt, example and fragments validate, constants agree with the schema, markers neutralized, format-only correction prompt, 100-column check. Size 19507 chars, about 4880 tokens (docs section 19). cargo test --no-fail-fast exit 0, 77 programs, 1030 passed 0 failed 11 ignored; clippy -D warnings and nightly fmt --check clean. No AI answer evidence. task-228 adds From<its problem> for Problem.
<!-- SECTION:FINAL_SUMMARY:END -->
