---
id: TASK-189
title: 'Master Rack: a vinyl simulator unit (noise and cartridges)'
status: To Do
assignee:
  - '@agent-complex'
created_date: '2026-12-02T00:30:08Z'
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
- [ ] #2 Two renders of the same song with the same unit settings are sample for sample equal (a test)
- [ ] #3 With the unit bypassed, or the rack in bypass, the output equals the output without the unit (a test), and the reference corpus is unchanged (corpus_golden passes)
- [ ] #4 Each cartridge changes the frequency response measurably against the others (a test on a sine sweep or white noise)
- [ ] #5 The unit's settings survive saving and reloading the settings (a test in crates/orb-ui/tests/settings.rs)
- [ ] #6 The unit's plate draws in the Master Rack window in TEXTURE OFF, 1 and 2, with the spinning record
- [ ] #7 docs/master_rack.md describes the unit, its controls and its signal flow
<!-- AC:END -->
