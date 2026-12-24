---
id: TASK-271
title: >-
  Master Rack: the VCA compressor becomes ORB-VCA200, with a horizontal
  reduction display
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-24T00:33:22Z'
labels:
  - ui
milestone: m-9
dependencies:
  - TASK-266
references:
  - crates/orb-ui/src/masterrack.rs
  - crates/orb-ui/src/masterrack/classcomp.rs
  - crates/orb-ui/src/masterrack/plate.rs
  - docs/rack/README.md
priority: medium
type: feature
ordinal: 278000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The user, 2026-12-23: "el compresor VCA se le podra poner un display horizontal de reduccion similar al classcomp, al compresor vca lo vamos a llamar ORB-VCA200" (can the VCA compressor get a horizontal reduction display similar to ORB-ClassComp's; we are going to call the VCA compressor ORB-VCA200).

1. The display. ORB-ClassComp has a vertical column of green LEDs, one per 2 dB, lit from the top with the gain reduction (gain_meter in masterrack/classcomp.rs). The compressor gets the same LEDs, sunken well and scale lying down, in the free part of its plate at the right of SC FREQ: lit from the right to the left as the gain falls, labeled GAIN REDUCTION, with a dB scale under it. This compressor works gently (a few dB), so 1 dB a segment up to 15 dB or so. Share the drawing with ORB-ClassComp's in one function; ORB-ClassComp looks as before. The value is there already for each copy: rack.meters.modules.compressor_gr_db[inst]. With ACTIVE off or POWER in bypass it is dark. The plate does not grow.

2. The name. What the user reads becomes ORB-VCA200: the plate's title ORB-VCA200  (VCA BUS COMPRESSOR), front and back, the MODULES column, the copies' numbers, tooltips and CV menus, AI or help texts, docs/rack/README.md (its test compares names with the code), README.md and docs/master_rack.md. The keys do not change: comp.* in the registry, .rbr files, ModuleKind::Compressor, the preset data. The COMP bar of ORB-METER 9700 keeps its name. ReBirth's own COMP effect is another thing and is not touched. The frozen copy (master_rack/legacy) is not edited.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 The display follows compressor_gr_db of its own copy, 1 dB a segment, and is dark with ACTIVE off or POWER in bypass (tests)
- [ ] #2 It fits beside SC FREQ at 0.75x, 1x and 1.5x and at every skin, clear of the knobs and of ACTIVE; the plate's height does not change; ORB-ClassComp's drawing is the same as before (tests)
- [ ] #3 ORB-VCA200 is the name in the column, on both plates, in menus and in the documents; no old name is left where the user reads it; keys, .rbr and presets are unchanged and old files load (tests)
- [ ] #4 docs/rack/README.md and its picture are updated; a 1x picture with the display lit is shown to the user before the merge
<!-- AC:END -->
