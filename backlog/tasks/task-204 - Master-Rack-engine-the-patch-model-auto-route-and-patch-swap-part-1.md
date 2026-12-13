---
id: TASK-204
title: 'Master Rack engine: the patch model, auto-route and patch swap (part 1)'
status: Done
assignee:
  - '@agent-complex'
created_date: '2026-12-12T22:41:41Z'
updated_date: '2026-12-14T00:23:41Z'
labels:
  - engine
  - player
milestone: m-9
dependencies:
  - TASK-203
references:
  - docs/modular_rack.md
  - crates/orb-engine/src/master_rack.rs
  - crates/orb-player/src/lib.rs
priority: high
type: feature
ordinal: 218000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why

With the units as modules (task-203), the engine needs the patch itself: which modules are in the rack, in which order, and how audio flows between them, as decided in task-201 (several copies with a limit, auto-route plus hand cables, splitter and mixer, fixed MASTER IN / meters / MASTER OUT).

## Context

- Design: `docs/modular_rack.md` (task-202), sections 3 to 6 and 9.
- Limits: 4 copies per module kind, 24 modules in total; memory reserved up front; the audio thread never allocates (orb-player `no_alloc` test).
- Latency: today `delay_paths()` and the sidechain key delay keep the timeline fixed; the export compensates `latency_samples`. With free routing, parallel paths that join must be aligned.
- Instance keys in the registry are task-205; here instances may be addressed by index only.

## Scope

- Patch model in orb-engine: module instances, audio cables, CV cables per instance, the run order (topological), refusal of a cycle, auto-route operations (insert, move, remove) as engine-side functions the UI will call.
- The splitter and the 4-channel mixer modules.
- Per-path latency compensation and the total latency for the export; the sidechain key routed from MASTER IN to every ORB-ClassComp instance.
- Building the run plan off the audio thread and swapping it in without allocation or locks, as the design states.

## From the design (task-202)

- Settings: RackSettings { active, banks: [MasterRackSettings; 4], patch: RackPatch, cv } (docs/modular_rack.md 3.1); active and cables leave MasterRackSettings, which becomes one bank.
- One cable per input and one per output; fan-out only through the splitter (3.3). MASTER OUT without a cable is silence (2.2). Auto-route rules: section 4 (no auto flag on cables).
- The mixer: 4 stereo inputs with LEVEL (-60 off to +6 dB) and balance PAN, an exact sum at defaults; its registry keys mixer.chN.level_db and mixer.chN.pan are appended to the frozen list here (1.5).
- Latency: section 5 (L_in, A, d, L_out; computed on the audio thread per slice from fixed arrays; compensation lines of 2048 samples for the mixer inputs and the ClassComp key).
- Real time: Command::MasterRack(Box<RackUpdate>) carries settings and a RunPlan compiled off the audio thread; a topology change ducks the output 2 x 64 samples, a settings change does not; one extra garbage slot is kept while a swap is pending; state lives per (kind, instance) slot (section 6). The rack's memory (under 1 MB) is reserved at creation, built on the heap, not the stack (6.5).

## Split (2026-12-13, at the user's request)

