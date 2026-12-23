---
id: TASK-248
title: 'orb-modules: manifest, art checks and folder scan'
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-22T00:50:09Z'
updated_date: '2026-12-23T00:13:24Z'
labels:
  - engine
  - tests
milestone: m-10
dependencies:
  - TASK-246
references:
  - docs/third_party_modules.md
priority: high
type: feature
ordinal: 255000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The new crate crates/orb-modules, its part without WebAssembly: what a module folder contains and
whether it is valid. Read docs/third_party_modules.md, sections 4, 6 and 7.2; they fix every key, limit and rule. task-246
decides the folder.

- Types for the manifest (module, ports, controls, meters, panel parts, presets) and one validator
  that collects every problem, in the style of `orb song check` (crates/orb-cli/src/ai_song).
- The SVG checks with an XML reader already in Cargo.lock (roxmltree, through usvg), before resvg.
- The scan of the folder, its order (mods::byte_order in crates/orb-cli/src/mods.rs) and the
  registry. The folder comes from --modules-dir, then ORB_MODULES_DIR, then the default.

No runtime dependency here: the wasmtime host is another task, behind a Cargo feature, so that the
web version can use the manifest without it. No UI.

The test module is acme.tapedelay: its manifest is in section 4.4 of the document and its three
drawings in 7.3. Commit it as a fixture with a placeholder dsp.wasm (this task does not run it).
Until now the drawings were only read against the rules.

In the SVG checks, url(...) counts everywhere it can appear: in any attribute and inside style.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 The example manifest of section 4.4 loads, and each rule of 4.1 to 4.3 has a test that breaks it
- [ ] #2 All problems of a file are reported together, each with its key, what was found and what was expected
- [ ] #3 panel.svg and parts are refused for every construct section 7.2 forbids, and paths outside parts/ are refused
- [ ] #4 The scan returns good and bad modules sorted by id, applies the limits of 6.4, and never panics on random bytes
- [ ] #5 Presets are read by the rules of section 4.5
- [ ] #6 docs/building.md lists ORB_MODULES_DIR
- [ ] #7 The example's panel.svg and its two parts pass the checks; url() to anything but #id is refused in attributes and inside style
- [ ] #8 panel.svg is optional: a manifest without it, with or without its parts, is valid; leaving out only some parts, or leaving out the parts with a panel.svg, is refused; a drawing named and missing is refused
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
The user, 2026-12-22: "si el modulo tiene skin propio se usa ese, en caso que el modulo no tenga skin se usan los predeterminados funcional con el boton de alternar skins" and "al igual que los knobs se usan knobs predeterminados en caso que el modulo no tenga knobs propietarios del mismo". docs/third_party_modules.md 7.1 has the rule: panel.svg and the knobs own art are optional and independent of each other.
<!-- SECTION:NOTES:END -->
