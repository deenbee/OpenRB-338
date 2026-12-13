---
id: TASK-203
title: 'Master Rack engine: each unit as a module, default patch sample-equal'
status: Done
assignee:
  - '@agent-complex'
created_date: '2026-12-12T22:41:36Z'
updated_date: '2026-12-13T17:16:47Z'
labels:
  - engine
milestone: m-9
dependencies:
  - TASK-202
  - TASK-212
references:
  - docs/modular_rack.md
  - crates/orb-engine/src/master_rack.rs
priority: high
type: feature
ordinal: 217000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why

The modular rack (m-9, task-201) needs each Master Rack unit to be a self-contained module that the engine can run in any order. Today all units live in one per-sample loop (`MasterRack::run` in `crates/orb-engine/src/master_rack.rs`). This task splits that loop into modules and runs them as a fixed default patch, without changing a single output sample, so the graph work (task-204) starts from modules that are already proven equal.

## Context

- The design is `docs/modular_rack.md` (task-202): follow its module model (section 1) and fixed modules (section 2).
- Today's order and behaviour: docs/master_rack.md section 3; smoothing per sample, meters through `Acc`, `delay_paths()`, the sidechain key delayed before ORB-ClassComp, CV through the effective settings copy every 32 samples (section 3c).
- Engine rules (AGENTS.md): f64 inside, f32 where stored, no FMA, keep operand order; the audio thread allocates nothing.

## Scope

