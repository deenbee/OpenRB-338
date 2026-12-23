---
id: TASK-263
title: 'Master Rack back: a button that opens the rack''s official documentation'
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-23T00:34:10Z'
updated_date: '2026-12-23T00:35:09Z'
labels:
  - ui
  - docs
milestone: m-9
dependencies:
  - TASK-262
  - TASK-264
references:
  - crates/orb-ui/src/masterrack/back.rs
  - README.md
  - docs/third_party_modules.md
  - docs/master_rack.md
priority: medium
type: feature
ordinal: 270000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The user, 2026-12-22: "hacer un boton en el rack la parte superior panel fijo en la parte trasera, colocar un boton con un enlace al readme para quienes esten interesado en desarrollar nuevos racks con las instrucciones" (on the back of the rack, on the fixed panel at the top, a button with a link to the README, for those who want to develop new rack modules, with the instructions).

The button goes on the back of the fixed MASTERING RACK plate, which has FLIP TO FRONT in its center (back.rs), in the same style, clear of the jacks and their cables' ends. Text: MAKE A MODULE. A click opens, in the browser, https://github.com/deenbee/OpenRB-338#make-your-own-rack-module; its tooltip says so and shows the address. Nothing is opened without a click. Use the way the app opens links today.

README.md gets the section "Make your own rack module" after The Master Rack. It must be true on the day it lands: modules by other developers cannot be loaded yet (m-10 is a design; task-244 to task-257). So it says that this is in preparation, what a module will be (a folder with module.toml, a WebAssembly dsp.wasm, a license, and its own panel and knobs only if the author wants them, else the rack's), where it will be installed, and links docs/third_party_modules.md (the interface, the manifest with a complete example, the panel) and the issues page for those who want to take part. The step by step instructions (orb module new, check and pack) go into this section when the SDK lands: add that as a criterion to task-256.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 The button is on the back of the fixed top plate at every skin and zoom, clear of jacks and FLIP TO FRONT, and a click asks for that one address, once (test); a cable over it does not stop the click
- [ ] #2 docs/master_rack.md describes the button; a 1x screenshot is given for the user
- [ ] #3 The address is that of docs/rack/README.md, and a test fails if the file is not in the repository
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-22, the user added: "o tener un enlace fijo en github con la documentacion oficial de nuestros racks actuales". This replaces the README section of the description and AC #2 and #3: the button's text is DOCUMENTATION and it opens the fixed page of task-264, https://github.com/deenbee/OpenRB-338/blob/main/docs/rack/README.md, which has the present modules and the section for developers. README.md needs no new section here.
<!-- SECTION:NOTES:END -->
