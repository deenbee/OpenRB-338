---
id: TASK-267
title: 'Master Rack back: inputs on the left, outputs on the right'
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-23T01:30:30Z'
labels:
  - ui
milestone: m-9
dependencies:
  - TASK-263
references:
  - crates/orb-ui/src/masterrack/back.rs
  - crates/orb-ui/src/masterrack/patch.rs
  - docs/master_rack.md
priority: medium
type: enhancement
ordinal: 274000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The user, 2026-12-22: "otro detalle los inputs me gustan hacia la izquierda y los outputs a la derecha" (I like the inputs to the left and the outputs to the right).

Today every rear plate has its audio outputs at the left and its inputs at the right (back.rs, groups). Swap them on every plate:
- plain modules: AUDIO IN left, AUDIO OUT right;
- SPLITTER: AUDIO IN left; OUT A, OUT B right;
- MIXER: IN 1 to IN 4 left, in that order; AUDIO OUT right;
- MASTER IN: AUDIO IN left; MIX OUT, 808 KEY OUT, 909 KEY OUT right;
- MASTER OUT: AUDIO IN left; AUDIO OUT, METER OUT right;
- ORB-METER 9700: METER INPUT left;
- ORB-LFO2000: its CV outputs toward the right as far as the name and serial plate allow; the CV INPUT strips keep the full width below.
The top plate stays: FROM REBIRTH MIXER at the left is what comes into the rack and TO AUDIO OUTPUT at the right what leaves it.

L stays left of R in each pair. The inputs' column and the outputs' column line up from plate to plate. The fans, vents, the F38-BCSH window and the ORB-Rotary window at the left end keep their size: the windows are short of OUT_X today, so the input column takes that place. Outputs stay clear of the name, BYPASS light and serial plate. This is only drawing: patches, .rbr files, cable colors and hit tests by port do not change.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 On every rear plate the audio inputs are left of the outputs, in aligned columns, with L left of R (test over all kinds)
- [ ] #2 Jacks and labels are clear of fans, windows, vents, arrows, names, lights and serial plates at 0.75x, 1x, 1.5x and every skin (test); no fan or window is smaller and no plate taller than before
- [ ] #3 Cabling by drag, the context menus and existing .rbr files work as before (existing tests pass, changed only where they name positions)
- [ ] #4 docs/master_rack.md and the README follow; a 1x screenshot is shown to the user before the merge
<!-- AC:END -->
