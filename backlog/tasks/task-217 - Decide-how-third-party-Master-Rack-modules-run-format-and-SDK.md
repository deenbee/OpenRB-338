---
id: TASK-217
title: 'Decide: how third-party Master Rack modules run (format and SDK)'
status: Done
assignee:
  - '@pingw33n'
created_date: '2026-12-17T23:19:53Z'
updated_date: '2026-12-17T23:21:27Z'
labels:
  - decision
  - engine
  - ui
milestone: m-10
dependencies: []
references:
  - docs/modular_rack.md
  - crates/orb-engine/src/master_rack/modules.rs
priority: medium
type: spike
ordinal: 227000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why

The user (2026-12-17) asked whether each Master Rack module could live in its own folder, with a format that lets other developers make new modules, like an SDK in the style of VCV Rack. The modular rack of m-9 (docs/modular_rack.md) is the base: module kinds, instance keys, the patch, CV cables, latency compensation. How a third-party module's code runs decides safety, speed and portability, so it is the user's decision before any design.

## Context

- Today every module kind is compiled into orb-engine: the `RackModule` trait with static dispatch per kind over fixed pools (`crates/orb-engine/src/master_rack/modules.rs`, `patch.rs`). The built-in modules stay compiled in, so the default patch stays bit-for-bit equal (master_rack/equivalence.rs, corpus_golden).
- The audio thread allocates nothing (orb-player no_alloc test). A module must prepare its memory when it is loaded, never while audio plays.
- Registry keys are frozen and only appended (`master_rack/params.rs`); instance keys look like `eq#2.band3.freq` (task-205). Third-party keys would carry the author's namespace, e.g. `acme.tapedelay#2.feedback`.
- `.rbr` version 3 names modules by kind (task-206). A file that names a module that is not installed must still open: that module passes audio through, its data stays in the file, and the user is told.
- A module declares its latency, and it joins the path compensation of task-213 (2048-sample lines today).
- Its controls are CV targets of the LFOs, like the built-in ones.
- The panel art is SVG, scalable like the rest of the rack (orb-ui-art).
- Proposed folder (the same for every option; only the DSP file changes):

```
modules/
  acme.tapedelay/
    module.toml   name, author, version, controls, inputs, outputs, latency
    panel.svg     the front
    dsp.wasm      the processing (or a native library, option B)
    presets/      optional
    LICENSE
```

## Options

A. **WebAssembly.** The module's DSP is compiled to WebAssembly and runs inside a sandboxed runtime embedded in orb (for example wasmtime).
- One file runs on Windows, macOS and Linux.
- A faulty module cannot crash the app or touch the user's files.
- It can be written in Rust, C, C++ or Faust.
- It is somewhat slower than native code, by an amount that depends on the module.
- orb has to embed a runtime, which makes the app bigger.

B. **Native libraries** (.dll, .so, .dylib) behind a C ABI, as VCV Rack does.
- Fastest.
- A faulty module crashes the app, and a malicious one can do anything on the user's machine.
- Developers have to build six targets.
- macOS signing gets in the way.

C. **Source only.** Modules are Rust crates compiled into the app.
- Simplest and safe.
- Not a plugin format: every new module needs a new build of orb.

The SDK is about the same for A and B:
- a Rust crate, `orb-module-sdk`, with the module interface: declare controls, ports and latency; `process` per block; a macro that packs it all;
- a template;
- `orb module new`, `orb module check` and `orb module pack`. `check` verifies that the module loads, allocates nothing while processing and declares its latency truthfully;
- a format document for outside developers.

The format is our own, not a copy of VCV Rack's.

## Recommendation

A, in the folder layout above, as milestone m-10 after m-9. It is the only option that lets users install third-party modules without risking the app or their machine, with one file for every platform.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 The user chose how a third-party module's code runs (A WebAssembly, B native libraries, C source only)
- [x] #2 A design task for m-10 exists, depends on this decision, and covers the folder layout, the manifest, the SDK and the orb module commands
<!-- AC:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Decided by @pingw33n on 2026-12-17: option A, WebAssembly. Third-party modules run as WebAssembly in a sandbox embedded in orb, one folder per module (module.toml, panel.svg, dsp.wasm, presets, LICENSE), with an orb-module-sdk crate and orb module new, check and pack commands. The built-in modules stay compiled in. The design is task-218.
<!-- SECTION:FINAL_SUMMARY:END -->
