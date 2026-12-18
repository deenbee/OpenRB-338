---
id: TASK-233
title: 'Decide: whether ORB-TKR''s toolbar zooms with the ZOOM'
status: Done
assignee:
  - '@pingw33n'
created_date: '2026-12-18T00:20:19Z'
updated_date: '2026-12-18T23:00:48Z'
labels:
  - decision
  - ui
milestone: m-5
dependencies: []
references:
  - crates/orb-ui/src/tracker.rs
priority: low
type: spike
ordinal: 234000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Context

task-223 gave ORB-TKR (crates/orb-ui/src/tracker.rs) a ZOOM control (- 1.00x +, 0.75x to 1.5x in 0.25 steps, the Master Rack's range, stored as tracker_zoom). The task lists what scales (rows, columns, header, fonts, transport buttons, cursor) but does not say whether the toolbar row itself (ORB-TKR title, Song/Pattern mode, Octave, Step, Follow, Audition, Compact, Hide unused, VU, Keys, ZOOM, and the song view's Bars per page row) scales too.

task-223 implemented: the position strip (seven-segment displays, transport, Maximize, Full screen) and the grid zoom; the toolbar stays at 1x, as the Master Rack's top bar (with its ZOOM) stays at 1x while the rack zooms. The toolbar became horizontal_wrapped so a narrow window wraps it instead of cutting it off.

## Options

A. Keep it (the toolbar at 1x). The ZOOM's - and + stay under the pointer while clicking; same model as the rack.
B. Zoom the toolbar too (the same scaled layer as the strip). All text grows, but the ZOOM control moves as it is clicked (its - and + shift by the zoomed width of what is left of them), and the toolbar wraps sooner.

## Recommendation

A: it matches the rack, and the toolbar's text is egui's normal size, readable already; the user asked mainly for the grid's text.
<!-- SECTION:DESCRIPTION:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Decided by @pingw33n on 2026-12-18: option A, the toolbar stays at 1x like the Master Rack's top bar. Applied by task-223.
<!-- SECTION:FINAL_SUMMARY:END -->
