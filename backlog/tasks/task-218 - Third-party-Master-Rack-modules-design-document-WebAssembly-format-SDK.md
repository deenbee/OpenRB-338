---
id: TASK-218
title: 'Third-party Master Rack modules: design document (WebAssembly, format, SDK)'
status: To Do
assignee:
  - '@agent-complex'
created_date: '2026-12-17T23:21:17Z'
labels:
  - docs
  - engine
  - ui
milestone: m-10
dependencies:
  - TASK-217
  - TASK-208
references:
  - docs/modular_rack.md
  - crates/orb-engine/src/master_rack/modules.rs
priority: medium
type: docs
ordinal: 228000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why

The user decided in task-217 (2026-12-17) that Master Rack modules made by other developers run as WebAssembly in a sandbox, one folder per module. Before any code, a binding design document is needed, as docs/modular_rack.md was for m-9 (task-202). This task writes it and splits the work into tasks.

## Context

- task-217's description has the folder layout, the constraints and the reasons. Read it first.
- docs/modular_rack.md has the modular rack this builds on: module kinds, `RackModule` and static dispatch over fixed pools, instance keys (task-205), `.rbr` version 3 (task-206), latency compensation (task-213, 2048-sample lines), CV cables (task-205), and the module column (task-207).
- The built-in modules stay compiled into orb-engine, and the default patch stays bit-for-bit equal (master_rack/equivalence.rs, corpus_golden).
- The audio thread allocates nothing (orb-player no_alloc).
- Engine code follows the numeric rules of AGENTS.md. A module's own DSP is outside the bit-exact contract, but orb's side of the call (buffers, gain, latency) is not.

## What the document must settle

1. **Runtime.** Which WebAssembly runtime to embed (for example wasmtime or wasmer), measured on the six targets of scripts/package.sh:
   - its size in the app;
   - how fast modules compile and start (ahead-of-time or cached);
   - its cost per 64-sample block against a built-in module of the same work.
2. **Audio thread.**
   - Calls without allocation or locks on the audio thread, and the module's memory fixed at load.
   - What happens when a module traps (it is muted and bypassed, and the user is told) or runs too long (a time budget).
   - Denormals.
3. **ABI.** The interface between orb and a module:
   - `init(sample_rate, max_block)`, `process`, `reset`, set control, report meters;
   - ports (audio in/out, stereo), declared latency, a key or sidechain input if any, CV targets;
   - the ABI version and how it evolves.
4. **Manifest** (`module.toml`):
   - id `vendor.name`, version, author, license;
   - controls with keys, ranges, units, defaults and steps;
   - ports and latency;
   - the panel layout and its parts in `panel.svg`;
   - how it is validated, and what a bad manifest does.
5. **Keys and files.**
   - Instance keys `vendor.name#n.control`, and how they live beside the frozen built-in keys.
   - What `.rbr` stores for a third-party module: its id, version and settings.
   - A file whose module is missing or has another version: the module passes audio through, its data is kept, and the user is told.
6. **Where modules live and how they load.**
   - The modules folder and its `ORB_*` variable.
   - Scanning at start.
   - Showing third-party modules in the module column.
   - Limits on copies, and how third-party modules count in the 24.
7. **Panel.** How `panel.svg` and the manifest become a plate: front and back, jacks, and sharpness at every zoom (task-209 helpers).
8. **Security.** What a module can reach: no files, network or clock beyond what the ABI gives. Bounds on memory and size.
9. **SDK and tools.**
   - The `orb-module-sdk` crate, a module interface and a macro.
   - A template.
   - `orb module new`, `orb module check` and `orb module pack`. `check` verifies that the module loads, allocates nothing in `process`, declares its latency truthfully and passes audio cleanly.
   - An example module in the repository.
10. **Render and export.** `orb render` and `compare` with third-party modules, and the export protocol.
11. **Tasks.** Split m-10 into tasks, each with acceptance criteria, labels, priority and dependencies. A point the document cannot settle becomes a `Decide:` task for the user.

## Out of scope

- Native libraries and source-only modules (task-217 rejected them).
- A module store or downloads.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 docs/third_party_modules.md settles points 1 to 10 of the description, with measurements for the runtime choice
- [ ] #2 The runtime is measured on the six targets: size, start time and cost per 64-sample block against a built-in module
- [ ] #3 The ABI, the manifest and the .rbr storage are specified so that an outside developer can build a module from the document alone
- [ ] #4 m-10 is split into tasks with acceptance criteria, labels, priority and dependencies; open points are Decide tasks for the user
<!-- AC:END -->
