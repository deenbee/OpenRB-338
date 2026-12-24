---
id: TASK-189
title: 'Master Rack: a vinyl simulator unit (noise and cartridges)'
status: Done
assignee:
  - '@agent-complex'
created_date: '2026-12-02T00:30:08Z'
updated_date: '2026-12-24T19:25:35Z'
labels:
  - engine
  - ui
milestone: m-5
dependencies:
  - TASK-188
references:
  - docs/master_rack.md
  - crates/orb-ui/src/masterrack.rs
  - crates/orb-ui/src/settings.rs
priority: medium
type: feature
ordinal: 205000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why

The user wants a new Master Rack unit that adds the sound of a vinyl record (crackle, hiss, rumble, a choice of cartridges, wow and flutter). It is inspired by vinyl/lo-fi rack effects but is our own design: no copy of another product's panel, names or art. The controls of the first version are fixed by task-188 (Decide); implement exactly the list in its final summary.

## Context

- The Master Rack is the post-master processing: engine `orb_engine::master_rack`, UI `crates/orb-ui/src/masterrack.rs` (units drawn on plates after the TEXTURE switch, knobs through `knob()`), settings in `crates/orb-ui/src/settings.rs`, documented in docs/master_rack.md.
- With the rack in bypass the classic ReBirth sound must stay untouched, and the reference corpus must not change.
- The rack is not part of the original's sound, so the bit-exact rules for the engine's ReBirth path do not bind the unit's DSP, but it computes in f64 like the rest of the rack.
- The noise must be deterministic: a generator with a fixed seed (or the seed task-188 chooses), reset at the start of a render, so two renders of the same song with the same settings are equal.

## Scope

- The DSP unit in `orb_engine::master_rack`: the noise sources, the cartridges (EQ curve, light saturation, noise color), wow and flutter, Wear, Mix and bypass, as chosen in task-188.
- Its settings saved and loaded with the other rack settings.
- The unit's plate in the Master Rack window, with the rack's knob, switch and LED widgets and the spinning-record indicator.
- docs/master_rack.md: the unit, its controls and its signal flow.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 The unit has exactly the controls listed in task-188's final summary, each working in the real-time player and in orb render
- [x] #2 Two renders of the same song with the same unit settings are sample for sample equal (a test)
- [x] #3 With the unit bypassed, or the rack in bypass, the output equals the output without the unit (a test), and the reference corpus is unchanged (corpus_golden passes)
- [x] #4 Each cartridge changes the frequency response measurably against the others (a test on a sine sweep or white noise)
- [x] #5 The unit's settings survive saving and reloading the settings (a test in crates/orb-ui/tests/settings.rs)
- [x] #6 The unit's plate draws in the Master Rack window in TEXTURE OFF, 1 and 2, with the spinning record
- [x] #7 docs/master_rack.md describes the unit, its controls and its signal flow
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Closed by the supervisor on 2026-12-24 with the user's OK: the unit (ORB-Vinyl) had been in the rack for weeks and the task was left open by mistake. Evidence, all in the full run of 2026-12-24 (1196 passed, corpus_golden 4 passed), in crates/orb-engine/src/master_rack/tests.rs unless said: two_vinyl_renders_are_equal; a_rack_with_the_vinyl_unit_off_is_unchanged; each_cartridge_has_its_own_response; the_vinyl_unit_delays_the_signal_by_its_latency. Criterion 5: the rack is no longer kept in the settings but in the .rbr beside the song, so the test is the_vinyl_presets_are_in_range_named_once_and_survive_a_rbr (crates/orb-ui/src/masterrack.rs), not one in tests/settings.rs. Criterion 6: seen in the pictures docs/rack/stereo-vinyl.webp and assets/readme; the TEXTURE switch is now SKIN. Criterion 7: docs/master_rack.md, item 5 of the signal flow, and docs/rack/README.md.

Correction, same day: criterion 1 holds for the player and for the app's Export (crates/orb-ui/src/menu.rs), but not for the orb command, which does not know the Master Rack at all, for any unit. That is task-257 (orb render and orb play with the rack), so criterion 1 stays unchecked here and this task is closed with that part moved there.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
ORB-Vinyl is in the Master Rack with the controls of task-188, its tests, presets and documentation; it works in the player and in the app's Export. Not in orb render, which has no Master Rack yet: task-257. No code changed here; the task only records work that was already in.
<!-- SECTION:FINAL_SUMMARY:END -->
