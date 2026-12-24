---
id: TASK-268
title: 'Master Rack: a PAD button on MASTER IN, -10 dB'
status: Done
assignee:
  - '@agent-worker'
created_date: '2026-12-23T23:19:37Z'
updated_date: '2026-12-24T18:11:15Z'
labels:
  - engine
  - ui
milestone: m-9
dependencies:
  - TASK-265
  - TASK-266
references:
  - crates/orb-engine/src/master_rack/params.rs
  - crates/orb-ui/src/masterrack/plate.rs
  - crates/orb-ui/src/rack_file.rs
  - docs/rack/README.md
priority: medium
type: feature
ordinal: 275000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The user, 2026-12-23, on MASTER IN: "quizas colocar a la derecha un boton de proteccion que al activarlo reduce -10 db" (perhaps a protection button at the right that takes 10 dB off when it is on).

A switch PAD on MASTER IN's front, at the right end of its row, with a light, in the style of the ACTIVE switches: PAD -10 dB. On, the signal that enters the rack is 10 dB lower, on top of TRIM (task-265: -24 to +3 dB); off, nothing changes. Off by default. As on the microphone inputs of mixing desks.

Engine: a new control of the unit input (key pad), beside input_trim_db, applied where TRIM is, so MIX OUT is lower and the 808 and 909 key outputs are not, as with TRIM. Switching it while a song plays makes no click: the same smoothing as TRIM. As every control of a module it gets a CV input on the back (a switch: it flips while the signal is strong enough), in MASTER IN's audio row beside TRIM's.

Files: the .rbr gets the key; a file without it has PAD off and sounds as before; an older program ignores it.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 PAD on lowers MIX OUT by exactly 10 dB at any TRIM and leaves the key outputs; off is bit-equal to before; switching while playing does not click (engine tests); corpus_golden and no_alloc pass
- [x] #2 The switch is at the right of MASTER IN's row, with its light, at every skin and zoom; the plate stays 78 pt; a click reaches the player (tests)
- [x] #3 PAD has a CV jack and trim in the back's audio row, clear of the rest (test); .rbr round trip, and files without the key load with PAD off (tests)
- [x] #4 docs/rack/README.md (its test passes), docs/master_rack.md; 1x pictures of front and back are shown to the user before the merge
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. Engine: field input_pad, key input.pad (label PAD, Unit::Input, one instance) at the end of the registry table and FROZEN_KEYS; MasterInModule takes 10 dB off the TRIM's smoothing target; equivalence leaves the control out as it does the mixer's.
2. Tests: -10 dB at several TRIMs, key outputs, clicks (moving.rs).
3. UI: led_switch PAD -10 dB at the right end of MASTER IN's row; on the back a second cell (jack and trim) beside TRIM's in the audio row, one CV INPUT recess; .rbr key input_pad.
4. Docs (rack/README.md, master_rack.md, modular_rack.md), 1x pictures, full checks.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-ad2e5cf7fb500417a (base 4c73fec, task-266, on 49f46db task-265 and 5605371 task-269).

Engine: MasterInModule makes one gain of TRIM and PAD (10^((trim - 10) / 20), 10^(trim / 20) off) and smooths it as TRIM alone was; off is the same expression as before. New field input_pad, key input.pad (switch, one instance) last in the registry and FROZEN_KEYS (139 keys, 550 with instances). The equivalence test leaves the control out, as the mixer's, so its scenarios are the same.
Clicks (moving.rs the_pad_does_not_click; largest second difference, still / PAD by hand / PAD by an LFO cable / TRIM jumping 0 and -10 dB): 110 Hz tone 0.000074 / 0.000530 / 0.000538 / 0.000530; bass-heavy mix 0.000476 / 0.001076 / 0.000637 / 0.001076. PAD is exactly as TRIM: the corner of the 10 ms glide; an unsmoothed switch would step by about 0.2 on the tone.
UI: led_switch PAD -10 dB with a tooltip at the right end of MASTER IN's row. Back: TRIM and PAD side by side (48 pt each) in one recess under CV INPUT, left of AUDIO IN; TRIM's jack moved 48 pt left for it. .rbr: top-level input_pad, always written; a file without it has PAD off; the version number is unchanged.
Counts updated: CV inputs of MASTER IN 1 to 2; single-instance controls 1 to 2; rear trim knobs drawn 130 to 131 (the parts_are_rasterized test, 260 to 262 sides); the recess 48 to 96 pt wide.
Pictures (1x, desk skin, headless --screenshot with a scratch ORB_UI_CONFIG, PAD on in both, the back flipped after the front had been drawn, through a temporary edit of App::screenshot that is not committed): pad_front.png and pad_back.png in the session scratchpad's shot folder. %APPDATA%/OpenRB-338 has the same files and times after.
Runs (final code, on 4c73fec, whose code is main 14ff6e9's): cargo test -p orb-ui 520 passed, 0 failed, 5 ignored; cargo test --release -p orb-engine 371 passed, 0 failed, 3 ignored (corpus_golden 4); orb-player no_alloc 3 and reserved 1 passed; clippy --all-targets -D warnings and nightly-2026-10-18 fmt --check clean. ORB_CD_ISO was not set, so what needs the CD image skipped.

Supervisor: reviewer verdict MERGE on 11b6faa. The comment's wrap in master_in_test.rs is fixed; the commit's base is main 14ff6e9 (4c73fec in the notes above is the same work before its rebase).

Supervisor's checks with task-259 on top (ec27265): 1182 passed, 0 failed, 13 ignored (80 programs); corpus_golden 4 and no_alloc 3 in release; clippy and nightly fmt clean. The pictures were given to the user in the session, 2026-12-23.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
MASTER IN has a PAD switch, -10 dB, off by default, at the right end of its row with a light. On, MIX OUT and the IN meter are exactly 10 dB lower on top of TRIM, the 808 and 909 key outputs are not; it glides with TRIM's 10 ms smoothing (no click); off is bit-equal to before. Its CV jack and trim are beside TRIM's in the back's audio row. The .rbr has input_pad (absent: off). Docs: docs/rack/README.md, docs/master_rack.md, docs/modular_rack.md. Pictures pad_front.png and pad_back.png for the user before the merge. Tests: orb-ui 520, orb-engine 371 (release), no_alloc 3, reserved 1, none failed; clippy and fmt clean. Branch worktree-agent-ad2e5cf7fb500417a, one commit.
<!-- SECTION:FINAL_SUMMARY:END -->