- One module per unit as the design names them, each owning its state and smoothing.
- The rack runs the default patch (today's order) through the module interface.
- No graph, no instances, no UI or format change yet.

## From the design (task-202)

- docs/modular_rack.md section 1.4 lists the rules that keep the split sample-equal (smoothers step every sample even when a unit is off, priming per module, the limiter feeds its delay line even off, idempotent per-slice setup, filters per module, f64 between modules, the two branches of process_stereo_keyed unchanged).
- The input plate depends on task-212 (Decide): with option A (recommended) the input trim goes to MASTER IN and SUB CLEAN and STEREO are separate modules; with option B one dual module.
- The equivalence test (section 9) compares with a frozen, self-contained copy of today's processor (main e4fcb4f) in a test-only module master_rack/legacy/, over 200 seeded scenarios, bit for bit on samples and meters.
- orb-player's tests/no_alloc.rs does not send Command::MasterRack today (the rack stays in bypass there): this task adds it with the rack active (section 6.6).
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Every audio unit of the rack is a module as docs/modular_rack.md defines it, owning its state, smoothing and meters
- [x] #2 A test renders the default patch against a frozen self-contained copy of today's fixed chain (docs/modular_rack.md section 9: seeded scenarios over every unit, CV cables, the sidechain key, call sizes and the export path), and every sample and meter is equal bit for bit
- [x] #3 All existing master_rack tests pass unchanged; corpus_golden passes in release; orb-player's no_alloc test passes
- [x] #4 orb-player's no_alloc test runs with the rack active (every unit on and a CV cable) and sends Command::MasterRack while playing
- [x] #5 docs/master_rack.md section 3 and docs/modular_rack.md describe the module split
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. Frozen copy: git show e4fcb4f of master_rack.rs and master_rack/{classcomp,lfo,params,rotary}.rs into crates/orb-engine/src/master_rack/legacy/ (mod.rs + submodules, #[cfg(test)], their own settings types and registry, no use of the live rack code; tests modules dropped; allow(dead_code, unused_imports)).
2. Module split in a new crates/orb-engine/src/master_rack/modules.rs: trait RackModule (INPUTS, OUTPUTS, LATENCY, in_path, reset, set_filters, process over a SliceCtx of up to SLICE = LFO_BLOCK = 32 samples with f64 StereoBuf ports and a ModuleAcc), one struct per unit: LfoModule, SubCleanModule, EqModule, StereoModule, VinylModule, BitcrushModule, RotaryModule, SaturationModule, CompressorModule, ClassCompModule (with the key line), LimiterModule; fixed MasterInModule (trim, IN peak) and MetersModule (OUT peak, RMS sums, LUFS, correlation). Each owns its state, smoothers (stepped every sample even off), priming, and the filters_for of its own parameters. ModuleKind and DEFAULT_PATCH (today's order).
3. MasterRack::run becomes: per slice of up to 32 samples, MASTER IN, the default patch dispatched by a match on ModuleKind (ping-pong f64 buffers), METERS, MASTER OUT (the f32 store). process_stereo_keyed's two branches, control_block (LFO in LfoModule), delay_paths and latency_samples (via in_path/LATENCY), reset (per module, coefficients kept as today) keep their behaviour. Public API unchanged.
4. Equivalence test master_rack/equivalence.rs: xorshift-seeded 200 scenarios of 3 s (every registry control random, all units on in half, 0-17 random CV cables incl. vinyl/rotary/limiter ON, KEY MIX/808/909 with synthetic key buses, transport playing/stopped, two tempos, call sizes 1024/333/4096, settings changes between calls, reset) plus the export path (f32 and i16 keyed), bit for bit on samples, every MasterRackMeters field and latency_samples. Settings converted through the registry keys, checked by equal Debug forms.
5. orb-player tests/no_alloc.rs: Command::MasterRack with every unit on and a CV cable while playing, then a second one.
6. Docs: master_rack.md section 3, modular_rack.md (what task-203 implemented and any deviation). Tests: cargo test, corpus_golden release, clippy, nightly fmt.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-a71baca69224eb39e (worktree .claude/worktrees/agent-a71baca69224eb39e, based on main 223ea5f; crates/ unchanged since e4fcb4f, so today's code is the frozen reference).

Work notes:
- Frozen copy: git show e4fcb4f:crates/orb-engine/src/master_rack.rs > master_rack/legacy/mod.rs, and classcomp/lfo/params/rotary.rs alike (git diff --stat e4fcb4f HEAD -- crates/ was empty, so HEAD's code is the frozen one). Edits only: a header comment, the three cfg(test) mod tests lines removed. Declared in master_rack.rs as #[cfg(test)] #[allow(dead_code, unused_imports)] mod legacy. It references crate::seq::TEMPO_STEP and crate::song (not rack code).
- Modules in master_rack/modules.rs: trait RackModule (INPUTS, OUTPUTS, LATENCY, in_path, reset, set_filters, process), SliceCtx {n, transport_playing, smooth_k, paths, key, key_delay}, ModuleAcc {max}, StereoBuf [[f64; 32]; 2], ModuleKind (11 movable kinds), DEFAULT_PATCH. MasterRack holds one of each plus MasterInModule and MetersModule; run() goes in slices of SLICE = 32 with two ping-pong f64 buffers, dispatching by match; MASTER OUT stores the f32. control_block, the two branches of process_stereo_keyed and the public API are unchanged.
- Per-slice setup checked idempotent by reading: Vinyl::set_cartridge (coefficients only), Rotary::prepare (set_xover only when xover moved; primes once), sat primed=false while off, vinyl/rotary was_on resets, VinylParams/RotaryParams/ClassCompParams/Shaper are pure. Smoothers are independent, so stepping each in its module gives the same sequence. Meter accumulators: each scalar is written by one unit only, in sample order, so per-module accumulation is the same sequence.
- reset() keeps filter coefficients (as MasterRack::reset always did); the trait's default *self = Default serves modules without filters. Deviation recorded in docs/modular_rack.md 1.3.
- Equivalence test master_rack/equivalence.rs: 200 seeded scenarios x 3 s and 40 export cases, run over all cores (12): all equal bit for bit, 22 s in debug. Settings converted to the frozen type through the registry keys (Param::get/set) and cables by key, asserted by equal Debug forms (also a separate test over 200 random settings).
- Sensitivity check: mutating CompressorModule's mix line to (1-mix)*l + (mix*l)*gain made the test fail (seed 110 call 7, sample 3717 differs by one ulp); reverted. (A first mutation 0.5*((l-r)*w) was exact, a power of two, and did not fail: as expected.)
- First build of the worktree took about 5 min (whole workspace).

Results:
- cargo test (workspace, debug): 887 passed, 0 failed, 9 ignored (the ignored and skipped tests need ORB_CD_ISO and the like). orb-engine master_rack lib tests: 90 pass in release (the 43+ existing rack tests and params/lfo tests unchanged, plus the 4 new equivalence tests).
- cargo test --release -p orb-engine --test corpus_golden: 4 passed (diag, app at fitted N, shipped): the bypass is untouched.
- orb-player tests/no_alloc.rs the_callback_does_not_allocate: passes with Command::MasterRack (every unit on, LFO1 and LFO2 on, cables eq.band3.gain_db and limiter.enabled, then rotary.drive with the limiter cable out and vinyl.wow moved, then no cable), asserting the rack's meters show output and a CV meter.
- cargo clippy --all-targets -D warnings clean (the frozen copy needed clippy::wrong_self_convention allowed: to_norm/from_norm were exempt as public API where they came from); cargo +nightly fmt --all --check clean.
- No rebase needed: main is still 223ea5f.

Review round 1 (send back) and fixes:
1. Commit message gets 'Decision: task-212' (option A applied).
2. MasterRackMeters::modules (design 1.5) is not built yet: recorded as a deviation in docs/modular_rack.md 1.3 'Implementado en task-203'; task-204 had no AC for it, so an AC was added to task-204 (per-instance meters in MasterRackMeters::modules, legacy fields from the lowest instance).
3. Empty calls: the fixed chain's run primed every smoother, reset vinyl/rotary on enable and cleared the saturation priming before its loop, so a 0-frame call (unpatched branch) changed state. MasterRack::run now always runs at least one slice (a 0-sample slice primes and does each module's setup). The equivalence test's call generator now makes empty calls (the first call in a tenth of the scenarios, then 3 %), always followed by new settings. Probe: with an early return for n == 0 the test fails (seed 141 call 3, sample 0: 0.022602927 vs 0.007034688); with the fix all 200 scenarios pass.

Round 1 results: cargo test 887 pass / 0 fail / 9 ignored; corpus_golden release 4 pass; clippy -D warnings and nightly fmt clean; main still 223ea5f (no rebase). Commit amended.

Review round 2 (send back): task-203's commit must not edit task-204's file (another task's file). The task-204 change was reverted to bf98e4c's version (unchanged from main) and docs/modular_rack.md 1.3 now says the supervisor adds the AC to task-204. AC text for the supervisor to add to task-204 after the merge (backlog task edit task-204 --ac "..."):
MasterRackMeters::modules publishes each module instance's meters (GR of the compressor, ORB-ClassComp and limiter, the bitcrusher's peak, the vinyl and rotary turns, each LFO's outputs and cv), and the legacy fields are filled from the lowest-numbered instance present (docs/modular_rack.md 1.5; deferred from task-203)
No code change in round 2, no test rerun.
<!-- SECTION:NOTES:END -->

## Comments

<!-- COMMENTS:BEGIN -->
author: @supervisor
created: 2026-12-13T17:16:47Z

---

Merged by @supervisor on 2026-12-13 after review rounds 1 (missing Decision line, undocumented per-module meters deviation, zero-length call), 2 (the commit edited task-204's file; removed) and 3 (merge verdict on 83e5fba). Based on main 223ea5f. Supervisor run on 0e118a1, whose code is identical to 83e5fba: cargo test 887 passed, 0 failed; corpus_golden (release) 4 passed; clippy and nightly fmt clean. The per-instance meters AC is added to task-204 by the supervisor after the merge.

---
<!-- COMMENTS:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Each Master Rack unit is now a module (crates/orb-engine/src/master_rack/modules.rs): the trait RackModule (ports, LATENCY, in_path, reset, set_filters, process over slices of up to SLICE = 32 samples with f64 StereoBuf ports), the movable LfoModule, SubCleanModule, EqModule, StereoModule, VinylModule, BitcrushModule, RotaryModule, SaturationModule, CompressorModule, ClassCompModule (with the key line) and LimiterModule, and the fixed MasterInModule (input trim, IN peak; task-212 option A) and MetersModule. MasterRack::run runs DEFAULT_PATCH (today's order) by a match on ModuleKind between MASTER IN, METERS and MASTER OUT; the public API, control_block and the two branches of process_stereo_keyed are unchanged. A frozen copy of main e4fcb4f's fixed chain (master_rack/legacy/, test only, its own settings and registry) is compared bit for bit by master_rack/equivalence.rs: 200 seeded scenarios of 3 s (all controls random, all units on in half, 0-17 random CV cables incl. delaying ONs, KEY MIX/808/909 with synthetic buses whole/short/absent, transport and two tempos, call sizes 1024/333/4096 or mixed, settings changes, resets) and 40 export cases (f32 and i16): every sample, every meter field and the latency equal; a one-ulp mutation is caught. orb-player's no_alloc now runs with the rack active and CV cables. Docs: master_rack.md section 3, modular_rack.md 1.3 (what was built, deviations: reset keeps coefficients, SliceCtx carries paths/key/key_delay, ModuleAcc {max}, one module per kind until task-204). Tests: cargo test 887 pass / 0 fail / 9 ignored; corpus_golden release 4 pass; clippy and nightly fmt clean. Branch worktree-agent-a71baca69224eb39e, one commit.
<!-- SECTION:FINAL_SUMMARY:END -->
