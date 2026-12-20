---
id: TASK-227
title: 'AI song format: the specification and its JSON Schema'
status: Done
assignee:
  - '@agent-complex'
created_date: '2026-12-18T00:18:15Z'
updated_date: '2026-12-20T18:45:25Z'
labels:
  - docs
  - cli
milestone: m-11
dependencies:
  - TASK-226
  - TASK-238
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
- [x] #1 docs/ai_song_format.md specifies every field of an .rbs except the Master Rack, with each knob's range, new-song default and one-line effect
- [x] #2 schema/ai_song.schema.json (2020-12) has ranges, enums and descriptions for every field
- [x] #3 Two example songs under tests/ai_song/ validate against the schema (test)
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. Research: docs/RBS42.txt with the errata of docs/song_load.md section 10; crates/rbs/src/lib.rs (the model, names); the new song of orb-ui (Link::load_new builds a fresh engine: the device constructors' values, docs/song_load.md 4.9; the globals from the engine ctor: tempo 140, loop bar 1 length 1, shuffle 64); docs/ui_spec.md sections 3-9 for the panel names; docs/initial_investigation.md sections 5, 6.4, 7.2 for pattern changes, enable, ties and slides, 909 step values.
2. Write docs/ai_song_format.md: the document shape, globals and info, the four machines (every knob with range, new-song default, one-line effect), patterns (303 step strings, drum rows), mixer and routing, the four effects, positions, arrangement (controllers 0x00/0x01), automation with ramps (exact integer expansion), defaults and missing fields, pattern vs song mode, the original's quirks with addresses from docs, preserve for the byte-exact round trip, what export writes.
3. Write schema/ai_song.schema.json (2020-12): every field with type, range or enum or pattern, default and description.
4. Two examples under tests/ai_song/: acid_loop.orb.json (pattern mode) and arrangement_32_bars.orb.json (song mode, 32 bars, arrangement changes, a cutoff ramp, a machine turned off).
5. Test crates/orb-cli/tests/ai_song_schema.rs with the boon crate (dev-dependency, pure Rust 2020-12 validator, no network or C dependencies): the schema compiles against the 2020-12 metaschema; both examples validate; broken variants fail; every schema property has a description and every integer a minimum and maximum; the schema's knob defaults equal orb-engine's constructor defaults (DEFAULT_PARAMS, DEFAULTS).
6. Review m-11 tasks 228-232 against the design; update descriptions only where the spec changes their scope; Decide tasks for unsettled points.
7. cargo test --no-fail-fast, clippy, nightly fmt check; rebase onto main; AC with evidence; final summary; Done; one commit.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-a7085c1f92a13f1c6 (worktree .claude/worktrees/agent-a7085c1f92a13f1c6), based on main 9b1c00a.

Research (2026-12-19):
- New song = orb-ui File > New: App::fresh -> Link::load_new -> Player::build_new = Engine::new(Tables, Devices::implemented_with(kit)) (crates/orb-player/src/lib.rs:546, crates/orb-ui/src/link.rs:669). So the defaults are the device constructors' (docs/song_load.md 4.9) and the engine globals: Engine::new sets tempo 140000 (frame/mod.rs:1213), Sequencer globals loop_end 768 (1 bar), shuffle 64 (seq.rs:746). The panel follows them (crates/orb-ui/tests/wired.rs:581 "the new song's loop is bar 1, one bar long"). Mixer master 100, channel enabled 1 (MixerParams::default).
- Consequence documented: the 808's five selectors default to 0 = the upper label (LC, MC, HC, CL, MA: congas, claves, maracas; docs/ui_spec.md 6 "Shared slots", initial_investigation 7.3). The test confirms it from the engine.
- Ties: the 303 has no tie flag; a slide skips the note-off and the next note-on does not restart E or jump the pitch (initial_investigation 6.1/6.4, 0x100253A0, 0x10023CD4, 0x10023C74), so a slide into the same pitch is a tie. "tie" is defined as import sugar: copy key/up/down/accent of the previous step and set slide on the previous step; export never writes it.
- Pitch: note 0 + no transpose at tune 64 = pitch index 3072 = 65.4 Hz = C2, so keys are C2..C3 and up/down are the panel's buttons ("D#2 up" in task-226 fits this reading). Pitch names C1..B1, C#3..B3, C4 accepted as shortcuts.
- 909 step bytes: 1 normal (x0.8), 2 high (x2.0), 3 flam, 4 high flam (initial_investigation 7.2, ui_spec 7). Task-226 3A names x . f; the format adds X (2) and F (4) so every byte the panel can make (and 4, which plays) has a character. The 909 ACC x writes 2 (the panel's stored accent).
- Arrangement entries {at, pattern?, on?}: pattern does not imply on, so export is lossless (a pattern change while off exists in files); the import warns about a pattern change nothing switches on. Bar starts only: slot 7 0x10026C40 quantizes controllers 0/1 of the 303/808/909 tracks to a bar, and the step functions latch at bar lines.
- Shipped songs (tools/rbs.py, script in the scratchpad tick0.py): tick-0 events in descending controller order in all nine tracks; at later positions ctrl1/ctrl0 pairs appear in both orders (70 vs 67). Added to docs/song_load.md section 11. Pattern events are all at multiples of 32.
- PCF wave: the schema allows 0..127 (the exe's track range) so that export can write the corpus songs with wave 64/127 (OB-5, OB-6); the description says 0..54.
- Export "Loop as Audio File" renders loop start..end whatever loop on (sub_427988, initial_investigation 3): the spec tells writers to set the loop to the song.
Validator: boon 0.6.1 (dev-dependency of orb-cli): JSON Schema 2020-12 in pure Rust, metaschemas built in (no network), no C dependency, 6 new lock entries (appendlist, boon, borrow-or-share, fluent-uri, ref-cast, ref-cast-impl; the rest already in the lock). jsonschema was not chosen: its default features pull HTTP resolving and aws-lc-rs (C/cmake).
Test crates/orb-cli/tests/ai_song_schema.rs, 4 tests: the schema compiles (boon checks it against the 2020-12 metaschema) and both examples validate; 37 broken documents are refused and 10 allowed forms accepted (34 and 7 in round 0; review round 1 added 3 of each); every property has a description (more than 300 fields) and every integer/number a minimum and maximum; every tick-0 event of a fresh Engine (counts 18, 9, 9, 29, 30, 5, 3, 7, 3) equals the schema default of its field, the 105 automation targets are exactly those controllers minus the machines' on/pattern, and master, channel on, tempo, shuffle, vintage, loop, mode, mod match the engine. Run: cargo test -p orb-cli --test ai_song_schema (4 passed).
m-11 tasks: task-230's description updated to the spec (arrangement entries {at, pattern, on}, sections of docs/ai_song_format.md, the 32-bar example); 228, 229, 231, 232 still fit the spec and are unchanged. No Decide task: every point the spec settles beyond task-226 (909 X/F characters, tie semantics, arrangement entry form, preserve rules) is a notation detail inside the 8 decided options, recorded here for review.

Acceptance evidence (2026-12-20):
- AC1: docs/ai_song_format.md sections 5 (globals, info), 6 (TB-303 knobs and patterns), 7 (TR-808), 8 (TR-909, drum rows), 9 (mixer, routing), 10 (Delay, Dist, PCF, Comp), 11 (arrangement), 12 (automation, exact ramp expansion), 13 (missing fields, patterns, arrangement), 14 (the .rbs mapping), 15 (export, preserve), 16 (quirks). Every knob row gives the controller, range, new-song default and a one-line effect; the defaults are checked against a fresh engine by the test.
- AC2: schema/ai_song.schema.json (2020-12): every_field_has_a_description_and_every_number_a_range passes (more than 300 properties, each with a description; every integer or number with a minimum and maximum; enums for every switch; regex patterns for steps, rows, positions, pattern names); the_defaults_are_the_new_songs passes (113 position-0 controllers, the 105 automation targets).
- AC3: tests/ai_song/acid_loop.orb.json and song_32_bars.orb.json validate (the_schema_is_2020_12_and_the_examples_validate); broken_songs_do_not_validate refuses 37 broken documents and accepts 10 allowed forms.
Final checks: cargo test --no-fail-fast exit 0, 76 test programs ran (76 result lines), 1009 passed, 0 failed, 11 ignored; cargo clippy --all-targets -- -D warnings clean; cargo +nightly fmt --all --check clean. Main is unchanged at 9b1c00a, so no rebase was needed.

Review round 1 (2026-12-20), send back. Fixes:
1. Commit subject is now "docs,cli: ..." (the commit also changes crates/orb-cli).
2. The order of the tick-0 events: docs/song_load.md section 11 and docs/ai_song_format.md section 14 now give the addresses: slot 8 is called at 0x10011985; sub_1001F900 calls sub_10014750 at 0x1001F967; the insert rule is [C] (docs/initial_investigation.md section 5, "Insert"). That slot 8 inserts in ascending controller order is tagged [G]: not read in the disassembly (no IDA database path was given for this task), only inferred from the saved order. The descending order and the 70/67 counts are observations of the 18 shipped songs. Reproduce from the repository root with python3 (the script imports tools/rbs.py):
    import sys, glob
    sys.path.insert(0, 'tools')
    import rbs
    names = ['tb303_1', 'tb303_2', 'tr808', 'tr909']
    order = {}
    for p in glob.glob('tests/songs/shipped/*.rbs'):
        s = rbs.Song.parse(open(p, 'rb').read())
        for k, t in s.tracks.items():
            print(p, k, [e.ctrl for e in t.events if e.pos == 0])  # descending in every track
        for k in names:
            ev = s.tracks[k].events
            for a, b in zip(ev, ev[1:]):
                if a.pos == b.pos and a.pos > 0 and {a.ctrl, b.ctrl} == {0, 1}:
                    order[(a.ctrl, b.ctrl)] = order.get((a.ctrl, b.ctrl), 0) + 1
    print(order)  # {(1, 0): 70, (0, 1): 67}
3. Schema step pattern tightened: a pitch shortcut (C1..B1, C#3..B3, C4) takes only acc and slide, so "G1 up", "D#3 down" and "- C4 up" are refused (new negative tests); "G1 acc slide", "C3 up down" and "- slide" are accepted (new positive tests). A repeated word ("C2 acc acc") cannot be refused by a regex without lookahead short of listing every word order, so it stays an import error. docs/ai_song_format.md section 17 now lists "What only the import checks". task-228's description and a new AC carry those checks.
4. Pattern length: the schema no longer claims "default": 16 (the default depends on steps or rows); each length description and the spec's tables say "as many as steps holds (the length of the rows); 16 when there is none".
5. PCF wave above 54 is now a warning in section 17 (OB-5, OB-6) and in task-228's warnings.
6. Ramps on export: one rule in section 15 (points; a run is folded into a ramp only when its expansion gives exactly the same events; task-229 writes the points, task-230 adds the folding). task-229's description is aligned; task-230's already said the same.
7. Section 5 table: a row for GLOB's mod ftp and www strings (GLOB[80], GLOB[281]; not in the format, written empty, kept only by preserve).
8. The section 7 heading now reads "In a new song the five switches play the congas, the claves and the maracas".
User decisions (2026-12-20): the 909's X/F characters ("Sí, X y F") and the 303's tie meaning ("Sí, así") are recorded in the Decide task task-238 (Done); task-227 depends on it; the spec's intro cites it.
Task descriptions changed in this round: task-228 (the import-only checks and the PCF wave warning in What to do, plus a new AC), task-229 (the export ramp rule and preserve per section 15).

Round 1 checks: cargo test --no-fail-fast exit 0, 76 test programs ran, 1009 passed, 0 failed, 11 ignored; cargo clippy --all-targets -- -D warnings clean; cargo +nightly fmt --all --check clean; ai_song_schema 4 passed (now 37 bad and 10 good documents).

Review round 2 (2026-12-20), merge with small fixes: rebased onto main 17ad7cd; the counts in the notes now agree with the test (37 broken, 10 allowed); TASK-226 restored as a dependency beside TASK-238; task-238 labeled decision,docs; quantization/quantizes spelled the American way in docs/ai_song_format.md section 11, docs/song_load.md (two places) and these notes; the duplicated "In a new song" in docs/ai_song_format.md section 7 removed; docs/song_load.md section 11 lists the full 18-value mixer order. Checks after the rebase: cargo test --no-fail-fast exit 0, 76 test programs ran, 1016 passed, 0 failed, 11 ignored (main gained 7 tests with task-208); clippy -D warnings clean; nightly fmt check clean.

Merged by @supervisor on 2026-12-20 after review (round 1 SEND BACK, round 2 MERGE by a fresh reviewer because the round-1 reviewer session could not report; non-blocking nits a-f fixed in the same amend). Supervisor checks on 14a578b (on 17ad7cd): cargo test --no-fail-fast exit 0, 76 programs, 1016 passed, 0 failed, 11 ignored; clippy -D warnings clean; nightly fmt clean. No engine change, so no corpus run.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
The AI song format v1 is specified and ready for task-228 to task-232. Files: docs/ai_song_format.md has the full spec for developers and AIs; every knob has its controller, range, new-song default and a one-line effect. schema/ai_song.schema.json is the JSON Schema 2020-12 with ranges, enums, patterns, defaults and descriptions, and 105 automation targets. tests/ai_song/ has a pattern-mode acid loop and a 32-bar song-mode song with arrangement changes, a cutoff ramp, a PCF routing change and a machine switched off. crates/orb-cli/tests/ai_song_schema.rs has 4 tests that use the boon validator (a dev-dependency: pure Rust, offline, no C). docs/song_load.md section 11 now records the order of the tick-0 events in the original's saves. The spec follows the task-226 decisions. It adds these notation details: 909 X (high) and F (high flam), tie as import sugar, arrangement entries {at, pattern, on}, and the preserve overlay rules. task-230's description now points to the spec. Testing: cargo test 1009 passed and 0 failed in 76 programs; clippy and nightly fmt are clean. Branch worktree-agent-a7085c1f92a13f1c6, one commit.
<!-- SECTION:FINAL_SUMMARY:END -->
