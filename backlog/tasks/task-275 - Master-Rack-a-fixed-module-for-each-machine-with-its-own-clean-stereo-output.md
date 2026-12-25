---
id: TASK-275
title: 'Master Rack: a fixed module for each machine with its own clean stereo output'
status: Done
assignee:
  - '@agent-complex'
created_date: '2026-12-24T23:22:10Z'
updated_date: '2026-12-25T15:10:33Z'
labels:
  - engine
  - player
  - ui
milestone: m-9
dependencies: []
references:
  - crates/orb-engine/src/frame/mod.rs
  - crates/orb-engine/src/master_rack.rs
  - crates/orb-engine/src/master_rack/patch.rs
  - docs/modular_rack.md
  - docs/initial_investigation.md
priority: medium
type: feature
ordinal: 281000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The user, 2026-12-24, first asked for individual outputs of the machines in the rack, since it has a MIXER, and then settled the idea: "la idea es tener un modulo fijo por cada maquina en su orden, colocar esos modulos arriba del rack despues del master input, luego sacar salidas stereo de audio por cada modulo, sin delay ni ningun efecto, los efectos solo pasan al master si el usuario no uso salidas por maquinas, es decir se puede usar salidas limpias por maquinas sin nececidad de usar el master, colocar los mixers que ya tenemos o modulos por cada una". Noted, to be started when the user says so.

What the user wants:
- One fixed module for each machine, in ReBirth's order, right under MASTER IN: 303 A, 303 B, 808, 909. Fixed like MASTER IN: not in the MODULES column, not movable, not removable, not counted among the 24 modules or the copies.
- Each has a stereo audio output of the machine alone, clean: before ReBirth's distortion, PCF and compressor, and without the delay.
- ReBirth's effects belong to the master path. A machine whose output is not cabled goes to the mix with its effects, as today. A machine whose output is cabled leaves the mix (and with it its inserts and its delay send) and is heard only where its cable goes, as a normalled jack on a real mixer. So a user can cable the machines and not use the master mix at all.
- The outputs go to the MIXER modules the rack already has, whose four inputs suit the four machines, or through any modules first.

Why it is feasible: the frame (docs/initial_investigation.md, section 4, 0x10013444) renders each machine into its own mono bus before the inserts. The original has an output entry for each channel too (2, 3, 4 and 11 of its output array), always null in the app; look at what the original does with a channel whose entry is not null, since that is Propellerhead's own version of this idea, and follow it where it fits.

Rules to keep:
- Nothing cabled, or POWER in bypass: the engine's output is the original's, bit for bit (corpus_golden). Bypass brings back the whole classic mix, also with cables in the machine modules.
- MIX OUT, 808 KEY OUT and 909 KEY OUT stay, with their keys, so saved racks sound the same. The key outputs are after the inserts and keep feeding ORB-ClassComp's sidechain, also when the machine is out of the mix: check that the inserts still run for the key then, or say what the key is.
- Cabling and uncabling a machine while it plays, and POWER, fade without a click and without a moment in which the machine is heard twice or not at all.
- No latency between the machines and the mix; the rack's compensation covers the modules after them.
- The four outputs are live, in the app's Export and in orb-ui's offline path; a cost only for what is cabled; no allocation on the audio thread.

To settle with the user before building:
1. The machines are mono in ReBirth, and the panorama is made in its mixer. So a clean output carries the same on L and R. Do the panel's level, pan and mute act on the output? Recommendation: yes for mute, level and pan, since they are not effects, the panel stays alive and L and R then differ; the alternative is the raw machine, with level and pan only in the MIXER.
2. Per machine (only the cabled one leaves the mix, recommended) or all together (one cable and the four leave the mix).
3. What the modules show on the front: a low plate like MASTER IN with the machine's name, a level meter and a light that says MASTER or DIRECT; and whether they can be folded away, since four more plates push the rack down. A single plate with four rows is the compact alternative.
4. A ready made preset with the four machines into a MIXER.

