---
id: TASK-209
title: 'Master Rack UI: the rack is blurred when zoomed'
status: To Do
assignee:
  - '@agent-complex'
created_date: '2026-12-12T22:46:47Z'
labels:
  - ui
milestone: m-5
dependencies: []
references:
  - crates/orb-ui/src/masterrack.rs
  - crates/orb-ui/src/app.rs
priority: medium
type: bug
ordinal: 214500
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why

The user reported (2026-12-12) that zooming the Master Rack (the top bar's ZOOM, `rack_zoom`, 0.75x to 1.5x) makes it slightly blurred: knobs, plates, text and art are not as sharp as at 1x.

## Context (diagnosis by the supervisor, to be confirmed)

- `zoomed_rack_ui` in `crates/orb-ui/src/masterrack.rs` (about line 1700) lays the rack out at its 1x size in a sublayer and lets egui scale that layer by the zoom with `ctx.set_transform_layer(layer, TSTransform::new(.., zoom))`.
- Every part is an `egui::Image` of its SVG rasterized at the displayed size in physical pixels (decision task-040; `crate::app::part_texture`, `flush_part_textures` in `crates/orb-ui/src/app.rs`). In the zoomed layer the rack code computes that size from `ui.pixels_per_point()` without the zoom (e.g. `grain_plate`, `units * ui.pixels_per_point()`), so a texture rasterized for 1x is stretched by the layer transform with `TextureOptions::LINEAR`: blurred at 1.25x and 1.5x, and soft or aliased at 0.75x.
- Text in a transformed layer is tessellated with the font atlas at the window's pixels per point and then scaled, which blurs it the same way.
- At 1x the rack is drawn in place and is sharp.

## Scope

- Make the rack as sharp at every zoom as at 1x: rasterize every rack part (plates, knobs, skins, wood sides, screws, LFO and unit art, the back view and cables) at its displayed size in physical pixels including the zoom, and draw the text sharp at the zoom (for example by drawing at the zoomed size instead of transforming a 1x layer, or by giving the zoomed layer its real pixel density: choose and justify in the notes).
- The pointer, drags (knobs, screws, cables, the EQ graph) and hit areas keep working at every zoom.
- No change at 1x.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Every rack part is rasterized at its displayed physical size including the zoom; a headless test at zoom 0.75, 1.25 and 1.5 checks the texture size requested for a knob, a plate and a wood side equals its on-screen physical size
- [ ] #2 Text in the rack is drawn sharp at every zoom (the method and the evidence are in the notes)
- [ ] #3 Knob drags, screws, the EQ graph points and CV cable drags still hit their targets at every zoom (existing zoom tests pass, extended where they miss one)
- [ ] #4 At 1x nothing changes; docs/master_rack.md section 5 describes how the zoom draws
<!-- AC:END -->
