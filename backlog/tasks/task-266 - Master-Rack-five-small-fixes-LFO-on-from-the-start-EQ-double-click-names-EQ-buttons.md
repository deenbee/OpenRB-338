---
id: TASK-266
title: >-
  Master Rack: five small fixes (LFO on from the start, EQ double click, names,
  EQ buttons)
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-23T01:11:54Z'
updated_date: '2026-12-23T02:18:31Z'
labels:
  - ui
milestone: m-9
dependencies:
  - TASK-264
  - TASK-265
references:
  - crates/orb-ui/src/masterrack.rs
  - crates/orb-ui/src/rack_file.rs
  - crates/orb-ui/src/masterrack/plate.rs
  - docs/rack/README.md
  - docs/master_rack.md
priority: medium
type: enhancement
ordinal: 273000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The user approved these five on 2026-12-22 ("Sí, anotala"). They were found while writing docs/rack/README.md (task-264) and looking at the README's pictures.

1. ORB-LFO2000 on from the start. The user: "el lfo puede empezar encendido cuando se agrega porque sus cables no estan conectados hasta que el usuario los conecte" (it can start on, because its cables are not connected until the user connects them). A newly added one already is on. The one in the starting rack (rack_file.rs, default_rack) and in the factory presets (masterrack.rs, lfo_off, task-195) starts off: make both LFOs on there too. A .rbr or settings file keeps what it says, and one without an lfo table keeps loading with them off. With no CV cable the sound must not change, bit for bit. A song that never used the rack still writes no .rbr.
2. EQ bands: a double click on FREQ or Q resets to that band's own default (80 Hz, 250 Hz, 900 Hz, 3 kHz, 6.5 kHz, 11 kHz; Q 0.71 on the shelves, 1 on the bells), not to 1 kHz and 1 (masterrack.rs, near line 1588).
3. VCA compressor: the knob printed SC HPF has the jack label SC FREQ, and the jack SC HPF is the switch SIDECHAIN HPF. Print SC FREQ on the knob, so front and back agree. Registry keys do not change.
4. The same names in the module column and on the plates: SATURATION and COMPRESSOR, with the long name in brackets on the front as F38-BCSH does: "SATURATION  (TAPE / TRANSFORMER)", "COMPRESSOR  (VCA BUS)"; the back's print too.
5. ORB-EQ1: at zoom 0.75x the WORKS ON row (STEREO / MID / SIDE) touches the values of GAIN, FREQ and Q above it. Give it room at every zoom, without a taller plate if possible.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 The starting rack, the presets and an added ORB-LFO2000 have both LFOs on; old files load as before; without cables the output is bit-equal to today's; a song that never used the rack writes no .rbr (tests)
- [ ] #2 A double click on FREQ or Q of each band sets that band's default (test)
- [ ] #3 The knob and jack names of the compressor agree, and SATURATION and COMPRESSOR read the same in the column, on the front and on the back
- [ ] #4 The WORKS ON row clears the values above it at 0.75x, 1x and 1.5x (test); a screenshot at 0.75x is given for the user
- [ ] #5 docs/rack/README.md, its test and docs/master_rack.md follow the changes
- [ ] #6 With ACTIVE off (SUB CLEAN on or off) or the rack in bypass, ORB-EQ1's fan is still and its BYPASS light is lit; the sound does not change (test)
- [ ] #7 Each plate's default_height equals its drawn front's height (test)
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Also in this task (supervisor, 2026-12-22): Plate::default_height (plate.rs) is wrong for some plates, so a rack that starts on its back (--rack-back) draws ORB-EQ1 about 260 pt high instead of the 382 pt of its front, until the front is drawn once. Correct the estimates to the real heights, with a test that compares each kind's default_height with its drawn front.

Also in this task. The user, 2026-12-22: "otro detalle, si el EQ esta en bypass inactive el ventilador no rota" (with the EQ in bypass / not ACTIVE, the fan does not turn). Today back.rs, bypassed(), counts ORB-EQ1 as on while SUB CLEAN is on, and SUB CLEAN is on by default, so the fan keeps turning with ACTIVE off. Make the fan and the BYPASS light of ORB-EQ1 follow ACTIVE (and the rack's POWER) alone. Only the drawing changes: SUB CLEAN keeps its own switch and still filters with ACTIVE off.
<!-- SECTION:NOTES:END -->
