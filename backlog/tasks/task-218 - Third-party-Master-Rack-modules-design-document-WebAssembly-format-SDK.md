---
id: TASK-218
title: 'Third-party Master Rack modules: design document (WebAssembly, format, SDK)'
status: To Do
assignee:
  - '@agent-complex'
created_date: '2026-12-17T23:21:17Z'
updated_date: '2026-12-22T23:56:44Z'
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
- [x] #1 docs/third_party_modules.md settles points 1 to 10 of the description, with measurements for the runtime choice
- [ ] #2 The runtime is measured on the six targets: size, start time and cost per 64-sample block against a built-in module
- [x] #3 The ABI, the manifest and the .rbr storage are specified so that an outside developer can build a module from the document alone
- [x] #4 m-10 is split into tasks with acceptance criteria, labels, priority and dependencies; open points are Decide tasks for the user
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. Read the rack, player, export and panel code as it is at 50e7053 and note what changed since the task was written (.rbr v4, SUB CLEAN in ORB-EQ1).
2. Throwaway benchmark outside the repository (scratchpad wasm_bench): the DSP of ORB-EQ1 (12 biquads per channel, f64) as one Rust crate, run natively and as wasm32 in wasmtime (Cranelift, Pulley), wasmer (Cranelift) and wasmi; size over a baseline binary with the dist profile, compile, serialized load and instantiate time, median and p99 per block, allocations per call, trap, endless loop under fuel and epochs, denormals. Compare with orb's own ORB-EQ1 through MasterRack.
3. For the five targets that cannot run here: code generation for them from this machine, the runtimes' documented support tiers, macOS signing limits. Label measured / built / documented. What is missing goes to a CI task; AC #2 stays open unless it is really met.
4. Write docs/third_party_modules.md (points 1 to 10), then the Decide tasks and the implementation tasks of m-10 with dependencies.
5. Check the document against the code and the manifest example against its own rules; one commit.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-a41db05d1e0effce2 (base main 50e7053).

**Outcome.** docs/third_party_modules.md settles points 1 to 10. m-10 is split into task-244 to
task-257, three of them Decide tasks for the user (244 runtime and size, 245 SDK license, 246
folder and column).

**Criterion 2 is NOT met.** Only x86_64 Windows was measured. For the other five targets there is no
size, start time or cost: only wasmtime's documented support tiers and the fact that Cranelift
52.0.0 generated code for each one here. task-247 measures the six on CI's native runners, and
task-249 (the host) waits for it.

**Changed since this task was written**: .rbr is version 4 (task-235), so modules are version 5; SUB
CLEAN is inside ORB-EQ1; `orb render`, `play` and `compare` do not know the Master Rack at all.

**Benchmark** (outside the repository, temporary folder):
C:/Users/dnbst/AppData/Local/Temp/claude/s/312240598610/scratchpad/wasm_bench. build.sh and
build2.sh build it, rounds.sh runs the five rounds, summary.py makes the table from
results/rounds.txt, h_proto/run.sh builds and runs the ABI example. Ryzen 5 5600X, Rust 1.99.1,
dist profile. Median of five rounds [range], us per 64 stereo frames:

- native: EQ 2.35 [2.34-2.58], delay 1.18 [1.18-1.68]
- wasmtime 48.0.12, chosen settings: EQ 4.92 [2.62-5.01], delay 2.35 [1.39-2.37]; +11.9 MB
  stripped, +3.83 MB gzip; compile 75 ms [56-101], from a cwasm 0.14 ms, instance 0.22 ms
- wasmi 2.0.6 with fuel: EQ 52.2 [50.2-61.7], delay 14.9 [14.8-17.5]; +1.18 MB
- Pulley (wasmtime 52.0.0): EQ 250 [241-342], delay 79.9 [77.4-83.4]; +12.1 MB
- ORB-EQ1 with everything on in orb's rack: 1.7

No allocation while processing in any of them; a trap makes 3 allocator events; a million units of
fuel stop an endless loop in 0.08 ms [0.06-0.17], a 3 ms epoch deadline in 4.3 ms [4.1-55]. The
output hash is equal in all of them.

