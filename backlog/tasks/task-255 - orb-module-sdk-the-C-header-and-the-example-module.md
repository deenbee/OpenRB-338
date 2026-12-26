---
id: TASK-255
title: orb-module-sdk, the C header and the example module
status: To Do
assignee:
  - '@agent-complex'
created_date: '2026-12-22T00:53:04Z'
updated_date: '2026-12-26T16:52:26Z'
labels:
  - tools
  - docs
  - tests
milestone: m-10
dependencies:
  - TASK-245
  - TASK-249
references:
  - docs/third_party_modules.md
priority: medium
type: feature
ordinal: 262000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
What a developer uses to write a module in Rust: docs/third_party_modules.md, section 9.1. The contract is section 3 of that
document; the SDK only makes it comfortable.

- crates/orb-module-sdk (no run-time dependencies) and its macro crate, the helpers listed there, and
  a panic hook that leaves the text in `message`.
- examples/modules/acme.tapedelay, out of the main workspace so that `cargo test` needs no wasm target;
  CI installs the target and builds it.
- Publishing on crates.io is the user's step: do not publish.

The example's manifest and drawings start from sections 4.4 and 7.3 of the document (panel.svg and the two
files of the TONE knob); finish them and look at them in the app or with resvg. Bulk memory is
allowed and is on by default for wasm32-unknown-unknown, so no compiler flag is needed. DelayLine
clears lazily because orb_reset has fuel for about 2 MB of clearing.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 A module without unsafe code builds from the SDK for wasm32-unknown-unknown and passes the host's checks
- [ ] #2 The macro makes Controls, Changed and Meters from module.toml, and a bad manifest is a compile error that names the key
- [ ] #3 The example acme.tapedelay sounds as section 3.6's module within 1e-9, and has a panel, two presets and a LICENSE
- [ ] #4 orb_module.h compiles as C, and its sizes and offsets are checked against the Rust layout
- [ ] #5 cargo test of a module runs natively with test::Host, and CI builds and checks the example
- [ ] #6 The license decided in task-245 is in the three pieces and in the README
- [ ] #7 A second, minimal example without panel.svg, parts or own knobs builds, and shows that a module needs no drawing
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
The user, 2026-12-22: "si el modulo tiene skin propio se usa ese, en caso que el modulo no tenga skin se usan los predeterminados funcional con el boton de alternar skins" and "al igual que los knobs se usan knobs predeterminados en caso que el modulo no tenga knobs propietarios del mismo". docs/third_party_modules.md 7.1 has the rule: panel.svg and the knobs own art are optional and independent of each other.

2026-12-26: task-245 is decided, GPL-3.0-only for the SDK, the C header and the example; the README asks that all modules be free software (docs/third_party_modules.md 9.4).
<!-- SECTION:NOTES:END -->
