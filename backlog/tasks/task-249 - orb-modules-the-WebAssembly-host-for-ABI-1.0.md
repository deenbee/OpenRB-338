---
id: TASK-249
title: 'orb-modules: the WebAssembly host for ABI 1.0'
status: To Do
assignee:
  - '@agent-complex'
created_date: '2026-12-22T00:52:26Z'
updated_date: '2026-12-26T17:40:01Z'
labels:
  - engine
  - tests
milestone: m-10
dependencies:
  - TASK-244
  - TASK-247
  - TASK-248
  - TASK-250
references:
  - docs/third_party_modules.md
priority: high
type: feature
ordinal: 256000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Runs dsp.wasm: the implementation of orb-engine's trait ExtModule (made in the engine task) over the
runtime decided in task-244, in crates/orb-modules behind a Cargo feature. The whole contract is
docs/third_party_modules.md, section 3; the settings are in 1.4, the budgets in 2.3 and the faults in 2.4.

- Loading runs on a worker thread: compile, memory with its limits, the calls in the order of 3.2,
  the checks of 3.4, and an error text for each failure.
- Compiled modules are kept in memory by the file's hash. Nothing compiled is written to disk (1.5).
- process() copies the inputs, the changed controls and the transport in, sets the fuel, calls, and
  copies the outputs and meters out, checking that every sample is finite. Never more than one
  instance per store.
- The unsafe code, if any, is in one file, with its reasons.
- The test modules are small .wat or Rust files built by the test, or committed as .wasm with their
  source. Tests need no network.

If the numbers of task-247 contradict a setting or a budget, change it here and in the document.

**Limits.** The memory (256 pages) and table (10,000 elements) limits are a wasmtime ResourceLimiter on
each store (section 1.4): over the limit at the start, the module is not loaded; while orb_init runs,
growing past it returns -1; afterwards every growth returns -1 and is not a fault. After orb_init the
worker touches every page once.

**Fuel** is wasmtime's default cost table, which charges bulk memory by the byte before doing the work.
Keep a test of that, because a later wasmtime could change it. The fuel is set before the module is
instantiated, so that it covers the start function too. No epochs: the overload guard of section
2.3 is in the engine and the player.

**The message** after a failed orb_init is read through a layout that was never checked: check both
places in 64 bits first (section 3.3).
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 The module of section 3.6, compiled from the document, loads and its echo comes back after 350 ms
- [ ] #2 Each check of section 3.4 has a test with a module that breaks it
- [ ] #3 Out-of-bounds access, unreachable, stack overflow, an endless loop, a negative return and a NaN each become a fault, and the process goes on
- [ ] #4 Processing allocates nothing, and a trap at most 4 allocator events, under a counting allocator
- [ ] #5 No signal or exception handler is installed, and orb-engine has no new dependency
- [ ] #6 The size of orb and of the app before and after is in the notes and docs/building.md
- [ ] #7 The same input in the same blocks gives the same bits twice; other blocks of 1 to 32 frames change no sample by more than 1e-9
- [ ] #8 Memory and table limits: a module over them at the start does not load, and growing after orb_init returns -1 without a fault or an allocation
- [ ] #9 A 16 MiB memory.fill or memory.copy in orb_process or orb_reset runs out of fuel before it writes
- [ ] #10 A start function that never ends fails the load, and it runs before _initialize
- [ ] #11 A failed orb_init with a layout or message pointer outside the memory shows the number and does not panic
- [ ] #12 Through a third-party slot of the rack, with a counting allocator on the audio thread: a wasmtime trap makes at most 4 allocator events in the faulting call and 0 in every call after it (docs/third_party_modules.md 2.4)
<!-- AC:END -->
