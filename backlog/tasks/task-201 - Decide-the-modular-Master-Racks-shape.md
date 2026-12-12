---
id: TASK-201
title: 'Decide: the modular Master Rack''s shape'
status: Done
assignee:
  - '@pingw33n'
created_date: '2026-12-12T22:40:56Z'
updated_date: '2026-12-12T22:41:29Z'
labels:
  - decision
  - engine
  - ui
milestone: m-9
dependencies: []
references:
  - docs/master_rack.md
  - crates/orb-engine/src/master_rack.rs
priority: high
type: spike
ordinal: 215000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why

DRAFT-003 (a modular Master Rack, from @pingw33n, 2026-12-10) becomes milestone m-9. Before any work, the user settled the shape of the system on 2026-12-12. This task records those decisions; every m-9 task depends on it.

## Context

Today the Master Rack is a fixed chain: `MasterRack::run` in `crates/orb-engine/src/master_rack.rs` runs one per-sample loop in a hard-coded order (input trim, Sub Clean, ORB-EQ1, stereo, ORB-Vinyl, F38-BCSH, ORB-Rotary, saturation, compressor, ORB-ClassComp, ORB-LIMAX, meters), with `delay_paths()` keeping the latency constant. m-8 added ORB-LFO2000, the parameter registry (`master_rack/params.rs`) and CV cables on the back (`crates/orb-ui/src/masterrack/patch.rs`). docs/master_rack.md describes it all.

## Options and outcome (asked with the options and recommendations; all recommended options chosen)

1. The current fixed rack: **one system**. Today's rack becomes the default patch: the same units in the same order, already cabled. Factory presets and saved `.rbr` (v1, v2) open converted to that patch and sound the same. (Rejected: a separate "classic" mode.)
2. Audio connections: **auto-route plus cables**. A module dropped into the rack is cabled in series between the module above and the one below, as in hardware-style software racks; on the back the user can re-cable by hand. Routing modules are added: a splitter (1 in, 2 out) and a 4-channel mixer. (Rejected: series order only; manual cables only.)
3. Fixed parts: **the header, a MASTER IN unit at the top (the ReBirth mix and the 808/909 buses for the sidechain key), the meters, and a MASTER OUT unit at the bottom** (what is heard and exported). Everything else moves, the limiter and ORB-LFO2000 included. (Rejected: the limiter fixed before the output.)
4. Copies of a module: **several, with a limit**: up to 4 copies of each module type and 24 modules in total, so all memory is reserved up front and the audio thread never allocates. (Rejected: one of each.)
5. Layout (from the user, 2026-12-10 and 2026-12-12): the rack keeps its current size and look; a module column on the **left** of the rack widens the window, listing the available modules (name and a small picture of the front). Drag from the column into the rack to insert between two units, drag inside the rack to move, drag back to the column (or a Remove action) to take out. The column can be shown or hidden.

## Standing constraints carried into m-9

- The Master Rack is a post-process: in bypass the output is the ReBirth original bit for bit (docs/master_rack.md section 1), and `corpus_golden` must keep passing.
- The default patch must produce the same samples as today's fixed rack for the same settings (a regression test compares them).
- The audio thread allocates nothing (`no_alloc` test in orb-player); renders are deterministic.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 The user's decisions on the current rack, audio connections, fixed parts, copies and layout are recorded with their date
<!-- AC:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Decided by @pingw33n on 2026-12-12 (asked with options and recommendations; all recommended options chosen): (1) one system, today's rack is the default patch and v1/v2 .rbr and factory presets load into it; (2) auto-route in series on insert plus hand re-cabling on the back, with a splitter (1 to 2) and a 4-channel mixer; (3) fixed: header, MASTER IN (mix plus 808/909 key buses), meters, MASTER OUT; everything else moves, limiter and ORB-LFO2000 included; (4) several copies, up to 4 per kind and 24 modules in total; (5) the module column goes on the left of the rack, shown or hidden. Follow-up: task-202 onward in m-9.
<!-- SECTION:FINAL_SUMMARY:END -->
