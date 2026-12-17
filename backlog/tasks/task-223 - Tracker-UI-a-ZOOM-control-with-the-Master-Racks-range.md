---
id: TASK-223
title: 'Tracker UI: a ZOOM control with the Master Rack''s range'
status: To Do
assignee:
  - '@agent-complex'
created_date: '2026-12-17T23:53:06Z'
labels:
  - ui
milestone: m-5
dependencies: []
references:
  - crates/orb-ui/src/tracker.rs
  - crates/orb-ui/src/masterrack.rs
  - crates/orb-ui/src/masterrack/zoom.rs
priority: medium
type: feature
ordinal: 233000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why

The user (2026-12-17) wants a ZOOM control in the tracker window (ORB-TKR), mainly so its text is larger and easier to read, with the same scale range as the Master Rack.

## Context

- The tracker is `crates/orb-ui/src/tracker.rs`: its own window (`egui::Window::new("ORB-TKR")`, about line 810) with the wood cheeks.
- Its sizes are constants: `ROW_H` 16, `GROUP_H` 18, `HEAD_H` 104, `ROWNUM_W` 62, `COLLAPSED_W` 14, `DRUM_W` 22, `GROUP_GAP` 6, `FONT` 12 (monospace), `TRANSPORT_SCALE`, plus the proportional and monospace fonts of 9.5 to 14 points in its header.
- The column width comes from the measured "0" of the font (about line 1358).
- The Master Rack's zoom (task-209, crates/orb-ui/src/masterrack.rs about lines 1661-1680) has:
  - `ZOOM_MIN` 0.75, `ZOOM_MAX` 1.5 and `ZOOM_STEP` 0.25;
  - `zoom_step` and `clamp_zoom`;
  - a `- 1.00x +` control in its top bar;
  - the setting `rack_zoom` in ui.toml.
- The rack is zoomed as a scaled layer whose text is laid out again at screen size (`masterrack/zoom.rs` sharp_text, `app::layer_pixels_per_point`), so text stays sharp. The tracker can do the same, or lay itself out at the zoomed sizes directly (multiply its constants and fonts by the zoom). Choose and say why in the notes. Text must be sharp at every step.
- The zoom is a visual preference. Under the user's task-215 rule, visual preferences are the one thing ui.toml restores, so the tracker's zoom is stored as `tracker_zoom`.

## Scope

- A `- 1.00x +` ZOOM control in the tracker's window, styled like the rack's, from 0.75x to 1.5x in steps of 0.25.
  - Share the range and the step code with the rack: move `ZOOM_MIN`, `ZOOM_MAX`, `ZOOM_STEP`, `zoom_step` and `clamp_zoom` to one place both use.
  - Ctrl + mouse wheel and Ctrl + `+` / `-` / `0` over the tracker may change it as well, if this fits the app's shortcuts (crates/orb-ui/src/shortcuts.rs). Do not take keys the tracker uses for editing.
- Everything in the tracker scales together, so nothing overlaps or is cut off at any zoom:
  - rows, columns, header, fonts, the transport buttons and the cursor;
  - hit testing for clicks and drags;
  - scrolling and follow-play.
- Stored as `tracker_zoom` in ui.toml. A missing or bad value gives 1.0.
- docs: the tracker's section in the docs that describe it, and the ui.toml keys in settings.rs's module comment and docs/building.md if they list them.

## Out of scope

- Zoom for the other editors (TB-303, drum, automation).
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 The tracker window has a - 1.00x + ZOOM control from 0.75x to 1.5x in 0.25 steps; the range and step code are shared with the Master Rack (one definition)
- [ ] #2 At every zoom step the tracker's rows, columns, header, fonts, transport and cursor scale together: nothing overlaps or is cut off, and clicks, drags, scrolling and follow-play land on the right row and column (tests at 0.75x, 1x and 1.5x)
- [ ] #3 Text is sharp at every zoom step (glyphs at screen size, as task-209 does for the rack; test or measured evidence in notes)
- [ ] #4 The zoom is stored as tracker_zoom in ui.toml and restored at start; a missing or bad value gives 1.0 (test)
- [ ] #5 Docs describe the control and the ui.toml key
<!-- AC:END -->