The user asked to split the original task-204 into two smaller tasks, each with its own commit, review and merge. This task is **part 1: the patch model and the series graph**: RackSettings with the per-instance banks, the instance limits, auto-route (insert, move, remove), hand cables with one cable per port and cycle refusal, the run plan in topological order, the per-instance meters, the real-time patch swap (the RunPlan compiled off the audio thread, the duck on a topology change, every command replacing the pending one), and the sidechain key and the export latency kept right for any patch without parallel paths. **task-213 (part 2)** adds the splitter, the 4-channel mixer and the latency compensation where parallel paths join. Leave the splitter and mixer kinds out (or present but not insertable) here.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 A patch holds up to 4 instances per module kind and 24 in total; a request beyond the limits is refused with an error
- [x] #2 Insert, move and remove operations auto-route as the design states; hand cables can be added and removed; an input and an output each take one cable; a cable that would close a cycle is refused
- [x] #3 An auto-route cable that would close a cycle through existing hand cables is skipped on insert and on move (the operation succeeds with that port free), as docs/modular_rack.md section 4 rule 4 states (test with its example)
- [x] #4 Modules run in topological order; tests cover a reordered series chain, copies of one kind in series, and an unconnected module
- [x] #5 For any patch without parallel paths the sidechain key is aligned at every ORB-ClassComp instance and the export compensates the total latency (tests with the delaying modules moved before and after ORB-ClassComp)
- [x] #6 A patch change reaches the audio thread without allocation or locks (no_alloc test extended to a patch swap), a module kept across the swap keeps its state, and a topology change ducks the output as docs/modular_rack.md 6.3 states (test)
- [x] #7 Every Command::MasterRack replaces the pending update: a settings-only command queued after a plan change in the same drain is applied with that plan and nothing is lost (test, docs/modular_rack.md 6.3)
- [x] #8 MasterRackMeters::modules publishes each module instance's meters (GR of the compressor, ORB-ClassComp and limiter, the bitcrusher's peak, the vinyl and rotary turns, each LFO's outputs and cv), and the legacy fields are filled from the lowest-numbered instance present (docs/modular_rack.md 1.5; deferred from task-203)
- [x] #9 The default patch is still sample-equal to the task-203 test; corpus_golden passes in release; docs/modular_rack.md records what part 1 implements
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. New engine module crates/orb-engine/src/master_rack/patch.rs: ModuleKind gains the fixed MasterIn/MasterOut nodes; ModuleRef, PortRef, RackPatch (order of up to 24 movables, one audio cable per input slot, private fields), limits (MAX_COPIES 4, MAX_MODULES 24), PatchError extended (KindFull, RackFull, Fixed, Cycle, NoSuchPort, NoSuchModule); insert / move / remove with auto-route (section 4 incl. rule 4 cycle skip), connect / disconnect (one cable per port, cycle refused by a DFS on fixed arrays); RunPlan::compile (Kahn, ties by rack position, MASTER IN first, MASTER OUT last), RackSettings { active, banks: [MasterRackSettings; 4], patch, cv } and RackUpdate { settings, plan }.
2. MasterRack runs the plan: per-kind slot arrays [M; 4] on the heap, per-step buffers, per-instance bank, per-step in_path and ClassComp key delay A(cc) from the plan each slice (section 5 for series patches), latency_samples = L_in(MASTER OUT); key line 2048 (COMP_LINE). Default patch must stay bit-for-bit (equivalence test).
3. Real time: MasterRack::update(&RackUpdate): last update wins; same plan = settings now; different plan with the rack on before and after = pending swap done by the next process call with a 64+64 cosine duck (segments, any call size); entering slots reset + set_filters; kept slots keep state. orb-player Command::MasterRack(Box<RackUpdate>), set_master_rack(MasterRackSettings) kept as the default-patch convenience, set_rack(RackSettings) new. No allocation on the audio thread.
4. Meters: MasterRackMeters::modules per kind and instance; legacy fields from the lowest-numbered present instance.
5. Keep orb-ui building with minimal edits: MasterRackSettings keeps active/cables for now as the single-bank panel (deviation recorded in docs/modular_rack.md; removal with task-206/207), RackSettings::from_panel.
6. Tests: limits, auto-route (incl. the section 4 rule 4 example), hand cables and cycles, topological order (reordered chain, copies in series, unconnected module), latency/key alignment with delaying modules before/after ClassComp (export too), swap keeps state + duck, last-command-wins, per-instance meters, no_alloc with patch swaps; equivalence + corpus_golden; clippy, nightly fmt.
7. docs/modular_rack.md: what part 1 implements and the deviations.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-a3cb9d778ce1a87f1 (worktree .claude/worktrees/agent-a3cb9d778ce1a87f1, base main 8e8cbb7).

Progress 1: patch.rs (ModuleKind with fixed MasterIn/MasterOut nodes, ModuleRef, PortRef, RackPatch, RunPlan::compile (Kahn), RackSettings, RackUpdate), MasterRack runs the plan with per-kind slot arrays on the heap; equivalence test (200 scenarios + 40 exports) passes bit for bit.
Failed hypothesis / finding: the first version computed the in-path flags (5.3) from the settings' current CV cables; the frozen chain takes them from the control block's effective copy, whose cables are stale until the next block (a cable plugged mid-block onto vinyl.enabled restarts the vinyl one partial block later). Seed 13 call 133 differed at sample 64 (0 vs -0.00114). Fix: the rack keeps eff_cv (the cables of the effective copy) next to the effective banks; the timeline of a control block uses them, the panel pass uses no cables. Now bit-equal.