**How the timings were chosen.** A first full pass and then three rounds of native and the final
settings gave EQ medians in wasmtime of 4.82, 4.84 and 2.62, with compilers running in part of
the first pass. Because of that spread, the rule (five interleaved rounds, median of medians and
range, none dropped) was fixed before the five rounds were run, and the document uses only those.
The spread stayed: figures fall into two groups almost 2x apart. The cause was not found.

**Failed or corrected on the way**

- wasmer 7.6.0: Cranelift and Singlepass stop with compile_error! on Windows; its V8 backend downloads
  a binary, which was not allowed. No timings of it.
- NaN canonicalization was in the first design. It takes about twice the time, so it is off, and a
  NaN in the output is a fault instead.
- Compiled modules cached on disk were rejected: orb would run a tampered file as machine code.

**The ABI example** in 3.6 and the manifest in 4.4 are the same text as the files that were compiled
and run: the echo starts at frame 15435 (350 ms). The .rbr example of 5.2 parses as TOML. The SDK,
the commands, the panel rules and .rbr version 5 are designs that nothing has run.

No product code, Cargo.toml or Cargo.lock changed, so cargo test was not run.

**Review round 1: sent back on seven points; all addressed in the same commit.**

1. Section 1.1 now says that one full pass and three rounds (EQ medians 4.82, 4.84, 2.62) came
   before the five-round rule and are not in the tables, and that figures fall into two groups about
   2x apart with no cause found.
2. The row "fuel, no signal handlers" was the whole final configuration. Measured apart with
   isolate.sh, five rounds with the order rotating, on a quieter machine (EQ / delay, us): none
   2.43 [2.42-2.47] / 1.18; fuel 2.50 [2.49-2.50] / 1.35; fuel without signal handlers 2.62
   [2.61-2.62] / 1.39; the whole choice 2.62 [2.61-2.62] / 1.39 [1.39-2.39]. So signal handlers cost
   3 to 5 % and the memory settings nothing. The earlier text said "perhaps half as much again" for
   signal handlers: that was the noise of the first rounds, and it was wrong.
3. ORB-EQ1's 1.7 us (difference of rack calls) and the benchmark's EQ (2.35 us) are different code and
   methods: said in 1.2, 1.4 and task-244.
4. Many modules together: a new overload guard for the whole rack (2.3), live only, 200 ms of debt,
   stops the module that used the most time. It is a design, not run. In task-250, 251 and 253.
5. Bulk memory **is** charged by the byte in wasmtime 48.0.12, before the work: fill of 16 MiB
   16,777,221 units and 0.66 to 0.70 ms; overlapping copy 16,777,220 and 0.51 to 0.62 ms; with
   650,000 units both trap with nothing written. But fuel does not bound the clock in another way:
   the same 650,000 units took 0.14 ms in additions, 2.8 ms in square roots, 6 to 7 ms in refused
   memory.grow and 31 to 38 ms [10-64] in loads that miss the cache (h_bulk, three runs of 101
   calls). The guard of point 4 closes that.
6. Limits: a ResourceLimiter on the store, tried at the start, during and after orb_init. In 1.4 and
   task-249.
7. wasmer's LLVM crate also stops with compile_error! on Windows, and its V8 build has binaries for
   three of the six targets; the claim about V8's size had no evidence and is gone. The start
   function runs inside Instance::new, before _initialize, within the fuel (tried). SVG url(),
   message pointer, 1e-9 for block cutting, the drawings (now in 7.3), latency of a missing module
   (none, and no longer in the .rbr), USE, equal ids, budget wording, gzip sizes (results/sizes.txt,
   gzip 1.13 -9), and the sources and the "can be changed later" of task-244.

task-247 now lists exactly what to rebuild, with the source of the dsp crate in its notes.

New scripts beside the others: isolate.sh, h_bulk (results/isolate.txt, bulk.txt, sizes.txt).

After the interruption the diff was compared with the seven points and the raw outputs (bulk.txt, isolate.txt, sizes.txt) were found complete, so nothing was measured again. The fill of 16 MiB took 0.67 to 0.70 ms (0.66 above is a rounding slip). The build output and the binaries were deleted; the benchmark's sources and results stay.

