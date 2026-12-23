---
id: TASK-264
title: >-
  Official documentation of the Master Rack's modules, at a fixed address on
  GitHub
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-23T00:35:01Z'
labels:
  - docs
milestone: m-9
dependencies: []
references:
  - docs/master_rack.md
  - docs/modular_rack.md
  - docs/third_party_modules.md
  - README.md
priority: medium
type: docs
ordinal: 271000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The user, 2026-12-22, on the button of task-263: "o tener un enlace fijo en github con la documentacion oficial de nuestros racks actuales" (or have a fixed link on GitHub with the official documentation of our present racks).

A new page, docs/rack/README.md, whose address stays fixed: https://github.com/deenbee/OpenRB-338/blob/main/docs/rack/README.md. The app's button (task-263) opens it, so it must never move. For users first, in English as the README; docs/master_rack.md (Spanish, technical) stays the reference for the code.

Contents:
1. How the rack works, short: bypass, presets and .rbr, adding, moving and removing modules, the back, audio and CV cables, trims, zoom and skins.
2. Every present module (the 12 movable kinds, and MASTER IN, the meters and MASTER OUT): what it does, a table of its controls (name on the plate, range and unit, default, what it does in one line), its audio inputs and outputs, what CV can move, its presets if it has any, and one or two practical uses. Names, ranges and defaults come from the code (crates/orb-engine/src/master_rack/params.rs and the fronts in orb-ui), not from memory.
3. For developers, "Make your own module": what exists and what does not. Modules by others cannot be loaded yet (m-10 is a design). What one will be (a folder with module.toml, dsp.wasm, a license, and its own panel or knobs only if the author wants them, else the rack's), where it will be installed, with links to docs/third_party_modules.md. The working commands are added by task-256.
README.md links the page from The Master Rack.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 docs/rack/README.md documents every module of the rack with all its controls; names, ranges, units and defaults are compared with the code's parameter table by a script or test, with the result in the notes
- [ ] #2 The section for developers is true of main and says plainly that modules cannot be loaded yet
- [ ] #3 A picture of the front of the modules where it helps (WebP, small, looked at), alt text, links that resolve; README.md links the page
- [ ] #4 task-256 has a criterion to complete the section with the working commands
<!-- AC:END -->