Progress 2: tests in crates/orb-engine/src/master_rack/patch/tests.rs (15): limits (KindFull at the 5th EQ, RackFull at 24, Fixed, NoSuchModule, instance numbers kept), insert/move/remove auto-route with the section 4 examples (EQ #2 into vinyl->bitcrush, Rotary removed heals bitcrush->saturation, moves), rule 2 on a recabled patch, hand cables (InputTaken, OutputTaken, Cycle, NoSuchPort), rule 4 adapted (limiter.out->eq.in by hand in place of the splitter: SATURATION between EQ and LIMAX gets eq.out->sat.in, skips sat.out->limiter.in, skipped_out=true, on insert and again on move), Kahn order (chain cabled against the rack order, two EQs in series, an unconnected compressor runs in its place), the same in sound (bit-equal, +12 dB for two +6 dB EQs, unconnected module changes nothing, MASTER OUT without cable = silence), key alignment and latency (ClassComp keyed on TR-909 + limiter as reference; vinyl MIX 0 as a pure 192-sample delay before, after, around and twice before ClassComp: each output equals the reference shifted by exactly its latency, bit for bit, in 333-frame calls, and the export equals the reference's export), latency at MASTER OUT (192+40+64, an off-chain rotary does not count, a second limiter adds 64, bypass 0), swap (bit-equal before, the 64+64 raised-cosine duck sample by sample, bit-equal after: kept modules keep state; settings-only = no duck), a module put back starts fresh, last update wins (plan change + settings-only in one drain = both; a change and its undo = no duck; bypass = immediate), per-instance meters and legacy fields from the lowest instance, remove takes the module's CV cables.
no_alloc (crates/orb-player/tests/no_alloc.rs): adds while playing EQ #2 inserted, Rotary moved, Vinyl removed, EQ #2 taken out of the chain and fed by MASTER IN's TR-909 bus by hand, a LIMAX #2 insert followed by a settings-only update in the same drain, its removal; 0 allocator events.
orb-ui lines touched (signature changes only, no behavior change): crates/orb-ui/src/menu.rs render_through_rack and render_hires, one added line each (let rack = RackSettings::from_panel(rack)) and the call takes &rack (lines ~1825-1828, ~1846-1849); crates/orb-ui/src/masterrack.rs:3395 (test the_trim_knob_scales_and_inverts_the_modulation: eng.settings = RackSettings::from_panel(&s)). app.rs, backdrop.rs, masterrack/zoom.rs untouched.
Deviations from docs/modular_rack.md: recorded in its new section 11 (active/cables kept in MasterRackSettings as the panel until task-206/207; CV for LFO #1 -> bank 1 only until task-205; ModuleKind holds MasterIn/MasterOut; NoSuchModule; next copied inside the rack and the box thrown at once; duck independent of call size and reversed by symmetry; no duck in bypass; timeline from the control block's cables (eff_cv); no parallel compensation lines, only ClassComp key lines of COMP_LINE=2048; banks of removed instances not reset).

Checks (worktree, base main 8e8cbb7, main unmoved so no rebase needed): cargo test (workspace) 902 passed, 0 failed, 9 ignored over 73 test binaries; cargo test --release -p orb-engine --test corpus_golden 4 passed; cargo clippy --all-targets -- -D warnings clean; cargo +nightly fmt --all --check clean. Equivalence the_default_patch_is_the_fixed_chain_bit_for_bit passes (200 scenarios + exports, bit for bit).

Review round 1 (send back), fixes:
1. Duck turnaround off by one: master_rack.rs:1573 duck_turn(k) = (SWAP_FADE-1).saturating_sub(k), used at :1849 (Out(k) -> In) and :1859 (In(k) -> Out). Since 1 - g(63-k) = g(k-1), the first sample after a turn repeats the last gain applied (the old 64-k stepped 0.5 -> 0.5245 at k=32). Out(64), a finished fade out not yet swapped, turns into In(0). Test patch/tests.rs:908 a_duck_turned_around_has_no_step: k in 1,2,7,31,32,33,50,62,63, turned during the fade out (undo) and during the fade in (another change), checks |jump| < 1e-12 at the turn, every step <= pi/128, and that the duck ends on the right plan. Comment at master_rack.rs:1559-1576 and docs/modular_rack.md:930 updated.
2. AC #5: patch/tests.rs:531 every_classcomp_hears_its_key_in_time. With SOLO ORB-ClassComp outputs its detector's key whatever its audio, so the output must be the TR-909 key delayed by exactly A(cc): ORB-Rotary (40), ORB-LIMAX (64) and ORB-Vinyl (192) each before ORB-ClassComp (the rotary and vinyl at their defaults, not pure delays), bit for bit against the solo reference shifted, latency_samples checked, and the export equal to the reference's. Two instances: vinyl, ClassComp #1 (A=192), LIMAX, ClassComp #2 (A=256): SOLO on #1 shows its key at 192+64, SOLO on #2 at 256, and #1 alone after the vinyl at 192.
3. AC #8: patch/tests.rs:821 each_unit_instance_has_its_meters: two instances each of ClassComp, LIMAX, F38-BCSH, ORB-Vinyl, ORB-Rotary (the second vinyl and rotary inserted later, so their turns differ; rotary #2 Fast): each instance's meter >0 and different, #3/#4 at 0, legacy fields equal instance #1's; with the #1s removed, the legacy fields equal #2's and #1's meters read their defaults. Note: the per-instance LFO cv meters exist only for ORB-LFO2000 #1 until task-205 (docs/modular_rack.md section 11).
4. Stale effective banks on a swap: master_rack.rs:1873 take_settings (used by update and swap_in) copies banks #2..#4 into the effective copy at once (cables only modulate bank #1). Bank #1 keeps the block's effective copy until the next control block (<= LFO_BLOCK = 32 samples), as the fixed chain does for any settings change; recorded in docs/modular_rack.md:947. Invalidating eff_valid instead would restart the control block and forget the cables' switch state of kept modules, so it was not done. The default path never swaps, and equivalence stays bit-equal.
5. Reset on the audio thread: measured size_of: VinylModule 8960, RotaryModule 4440, LimiterModule 2520, EqModule 1256, the others < 200, ClassCompModule 32984. Kept the default reset for the rest and fixed the rationale (modules.rs:104-112, ClassComp's comment, docs/modular_rack.md:953): 8960 bytes is what the fixed chain already builds on the audio thread when a vinyl unit switches on (Vinyl::default() in VinylModule::process).
Nit: the orb-ui lines are 7 (6 in menu.rs, 1 in masterrack.rs); commit body corrected.
Rebased onto main 1305e8c (task-209), clean, no conflict.

Round 1 checks on the rebased tree (main 1305e8c): cargo test (workspace) 910 passed, 0 failed, 10 ignored over 73 binaries; corpus_golden release 4 passed; clippy -D warnings clean; nightly fmt --check clean. AC #8 note: per-instance LFO cv meters exist only for ORB-LFO2000 #1 until task-205 (docs/modular_rack.md section 11).
<!-- SECTION:NOTES:END -->

## Comments

<!-- COMMENTS:BEGIN -->
author: @supervisor
created: 2026-12-14T00:23:41Z

---

Merged by @supervisor on 2026-12-13 after review round 2 (merge verdict). Supervisor checks on f08f4be: cargo test --no-fail-fast 73 binaries, 910 passed, 0 failed, 10 ignored; corpus_golden release 4 passed; clippy -D warnings clean; nightly fmt --check clean. Reviewer nit left open: a pending Out(64) at a call boundary turns into In(0), a first step of about -58 dB, inaudible.

---
<!-- COMMENTS:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Part 1 of the modular Master Rack engine (m-9), on branch worktree-agent-a3cb9d778ce1a87f1, one commit on main 1305e8c, amended after review round 1.
- Model (crates/orb-engine/src/master_rack/patch.rs): ModuleKind (11 movable + MasterIn/MasterOut), ModuleRef, PortRef, RackPatch (24 modules, 4 per kind, one cable per input and per output, cycle check by DFS on fixed arrays), auto-route of insert/move/remove per docs/modular_rack.md 4 with rule 4 (cycle-closing auto cable skipped, Routed::skipped_in/out), RunPlan::compile (Kahn, ties by rack position), RackSettings { active, banks[4], patch, cv }, RackUpdate { settings, plan }.
- Rack (master_rack.rs): per-kind slot arrays on the heap, the plan run per slice, latency and ClassComp key delay per section 5 (Timeline), patch swap with a 64+64 raised-cosine duck turned around without a step (duck_turn), entering slots reset, kept slots keep state, last update wins, per-instance meters (MasterRackMeters::modules; LFO cv meters only for LFO #1 until task-205) with legacy fields from the lowest instance; export takes &RackSettings.
- Player: Command::MasterRack(Box<RackUpdate>), Player::set_rack; set_master_rack wraps the panel with RackSettings::from_panel.
- orb-ui: 7 signature-only lines (6 in menu.rs render_through_rack/render_hires, 1 in the masterrack.rs test).
- Docs: docs/modular_rack.md section 11 (what part 1 implements and the deviations).
- Finding: the in-path timeline (5.3) must use the cables of the control block's effective copy (eff_cv), as the frozen chain did.
Tests: 18 patch tests (limits, auto-route, rule 4, Kahn order, key alignment with SOLO behind rotary/LIMAX/vinyl and two ClassComps, latency, swap and duck, duck turnaround, last update wins, per-instance meters), no_alloc extended with patch swaps (0 allocator events), equivalence bit-equal; cargo test 910 passed 0 failed 10 ignored; corpus_golden (release) 4 passed; clippy and nightly fmt clean.
<!-- SECTION:FINAL_SUMMARY:END -->
