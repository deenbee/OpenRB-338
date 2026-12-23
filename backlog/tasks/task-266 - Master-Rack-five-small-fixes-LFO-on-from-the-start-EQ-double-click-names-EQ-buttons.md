---
id: TASK-266
title: >-
  Master Rack: five small fixes (LFO on from the start, EQ double click, names,
  EQ buttons)
status: Done
assignee:
  - '@agent-worker'
created_date: '2026-12-23T01:11:54Z'
updated_date: '2026-12-24T02:04:51Z'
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
- [x] #1 The starting rack, the presets and an added ORB-LFO2000 have both LFOs on; old files load as before; without cables the output is bit-equal to today's; a song that never used the rack writes no .rbr (tests)
- [x] #2 A double click on FREQ or Q of each band sets that band's default (test)
- [x] #3 The knob and jack names of the compressor agree, and SATURATION and COMPRESSOR read the same in the column, on the front and on the back
- [x] #4 The WORKS ON row clears the values above it at 0.75x, 1x and 1.5x (test); a screenshot at 0.75x is given for the user
- [x] #5 docs/rack/README.md, its test and docs/master_rack.md follow the changes
- [x] #6 With ACTIVE off (SUB CLEAN on or off) or the rack in bypass, ORB-EQ1's fan is still and its BYPASS light is lit; the sound does not change (test)
- [x] #7 Each plate's default_height equals its drawn front's height (test)
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. rack_file::default_rack and factory presets: LFOs on (engine default); files without an lfo table still load off.
2. EQ FREQ/Q double click: default from MasterRackSettings::default().eq.bands[i]; a double click stores the default exactly.
3. Compressor knob SC FREQ; titles 'SATURATION  (TAPE / TRANSFORMER)', 'COMPRESSOR  (VCA BUS)' on front and back (screw_head follows). Registry keys untouched.
4. ORB-EQ1: room above WORKS ON; measure at 0.75x/1x/1.5x.
5. ORB-EQ1 fan and BYPASS light follow ACTIVE and POWER only (drawing only).
6. Plate::default_height equals the drawn fronts, with a test.
7. Docs: rack README, docs_page_test, master_rack.md.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Also in this task (supervisor, 2026-12-22): Plate::default_height (plate.rs) is wrong for some plates, so a rack that starts on its back (--rack-back) draws ORB-EQ1 about 260 pt high instead of the 382 pt of its front, until the front is drawn once. Correct the estimates to the real heights, with a test that compares each kind's default_height with its drawn front.

