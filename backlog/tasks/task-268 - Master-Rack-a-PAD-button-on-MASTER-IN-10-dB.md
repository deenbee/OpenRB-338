---
id: TASK-268
title: 'Master Rack: a PAD button on MASTER IN, -10 dB'
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-23T23:19:37Z'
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
- [ ] #1 PAD on lowers MIX OUT by exactly 10 dB at any TRIM and leaves the key outputs; off is bit-equal to before; switching while playing does not click (engine tests); corpus_golden and no_alloc pass
- [ ] #2 The switch is at the right of MASTER IN's row, with its light, at every skin and zoom; the plate stays 78 pt; a click reaches the player (tests)
- [ ] #3 PAD has a CV jack and trim in the back's audio row, clear of the rest (test); .rbr round trip, and files without the key load with PAD off (tests)
- [ ] #4 docs/rack/README.md (its test passes), docs/master_rack.md; 1x pictures of front and back are shown to the user before the merge
<!-- AC:END -->