**Review round 2: sent back on wording and rules; no new measurement.**

- B1. The overload guard of 2.3 is now pseudocode in whole nanoseconds, with what a call is, when the audio
  is counted (once per slice for the whole rack), when the times go back to 0 and what follows a
  stop. The three examples were computed by running the rule in a short script: one module of 40 ms
  is stopped in slice 6 at 236,371,885 ns; A 0.3, B 0.4, C 0.3 stops B in slice 727 at 200,197,702
  ns; one call of 3 s stops nothing. task-250 and task-251 test them.
- Found on the way: task-251 asked for a guard stop of an endless loop, which fuel stops first. Its
  module must return from each call; the criterion is rewritten.
- B2. 0.73 ms is the duration of 32 frames at 44,100 Hz, not a measurement: reworded.
- B3. Correction of round 1: "a quieter machine" and "the noise of the first rounds" had no evidence. The
  load was not recorded in isolate.sh, and why the choice took 2.62 us there and 4.92 before is not
  known. What differed: it ran later the same day, with only the four wasmtime rows, in rotating order.
- B4. Two kinds of fault (2.4). Export asks for a missing module and for one stopped by its own fault, not
  for a guard stop, which it plays (table in section 10). Own faults repeat between exports, not
  between live and export. Tasks 250, 251, 253 and 257 match.
- N1. A grow after orb_init is a warning in orb module check (9.3; note in task-256).
- N3. task-244 says that the current sizes are of a Windows build made on a Mac on 2026-10-28.
- Read together, 2.3, 2.4, 5.4 and 10 also needed: when a stopped module restarts, and what orb play does.

Exactly what isolate.sh recorded for B3: the number of rustc processes before and after each run (0 every time, as in rounds.txt), not the processor's total load, which only rounds.txt has.

**Review round 3: one contradiction and two wordings; no new measurement.**

- X1. orb render equals the app's export sample for sample when no module is missing or faults. In that
  case the app writes the file with a message and orb render fails with no file, on purpose; with
  --allow-missing-modules they are equal again. Section 10 and task-257 (description and criterion).
- N1. Where the user is told that a guard-stopped module plays in an export is only in the table of
  section 10 (on the plate, and when the export ends); 2.3 refers to it.
- N2. The 0.2 s and 0.7 s of 2.3 are real time while the debt builds: 6 slices of 40 ms are 0.24 s for 4.4 ms
  of audio, and 727 slices of 1.0 ms are 0.73 s for 0.53 s of audio.

Merged by @supervisor on 2026-12-22 after review (MERGE, round 4). Docs and backlog only. Stays To Do: criterion 2 (six targets) is not met, and the user has not said whether it closes before task-247 measures them.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
docs/third_party_modules.md is the design of third-party Master Rack modules: runtime, audio thread,
ABI 1.0, manifest, keys and .rbr version 5, folder, panel, security, SDK and tools, rendering. The
work is split into task-244 to task-257, with three decisions for the user (244, 245, 246).

Runtime recommended: wasmtime 48 LTS with Cranelift, fuel as the time budget. On x86_64 Windows it
adds 11.9 MB to a stripped binary (3.83 MB compressed) and an EQ takes 4.92 us [2.62-5.01] per 64
frames, against 2.35 native and 52.2 in the interpreter wasmi.

**Left in To Do on purpose**: criterion 2 asks for measurements on the six targets, and five of them
could not be run here. task-247 makes them in CI. The supervisor settles with the user whether this
task closes now or with task-247.

Checked: the ABI example compiled from the document's text and ran in wasmtime. No product code
changed; cargo test was not run. Branch worktree-agent-a41db05d1e0effce2, one commit.

Review round 1: a live overload guard for the whole rack (2.3), because fuel does not bound the clock
(one block's fuel ran for up to 64 ms). Bulk memory (charged by the byte) and each setting were
measured apart; in that later set the EQ takes 2.62 us [2.61-2.62], and why it differs from 4.92 is
not known. Review round 2: the guard's rule is exact, and guard stops and a module's own faults are
told apart, also before an export.
<!-- SECTION:FINAL_SUMMARY:END -->
