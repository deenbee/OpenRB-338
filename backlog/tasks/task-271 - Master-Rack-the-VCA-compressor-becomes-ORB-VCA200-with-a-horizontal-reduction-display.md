---
id: TASK-271
title: >-
  Master Rack: the VCA compressor becomes ORB-VCA200, with a horizontal
  reduction display
status: Done
assignee:
  - '@agent-worker'
created_date: '2026-12-24T00:33:22Z'
updated_date: '2026-12-24T18:43:12Z'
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
- [x] #1 The display follows compressor_gr_db of its own copy, 1 dB a segment, and is dark with ACTIVE off or POWER in bypass (tests)
- [x] #2 It fits beside SC FREQ at 0.75x, 1x and 1.5x and at every skin, clear of the knobs and of ACTIVE; the plate's height does not change; ORB-ClassComp's drawing is the same as before (tests)
- [x] #3 ORB-VCA200 is the name in the column, on both plates, in menus and in the documents; no old name is left where the user reads it; keys, .rbr and presets are unchanged and old files load (tests)
- [x] #4 docs/rack/README.md and its picture are updated; a 1x picture with the display lit is shown to the user before the merge
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. New masterrack/gr_meter.rs: one function draws the sunken well and the LEDs, standing (ORB-ClassComp, 10 of 2 dB, lit from the top) or lying (the compressor, 15 of 1 dB, lit from the right); plus the compressor's cell with the dB scale and GAIN REDUCTION.
2. compressor_unit: the cell in the rest of the knobs' row, dark unless ACTIVE and POWER are on; the value is meters.modules.compressor_gr_db[inst].
3. Name ORB-VCA200 in the plate title, kind_name, the tooltips' unit_name, Unit::name (no code calls it for this unit as a key), the Phillips list, docs and picture. Keys, .rbr, presets and master_rack/legacy untouched.
4. Tests: lit segments per value and copy, dark cases, fit at every zoom and skin with the plate 162, ORB-ClassComp's segments as before, names.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-a1caf7185a6184ce3. Base: 9d58f5d (main 5605371-line plus the unmerged tasks 265 and 266).

Rebased onto main 14ff6e9 (git rebase --onto main 9d58f5d; 9d58f5d was the old copy of 265 and 266, which differ from main only in their backlog files).

Display: crates/orb-ui/src/masterrack/gr_meter.rs. leds() draws the well and the LEDs for both meters; ORB-ClassComp's gain_meter calls it (10 of 2 dB from the top), row_meter() is ORB-VCA200's (15 of 1 dB from the right, 216 x 22 points, marks every 3 dB, GAIN REDUCTION level with the knobs' names). A segment i is lit when gr > i * step + 0.5, as ClassComp's was. Dark unless the module's ACTIVE and the rack's POWER are on. Plate height unchanged (162 with the gap).

Name: plate title ORB-VCA200  (VCA BUS COMPRESSOR) front and back, kind_name (column, drag chip, messages, back), patch.rs unit_name (tooltips and CV menus), Unit::name in orb-engine params.rs (nothing uses it as a key: keys come from Unit::key), the Phillips screw list, docs_page_test UNITS, plate.rs test, README.md, docs/rack/README.md (heading, anchor #orb-vca200, picture), docs/master_rack.md, docs/modular_rack.md (two list entries). Unchanged: comp.*/compressor.* keys, ModuleKind::Compressor, .rbr and presets, METER's COMP bar, ReBirth's COMP, master_rack/legacy, comments in orb-engine.

Pictures: a temporary, uncommitted edit fed compressor_unit 6.4 dB (the UI's own draw path; six LEDs lit) and set POWER on and the patch to the two compressors; then OpenRB-F38.exe --screenshot with ORB_UI_CONFIG on a scratch ui.toml. The edit was reverted before the tests. docs/rack/compressors.webp 880 x 318, 28 KB (--size 1000x800 --ppp 1.3334, rack_zoom 0.75, cwebp -q 75). The user's ui.toml hash was the same before and after (d3cbbc89...). Not tried: a picture from a real signal in playback.

Tests on the rebased tree, ORB_CD_ISO not set: cargo test -p orb-ui 405 passed, 3 ignored (the full run 404, then gr_meter's 4 again with the added name test); -p orb-engine 367 passed, 4 ignored; --release corpus_golden 4 passed; --release orb-player no_alloc 3 passed; clippy -p orb-ui -p orb-engine --all-targets -D warnings clean; cargo +nightly fmt --all --check clean. A first fit test failed at 0.75x because it compared plate coordinates with screen shapes; the test now transforms the plate.

Supervisor: reviewer verdict MERGE on 16387bc; two text points of the review fixed (wrap in docs/master_rack.md, a blank line between imports).

Supervisor's checks on the four rack tasks together (268, 259, 271, 260 at 029394f): 1196 passed, 0 failed, 13 ignored (80 programs); corpus_golden 4 and no_alloc 3 in release; clippy and nightly fmt clean. The picture was given to the user in the session, 2026-12-24.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
The VCA compressor is now ORB-VCA200 wherever the user reads its name, and has a horizontal GAIN REDUCTION display beside SC FREQ: 15 green LEDs of 1 dB, lit from the right, dark with ACTIVE off or POWER in bypass, drawn by the same function as ORB-ClassComp's column, which looks as before. Keys, .rbr, presets and plate height are unchanged. The docs and their picture are updated. AC evidence: #1 the_meter_follows_its_own_copy_and_is_dark_when_off; #2 the_meter_fits_at_the_right_of_sc_freq (3 skins at 0.75x, 1x, 1.5x) and the_classcomp_meter_is_as_before; #3 the_compressor_is_named_orb_vca200_and_keeps_its_keys, the plate and docs-page tests, and the .rbr tests; #4 docs/rack/README.md with a new compressors.webp, and a 1x picture vca200.png in the session scratchpad for the supervisor to show the user before the merge. Tests: orb-ui 405 passed, orb-engine 367, corpus_golden 4, no_alloc 3.
<!-- SECTION:FINAL_SUMMARY:END -->
