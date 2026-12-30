---
id: TASK-255
title: orb-module-sdk, the C header and the example module
status: Done
assignee:
  - '@agent-complex'
created_date: '2026-12-22T00:53:04Z'
updated_date: '2026-12-30T21:00:35Z'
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
- [x] #1 A module without unsafe code builds from the SDK for wasm32-unknown-unknown and passes the host's checks
- [x] #2 The macro makes Controls, Changed and Meters from module.toml, and a bad manifest is a compile error that names the key
- [x] #3 The example acme.tapedelay sounds as section 3.6's module within 1e-9, and has a panel, two presets and a LICENSE
- [x] #4 orb_module.h compiles as C, and its sizes and offsets are checked against the Rust layout
- [x] #5 cargo test of a module runs natively with test::Host, and CI builds and checks the example
- [x] #6 The license decided in task-245 is in the three pieces and in the README
- [x] #7 A second, minimal example without panel.svg, parts or own knobs builds, and shows that a module needs no drawing
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. crates/orb-module-sdk-macros: orb_module!, a proc macro without syn or quote. It reads module.toml with orb_modules::parse_manifest (orb-modules without its feature host: toml and roxmltree), so the rules are the app's own; each problem becomes a compile_error! that names the key. It also checks the drawings with orb_modules::check_svg.
2. crates/orb-module-sdk: Module, Init, Error, Io, the helpers (Smooth, OnePole, Biquad, DelayLine, flush, db_to_gain), the ABI side with Cell and atomic buffers (so no unsafe block; only the exports' #[unsafe(no_mangle)]), the panic hook, test::Host, include/orb_module.h, README.md.
3. examples/modules/acme.tapedelay (3.6 with the SDK, panel, knob art, two presets, LICENSE) and acme.tremolo (no drawing), each its own workspace.
4. Tests: SDK natively; the header compiled by the C compiler (cc as a dev-dependency) against the Rust layout; crates/orb-modules/tests/sdk.rs (feature host) builds both examples and the README's module for wasm32, loads them with the host, compares the tape delay with 3.6's dsp.wasm within 1e-9, and tests a panic's text and a bad manifest. It skips with a message without the wasm target.
5. CI: install the target, build, clippy, fmt and test the examples.
6. Pictures with resvg at 0.75x and a large zoom. Docs: third_party_modules.md 9.1 and 7.3, docs/rack/README.md, building.md, AGENTS.md.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
The user, 2026-12-22: "si el modulo tiene skin propio se usa ese, en caso que el modulo no tenga skin se usan los predeterminados funcional con el boton de alternar skins" and "al igual que los knobs se usan knobs predeterminados en caso que el modulo no tenga knobs propietarios del mismo". docs/third_party_modules.md 7.1 has the rule: panel.svg and the knobs own art are optional and independent of each other.

2026-12-26: task-245 is decided, GPL-3.0-only for the SDK, the C header and the example; the README asks that all modules be free software (docs/third_party_modules.md 9.4).

Branch: worktree-agent-a5576fff919c39fbd (base 263c9e8 plus the staged patch of tasks 249, 276, 283 and 284; no commit, by the user's order of 2026-12-26).

Design choices made while building:
- The macro uses orb_modules::parse_manifest and check_svg (orb-modules without the feature host), so there is one set of rules and no test has to compare two. It has no syn, quote or proc-macro2 of its own: the code is made as text. Its crates run in the compiler only.
- The SDK has no unsafe block: `#![forbid(unsafe_code)]`. What orb writes between the calls are Cells (heap, in a thread_local of the module) and static atomics (layout, message). Each block's samples are copied to plain slices for the module. The only unsafe thing is the attribute #[unsafe(no_mangle)] of the six exports, written by the macro, for WebAssembly only. Both examples say #![forbid(unsafe_code)] themselves.
- No path of the computer gets into dsp.wasm: the SDK's functions do not panic, so only `src\lib.rs`, /rustc/... and /rust/deps/... are in the file. crates/orb-modules/tests/sdk.rs checks it.
- DelayLine keeps f32, as 3.6 does, because f64 storage would differ from 3.6 by the rounding (6e-8). Smooth::with_rate(0.0005) and the same order of operations give the same samples.
- README tried by hand from an empty folder (cargo new, the three files, cargo test, the build), with --offline and a copy of the repository in place of the clone. Found there: outside the repository the developer's own default toolchain is used, so the target must be installed for that one; the README says what the error means.
- The drawings of acme.tapedelay are new (a tape loop around the meter, with two rollers and three heads). The first try had discs of radius 32 around the knobs, not concentric with them, because a knob is drawn 15 units above the center of its part (CELL and KNOB_SIZE of masterrack.rs); now they are concentric and inside the tick marks. The pictures were made with resvg 0.45.1, the app's version, by a throwaway program: the module's own files, the rack's knob and plate art, and a redrawn plate, texts, ticks and switches. They are not the app's front, which is task-253.
- Publishing on crates.io would need orb-modules and orb-engine there too (an optional dependency counts), or the manifest's reader as a crate of its own. Recommendation: the second, when the user wants to publish. Until then a path to a clone, as the README says.

Evidence per criterion:
#1 sdk.rs builds both examples (#![forbid(unsafe_code)]) for wasm32-unknown-unknown and Host::load takes them.
#2 expand.rs tests; the_readme_is_true: 'error: module.toml: control[0].max: found 0.0; expected more than min' from cargo.
#3 the_tape_delay_is_the_documents: largest difference 1.2e-24; panel, Dub and Slapback, LICENSE checked.
#4 tests/header.rs, C and C++, MSVC and gcc.
#5 both examples' cargo test through test::Host; ci.yml has the steps (not run yet: nothing was pushed).
#6 GPL-3.0-only in the SDK (Cargo.toml, LICENSE, lib.rs), the header, both examples and the README.
#7 the_tremolo_needs_no_drawing: no part, height or art, no problem.

Review round 1 (send back), 2026-12-30:
- Blocking, fixed: the macro named only module.toml to cargo, so a changed drawing was not checked again. expand.rs now writes an include_bytes! for each file it read: the manifest, panel.svg if there is one, and each knob drawing once. the_readme_is_true (sdk.rs, the_drawings_are_checked_again) makes each of three drawings bad after a good build and good again, adds one that was missing, and removes one. With the old tracking put back for a moment that test fails.
- What is left: a panel.svg added after a good build, with no other change. include_bytes! cannot name a file that is not there, and stable Rust has no tracking of folders. It is checked with the next change of the manifest or the code, and by the app in any case. The README, the macro text and 9.1 of the document say it. A knob drawing that is missing cannot go stale: it is an error, and cargo runs a failed build again.
- expand.rs looks at the size before it reads, for the manifest and the drawings (and reads one byte more than allowed at most, for a file that grows).
- Meters: a reset no longer sets them to 0 in the SDK. So test::Host shows what orb sees: a value stays until the module sets it again. Asserted in tests/module.rs. tapedelay is 27,274 bytes instead of 27,285.
- README: latency, samples beyond f32::MAX, the backticks of the error for core, what run_blocks does, what orb does with the labels. Document 9.1: the line number of the panic is gone. LICENSE in orb-module-sdk-macros. The header of acme.tremolo says that it goes on while the song is stopped.
- Evidence of #5, stated again: the native half is run (both examples pass through test::Host). Its CI half is OPEN until a push: the steps are in ci.yml and have never run, because nothing has been pushed.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Developers can write, test, listen to and build a Master Rack module in Rust. Branch worktree-agent-a5576fff919c39fbd, uncommitted by the user's order (base 263c9e8 plus base_1.patch).

- crates/orb-module-sdk (no run-time dependency, no unsafe block) and crates/orb-module-sdk-macros (orb_module!, with the app's own manifest and drawing checks, run again when the manifest or a drawing changes), include/orb_module.h, README.md from an empty folder to a module that sounds.
- examples/modules/acme.tapedelay (27,274 bytes of dsp.wasm; own panel, TONE knob, presets Dub and Slapback) and acme.tremolo (33,394 bytes; no drawing).
- The tape delay equals 3.6's dsp.wasm to 1.2e-24 over 400,000 frames with blocks of 32 and mixed blocks, six control settings and FREEZE.
- Tests on x86_64 Windows: SDK and macros 21 pass (doctests included), the header with MSVC and with gcc as C and C++; orb-modules with host 69 pass, 2 ignored as before, 4 of them new (sdk.rs builds the examples and the README's module for wasm32, loads them, tests a panic's text, errors, a bad manifest and changed drawings); the examples' own 3 and 2; workspace test --no-run, clippy -D warnings (workspace, host, SDK for wasm32, both examples) and nightly fmt clean.
- OPEN until a push: the CI half of criterion 5. The steps are in ci.yml and have never run.
- Known limit: a panel.svg added after a good build is checked with the next change of the manifest or the code.
- Not verified: Linux and macOS, a module in C, and the module fronts in the app (task-253). The app does not play third-party modules yet.
<!-- SECTION:FINAL_SUMMARY:END -->
