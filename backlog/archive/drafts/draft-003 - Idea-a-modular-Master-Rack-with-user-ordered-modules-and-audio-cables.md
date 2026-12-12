---
id: DRAFT-003
title: 'Idea: a modular Master Rack with user-ordered modules and audio cables'
status: Draft
assignee:
  - '@pingw33n'
created_date: '2026-12-11T02:04:51Z'
updated_date: '2026-12-12T22:42:12Z'
labels:
  - engine
  - ui
dependencies: []
references:
  - docs/master_rack.md
  - crates/orb-engine/src/master_rack.rs
  - crates/orb-ui/src/masterrack/back.rs
priority: low
type: feature
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Idea (from @pingw33n, 2026-12-10)

Turn the Master Rack into a modular rack, the way hardware-style software racks work: independent modules that the user adds, removes and orders in the rack, with audio cables patched by the user on the back (not only CV), using the same patching system as m-8. Start after m-8 is done, since m-8 proves the back-panel cabling.

## What already exists and can be reused

- Back-panel cable dragging (task-196): the same interaction for audio jacks.
- The parameter registry with stable keys (task-193).
- The rack units are already separate DSP blocks in `orb_engine::master_rack` (EQ, vinyl, bitcrusher, ORB-Rotary, saturation, compressor, ORB-ClassComp, limiter).
- The rule that the rack is a post-process (docs/master_rack.md section 1): the original ReBirth sound stays exact.

## What would have to be built (rough plan, probably its own milestone of 8 to 10 tasks)

1. Engine as a graph: a list of module instances with a common trait, in the user's order and routing, instead of the fixed chain in `process_stereo_keyed`.
2. Several instances of the same module: registry keys gain an instance (e.g. `eq#2.band3.freq`), with a migration of the existing `.rbr` and ui.toml keys.
3. Free routing: splitter and mixer modules, sends, and protection against feedback loops.
4. Latency compensation per path: when paths with different delays join, align them so there is no comb filtering (see the latency issue solved in task-194).
5. UI: add, remove and reorder modules; front and back stay aligned; audio jacks and cables on the back.
6. `.rbr` version 3: the modules, their order, the audio cables.

## Decisions for the user before this becomes tasks

- Which routing modules to offer (splitter, mixer, send/return, others).
- What happens to the current fixed rack and its factory presets (converted to a default patch, or kept as a separate mode).

## Layout (from @pingw33n, 2026-12-10)

- The rack keeps its current size and look; nothing in it shrinks.
- Beside it, an extra column widens the Master Rack window: a browser of the available modules (a list or palette with each module's name and a small picture of its front).
- The user drags a module from that column into the rack, dropping it between two units to insert it there; dragging a unit inside the rack moves it, and dragging it back to the column (or a Remove action) takes it out.
- The column can be shown or hidden, so the window is as narrow as today when the user does not need it.
<!-- SECTION:DESCRIPTION:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Became milestone m-9 on 2026-12-12: decisions in task-201, work in task-202..task-208. The module column goes on the LEFT of the rack.
<!-- SECTION:NOTES:END -->
