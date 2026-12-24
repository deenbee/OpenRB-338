---
id: TASK-275
title: 'Master Rack: a fixed module for each machine with its own clean stereo output'
status: To Do
assignee:
  - '@agent-complex'
created_date: '2026-12-24T23:22:10Z'
updated_date: '2026-12-24T23:29:16Z'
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
- [ ] #1 Four fixed modules, 303 A, 303 B, 808 and 909, stand under MASTER IN in every rack, new and old, and cannot be moved, removed or copied (tests)
- [ ] #2 Each output is its machine alone, equal to the engine's bus before the inserts with the level, pan and mute the user chose for it, live and in Export (tests over the corpus songs)
- [ ] #3 A cabled machine is out of the mix, its inserts and its delay send too; uncabled it is back; with all four cabled MIX OUT is silent (tests)
- [ ] #4 With nothing cabled, and in bypass with everything cabled, the sound is the original's bit for bit; older .rbr files and the factory presets sound the same; corpus_golden and no_alloc pass
- [ ] #5 Cabling, uncabling and POWER while playing make no click by the measure of moving.rs
- [ ] #6 The cost is measured with none and with four machines cabled
- [ ] #7 docs/modular_rack.md, docs/master_rack.md and docs/rack/README.md describe the modules, with the example of the four machines into a MIXER; pictures of the front and back are given to the user before the merge
- [ ] #8 The four modules come uncabled in the default rack, after File > New, in older racks and in the present factory presets, and inserting, moving or removing a module never cables them by itself (tests)
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
The user, 2026-12-24: "por defecto esos modulos vienen desconectados los cables". The four modules come with no cable, in the default rack, File > New, older racks and the factory presets, so everything goes through the master as today until the user plugs one. The auto-routing of task-259 never plugs their outputs by itself. If a ready made preset with a MIXER is wanted (question 4), it is one the user chooses.

Decided by the user on 2026-12-24 (questions 1 to 3 of the description, each the recommendation): 1. the panel's level, pan and mute act on the clean output; 2. only the cabled machine leaves the mix; 3. four low plates, one per machine, like MASTER IN, with the name, a level meter and a light that says MASTER or DIRECT. Question 4 (a preset with the four into a MIXER) stays open: do not build it. The user also asked for this task to be done before the module kit (m-10): "antes de empezar el kit creo que es recomendable empezar ese diseño". Started 2026-12-24.
<!-- SECTION:NOTES:END -->