docs/third_party_modules.md must know the four fixed modules. draft-003 (harmonizer) needs the 303 outputs. Exporting each machine to its own file could follow; not part of this task.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Four fixed modules, 303 A, 303 B, 808 and 909, stand under MASTER IN in every rack, new and old, and cannot be moved, removed or copied (tests)
- [x] #2 Each output is its machine alone, equal to the engine's bus before the inserts with the level, pan and mute the user chose for it, live and in Export (tests over the corpus songs)
- [x] #3 A cabled machine is out of the mix, its inserts and its delay send too; uncabled it is back; with all four cabled MIX OUT is silent (tests)
- [x] #4 With nothing cabled, and in bypass with everything cabled, the sound is the original's bit for bit; older .rbr files and the factory presets sound the same; corpus_golden and no_alloc pass
- [x] #5 Cabling, uncabling and POWER while playing make no click by the measure of moving.rs
- [x] #6 The cost is measured with none and with four machines cabled
- [x] #7 docs/modular_rack.md, docs/master_rack.md and docs/rack/README.md describe the modules, with the example of the four machines into a MIXER; pictures of the front and back are given to the user before the merge
- [x] #8 The four modules come uncabled in the default rack, after File > New, in older racks and in the present factory presets, and inserting, moving or removing a module never cables them by itself (tests)
- [x] #9 Each machine plate has a horizontal level fader and a pan knob that are the panel's of that machine: moving either place moves the other, on MASTER and DIRECT, with POWER on and in bypass, and nothing new goes in the .rbr (tests)
- [x] #10 The song's automation moves the plate's fader and knob as the panel's, and a move on the plate sends and records what the same move on the panel does (tests)
- [x] #11 Each machine plate is drawn in the style of its machine's section of OpenRB's default panel, whatever the rack's TEXTURE says, with the same size and layout on the four, readable at every zoom (tests; pictures machines_front.png and machines_skins.png)
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. Engine (frame/direct.rs): a 10 ms fade per channel moves its bus out of the send and the mix and onto a clean stereo tap (bus before the inserts x the panel's level/pan ramps x the master level). At rest on the mix the original's code runs untouched. The inserts keep running for the KEY outputs, the meters and the return.
2. Rack: ModuleKind::Machine, fixed, instances 0..3, one output, no step in the plan (a source like silence), so nothing changes in a plan without its cables. No TRIM/PAD. A swap that takes a machine's cable waits until the engine closed it; one that gives it a cable opens it after the swap. A change of machine cables only needs no duck. POWER ducks.
3. Player and Export ask the rack which machines are direct (RackPatch::machines while active) and hand the taps over; a cost only for what is cabled.
4. UI: Plate::Machine(0..3) under MASTER IN, front and back; names in the .rbr; level fader and pan knob are the panel's own controls through App's event path; own drawing file with the panel's parts.
5. Tests, cost, docs (EN page, ES design docs, investigation), pictures.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
The user, 2026-12-24: "por defecto esos modulos vienen desconectados los cables". The four modules come with no cable, in the default rack, File > New, older racks and the factory presets, so everything goes through the master as today until the user plugs one. The auto-routing of task-259 never plugs their outputs by itself. If a ready made preset with a MIXER is wanted (question 4), it is one the user chooses.

Decided by the user on 2026-12-24 (questions 1 to 3 of the description, each the recommendation): 1. the panel's level, pan and mute act on the clean output; 2. only the cabled machine leaves the mix; 3. four low plates, one per machine, like MASTER IN, with the name, a level meter and a light that says MASTER or DIRECT. Question 4 (a preset with the four into a MIXER) stays open: do not build it. The user also asked for this task to be done before the module kit (m-10): "antes de empezar el kit creo que es recomendable empezar ese diseño". Started 2026-12-24.

Branch: worktree-agent-a2149f6cc22fa88c1 (on integ-rack, 8ee243a). No IDA database through the idalib MCP tools in this session.

Added by the user, 2026-12-24: "otra cosa, ya que me decias que el nivel y el pan se usan en la salida, podrias colocar la repeticion del fader horizontal y el pan en modo knob integrarlos en los mismos modulos, si usa automatizacion rbs original esos knobs siguen su curso original". The two controls are ReBirth's own level fader and pan knob of the machine, shown a second time: no new rack parameter, nothing in the .rbr, no CV jack.

Second addition by the user, 2026-12-24: "otro detalle si podes diseñar esos modulos con skin y diseño independientes mejor", and then "con su estilo original de cada modulo": each plate looks like a piece of its machine's own section of OpenRB's default panel (face, grain, knob, lettering, colors), whatever the rack's SKIN button says; no logos or brand names.

Engine evidence. crates/orb-engine/src/frame/direct.rs: one fade a channel (DIRECT_FADE 448 samples, smoothstep) shares each sample between the mix and the machine's output; at rest on the mix the original's code runs. The rack says before each call which machines it wants out (MasterRack::direct), the engine says which it wrote; a swap that takes a machine's cable waits until the machine is back in the mix. Inserts of a machine that is out go on running (KEY outputs, panel meters, no stale burst on the return); its delay tail rings out. ReBirth's master level acts on the outputs, its master compressor and MASTER IN's TRIM and PAD do not.
Original: no IDA database was available. docs/initial_investigation.md section 4 already had the output entries 2, 3, 4, 11 (cmp eax, ebp; jnz at 0x100136B1), always null in the app; what runs after the taken jump is marked [G], not read.

Numbers. Click (largest second difference, steady tones): still 0.00009; POWER off 0.00011, POWER on 0.00020, POWER with nothing cabled 0.00020, off and on 0.00013, another input 0.00009, another module 0.00013; limit still + 0.002. Cabling into a free mixer input changes no sample beyond the 16-bit rounding of the mix. Cost (release, 1024-frame calls, a rack with one MIXER): 91 us with none cabled, 125 us with four, +34 us, 0.15 % of the 23.2 ms call. Reproduce: cargo test --release -p orb-engine --test machines -- --ignored --nocapture cost.
Failed on the way: exact equality of mix + output with the plain mix (1 LSB apart from the 1e-6 GUARD and to_i16's truncation, so tolerances of 1 to 2 LSB); healing a removed MIXER from the machine at its IN 1 (it silenced the machines of IN 2 to 4, so the mix takes the mixer's place when its end is free); art 48.75 px high (egui rasterized it narrower at 3x, so the parts are 49 px); the rack window at 780 points (the four plates pushed every module out of sight, so it opens at 1116, or less on a short screen).

Old tests changed, all for the four more plates: plate.rs the_plates_follow_the_patch (indexes), masterrack.rs the count of plates 14 to 18, knobs 63 + 4, and the test screen's height, back.rs the_cables_follow_the_signal and every_port_has_its_jacks_on_the_back (the machines among the plates), column/tests.rs jack_wells, the_fixed_plates_stay, every_default_height_is_the_drawn_fronts (16 to 20) and the window height of two scroll tests, mark.rs the list of fields, docs_page_test.rs the new section. No old engine, player or .rbr test was changed.
Idea for later: the plates following the art of the loaded mod. Question 4 (a preset with the four machines into a MIXER) stays open, not built.
Environment: ORB_CD_ISO is not set here, so the tests that need the CD image, the 11 mod songs among them, skipped.

Acceptance criteria, evidence:
#1 routing_tests the_machines_are_fixed_and_never_cabled_by_themselves; column/tests the_fixed_plates_stay; machine_test the_machines_come_in_every_rack_uncabled.
#2 tests/machines.rs an_output_is_the_machine_alone_and_the_mix_is_the_rest (corpus songs), an_export_mixes_the_cabled_machines.
#3 tests/machines.rs with_all_four_out_the_mix_is_silent, a_machine_is_never_twice_nor_missing, the_delay_rings_out.
#4 with_none_out_nothing_changes; corpus_golden 4 passed; no_alloc 3 passed; the equivalence and old_rack_files tests unchanged and passing.
#5 power_and_plan_changes_do_not_click, cabling_into_a_mixer_changes_no_sample.
#6 the cost above.
#7 docs/modular_rack.md 13, docs/master_rack.md 3d and 5, docs/rack/README.md, docs/third_party_modules.md, assets/ui/README.md; pictures given to the supervisor.
#8 routing_tests the_machines_are_fixed_and_never_cabled_by_themselves; machine_test the_machines_come_in_every_rack_uncabled (default, factory presets, old .rbr files).
#9 machine_test a_move_on_the_plate_is_the_panels, the_plate_has_the_panels_gestures.
#10 machine_test a_move_is_recorded_and_the_automation_moves_the_plate.
#11 machine_test every_plate_is_its_machines_own_at_every_skin_and_zoom, the_values_stand_off_every_face, the_places_are_the_arts.

Review round 1 (of 5757e49, sent back with small points). The supervisor reports that the user saw the four pictures and approved the design on 2026-12-25: "Me gustan así" (the picture parts of #7 and #11).
1. #4: new test in_bypass_four_cabled_machines_change_nothing (crates/orb-engine/tests/machines.rs): the four machines cabled into a MIXER, POWER in bypass, over the 11 corpus songs of SONGS: 100 live calls through the rack equal the engine's plain render bit for bit, and so does the export. 5 of the songs sound different without their inserts and all 11 without the delay, so both are in use. power_and_plan_changes_do_not_click now also goes to bypass from four cabled.
2. docs/initial_investigation.md section 4: that a channel with its own output entry leaves the mix is now [G], an inference from the jump at 0x100136B1, whose target was not read.
3. crash.rs in release on the base: at 8ee243a, in a temporary worktree with a clean target folder (since removed), cargo test --release -p orb-ui --test crash gives 1 passed, 1 failed, the same test at the same line (crash.rs:58), with the hook's frames under other functions' names in the backtrace. So it was there before this task.
Small: the comments of two scroll tests in column/tests.rs, each with an assertion that the rack is longer than the view; plate.rs doc wrap; docs/modular_rack.md 13.3 says that the direct route starts at the call after POWER goes on (with MIX OUT uncabled, up to one call of silence, 23 ms, before the fade); the pan knob's part names are constants.
Tests of the round: machines 10 passed, corpus_golden 4 passed, orb-ui masterrack 132 passed, clippy and fmt clean.

Supervisor, 2026-12-25: review MERGE (2 rounds). Joined on integ-rack with task-273 (conflict in plate.rs module_name, both sides kept). Workspace without orb-ui 688 passed, 0 failed, 10 ignored; release corpus_golden 4, machines 10, no_alloc 3; with task-277, orb-ui 599 passed, 0 failed, 5 ignored; clippy and fmt clean. Nobody has listened to it yet. Not pushed: the user's OK is pending.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
The Master Rack has four fixed modules under MASTER IN: 303 A, 303 B, 808 and 909, each with a clean stereo output of its machine (before distortion, PCF, compressor and delay; with the panel's level, pan and mute and ReBirth's master level). A cable in one takes that machine, only that one, out of MIX OUT; without cables and in bypass the sound is the original's. Each plate shows the machine's own level fader and pan knob of the panel, a MASTER / DIRECT light and its meter, in the look of its machine's section whatever SKIN says. The user approved the design on 2026-12-25.

Branch worktree-agent-a2149f6cc22fa88c1, one commit on 8ee243a, amended after one review round.

Numbers: 34 us more per 1024-frame call with four machines cabled (91 to 125 us, 0.15 % of the call), nothing with none; clicks at most 0.00020 against 0.00009 of a still tone. corpus_golden equal, with no committed reference changed. Bypass with the four cabled is the plain output bit for bit over 11 corpus songs.

Tests: before the review, orb-ui, orb-ui-art, orb-engine and orb-player in release: 1023 passed, 11 ignored, 1 failed: crash.rs a_deliberate_panic_exits_101_and_writes_the_log, which fails the same way at 8ee243a in release and passes in a debug build. orb-cli's tests pass. After the review, the touched tests: machines 10, corpus_golden 4 and orb-ui masterrack 132 passed. clippy and fmt clean.

Not verified: by ear, and on the real panel while a song plays; the original's code behind a channel's own output entry (no IDA database); the tests that need the CD image (not set here).
<!-- SECTION:FINAL_SUMMARY:END -->