Also in this task. The user, 2026-12-22: "otro detalle, si el EQ esta en bypass inactive el ventilador no rota" (with the EQ in bypass / not ACTIVE, the fan does not turn). Today back.rs, bypassed(), counts ORB-EQ1 as on while SUB CLEAN is on, and SUB CLEAN is on by default, so the fan keeps turning with ACTIVE off. Make the fan and the BYPASS light of ORB-EQ1 follow ACTIVE (and the rack's POWER) alone. Only the drawing changes: SUB CLEAN keeps its own switch and still filters with ACTIVE off.

Branch: worktree-agent-a04329208184fed13 (base c72686ca, task-265).

Research and results:
- LFO: rack_file::default_rack and factory_presets() now take the engine's defaults (both LFOs on); read_bank still sets lfo_off for a file without an lfo table, so old files load as before. ui.toml holds nothing of the rack (task-215), so no setting changes meaning. A song saved by the previous version with an untouched rack has no .rbr and loads the new default rack. menu::save_rack_beside is the only comparison with default_rack (there is no 'rack modified' flag): an untouched rack still writes no .rbr. One visible difference: a .rbr that holds the old default (LFOs off) keeps them off when loaded, so it now differs from the default rack, and Save As under a new name writes a .rbr for it (before: none, when in bypass).
- A copy's bank without its own ORB-LFO2000 has no lfo table and reads back off (as before); no module shows it.
- Double click: a knob now stores Spec::default itself instead of value_at(to_t(default)), so log-scale knobs reset bit-exactly; EQ FREQ/Q take MasterRackSettings::default().eq.bands[i].
- WORKS ON: the knobs' value text hangs about 3 points below the 88-point cell, and the choice buttons overlapped it by 2 points. 8 points added above the row: 6 points clear at 0.75x, 1x and 1.5x; the EQ plate stays 388 (the graph column is the taller one).
- Heights (with the gap) found by the new test, old estimate to drawn: Header 120->103, Meters 130->154, EQ 260->388, Vinyl 230->191, Bitcrush 200->238, Rotary 220->244, Saturation and Compressor 160->158, ClassComp 170->160, Limiter 170->178, Mixer 150->148.
- Titles: plate::SATURATION_TITLE and COMPRESSOR_TITLE serve front and back; PHILLIPS_UNITS says COMPRESSOR (was VCA BUS), so the screws are unchanged. Registry keys and .rbr names untouched.
- Pictures (release build, ORB_UI_CONFIG scratch ui.toml, scratch songs and .rbr; hash of the user's ui.toml equal before and after): scratchpad shot/eq_075.png and shot/names.png; docs/rack/eq.webp and compressors.webp remade. The back at 0.75x with a SATURATION #2 was looked at: the long names fit.
- Base c72686ca (task-265 is not on main yet; its MASTER IN slider is left alone).

Review round 1 (send back): docs/master_rack.md gave a wrong previous name (sentence dropped); docs/modular_rack.md still said both LFOs start off (fixed); the compressor's switch row overlapped the values above by 2 points. Fixed with UNDER_KNOBS_GAP (8 points, 6 clear, as WORKS ON). A probe over every front found the same overlap on ORB-ClassComp (SOFT KNEE under THRESHOLD, ADAPT under RELEASE), fixed too; no other front has it. Test: the_switches_under_knobs_are_clear_of_their_values (0.75x, 1x, 1.5x). Plates grew: Compressor 158->162, ClassComp 160->162 (default_height follows). compressors.webp and shot/names.png remade.

Supervisor, merge 2026-12-23: reviewer verdict MERGE. Supervisor's checks on 4c73fec: orb-ui 516 passed, 0 failed, 5 ignored (24 programs); clippy and nightly fmt clean. Rebased after that on backlog-only commits.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
All seven fixes are in: ORB-LFO2000 on in the starting rack and presets; a double click on a band's FREQ or Q sets that band's default; SC FREQ on the compressor knob; SATURATION  (TAPE / TRANSFORMER) and COMPRESSOR  (VCA BUS) on front and back; room above the EQ's WORKS ON row and, after review, above the switches of COMPRESSOR and ORB-ClassComp (those plates grew 4 and 2 points); ORB-EQ1's fan and BYPASS light follow ACTIVE and POWER only; Plate::default_height equals the drawn fronts. Branch worktree-agent-a04329208184fed13, one commit on c72686ca (task-265).

Evidence per criterion (tests in crates/orb-ui/src/masterrack/column/tests.rs unless said):
1. the_lfos_are_on_from_the_start_and_change_nothing_without_a_cable (presets bit-equal with LFOs on and off; files with and without lfo table); rack_file the_app_starts_with_the_default_rack...; menu a_song_saved_in_bypass_reopens_in_bypass_with_its_rack (no .rbr for an unused rack).
2. a_double_click_sets_the_bands_own_frequency_and_q (six bands).
3. docs_page_test (knob name printed by a front), the screw and column title tests, pictures names.png and the back.
4. the_works_on_row_is_clear_of_the_values_above_it (6 points at 0.75x, 1x, 1.5x); screenshot eq_075.png.
5. docs/rack/README.md, its test, docs/master_rack.md, docs/modular_rack.md, two pictures remade.
6. the_eqs_fan_and_light_follow_active_and_power_alone.
7. every_default_height_is_the_drawn_fronts.

cargo test -p orb-ui: all pass (lib 309, 3 ignored, plus the other targets); cargo clippy --all-targets -D warnings and nightly fmt --check clean. No engine change. Not run: the other crates' tests.
<!-- SECTION:FINAL_SUMMARY:END -->
