---
id: TASK-205
title: 'Master Rack registry: parameter keys per module instance'
status: Done
assignee:
  - '@agent-complex'
created_date: '2026-12-12T22:41:46Z'
updated_date: '2026-12-16T01:11:34Z'
labels:
  - engine
milestone: m-9
dependencies:
  - TASK-204
  - TASK-213
references:
  - docs/modular_rack.md
  - crates/orb-engine/src/master_rack/params.rs
  - crates/orb-engine/src/master_rack/lfo.rs
priority: medium
type: feature
ordinal: 219000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why

With several copies of a module (task-201, up to 4 per kind), every control of every copy needs a stable id for CV cables, automation of the rack and the saved files. The registry from task-193 (`crates/orb-engine/src/master_rack/params.rs`) has one key per control (`eq.band3.freq`); it must grow an instance number without breaking the keys already saved in `.rbr` v2 and ui.toml.

## Context

- Design: `docs/modular_rack.md` (task-202) section 7: instance 1 keeps today's key, instance n>1 is `kind#n.` (e.g. `eq#2.band3.freq`).
- `FROZEN_KEYS` and the coverage test from task-193 guard the keys; `apply_cv` applies the CV rule (task-191).
- CV cables (`CvPatch` in `master_rack/lfo.rs`) target a `ParamId`; ORB-LFO2000 itself can now have copies, so CV sources need an instance too.

## Scope

- Instance-aware `ParamId` and key parsing and printing, with the frozen keys of instance 1 unchanged.
- CV sources and targets per instance; CV cables keep working in the patch from task-204.
- The coverage test extended to every instance.

## From the design (task-202)

- Banks (docs/modular_rack.md 7.1): instance n uses banks[n-1], a MasterRackSettings, so Param, apply_cv and the file's table readers stay as they are; ParamRef { id: ParamId, inst } selects the bank.
- Keys (7.2): eq#1.x is read as eq.x and always written eq.x; input.trim_db has no instances (MASTER IN, task-212 option A). CV output keys: lfo1.out1 for instance 1, lfo#2.lfo1.out1 for the second (7.3); CvPatch grows to 68 slots, one per output of each LFO instance.
- The mixer's keys are added by task-204.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Instance 1 keeps every key in FROZEN_KEYS unchanged; instance n>1 prints and parses as kind#n.<rest> (e.g. eq#2.band3.freq)
- [x] #2 CV cables connect any ORB-LFO2000 instance's output to any instance's control, and apply_cv applies to that instance only (test with two EQ instances)
- [x] #3 The registry coverage test covers every control of every instance kind
- [x] #4 docs/master_rack.md section 3b and docs/modular_rack.md section 7 describe the instance keys
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. params.rs: ParamRef { id, inst } (private fields, ParamRef::new checks inst < MAX_COPIES and that the unit has copies; ParamRef::first for #1), Unit::copies (input 1, every other unit MAX_COPIES), ParamRef::key/Display/from_key (#1 is the frozen key; #n is `unit#n.rest`; `unit#1.rest` read as the plain key; one digit 1..=4; input#2 refused), refs() and refs_of(unit, inst), get/set on a bank array. ParamId, Param, apply_cv and the table stay as they are (7.1).
2. lfo.rs: CvSource { inst, out } (68, keys lfo1.out1 / lfo#2.lfo1.out1, lfo#2.sum), RackCvCable { from: CvSource, to: ParamRef, trim } and RackCvPatch (68 slots, one cable per output and per input, From<CvCable> for #1). The panel's CvPatch/CvCable (17 slots, instance #1; orb-ui, .rbr v2, ui.toml) stay unchanged: RackSettings::cv becomes a RackCvPatch made by from_panel. This deviates from the letter of 7.3 (which grows CvPatch itself) to keep orb-ui and the v2 file untouched until task-206/207; documented in modular_rack.md.
3. master_rack.rs: a cable is live while its source LFO instance is in the plan; control_block steps every LFO, applies each live cable with apply_cv on banks[to.inst] into eff[to.inst]; a bank modulated by a live cable keeps the block's effective copy until the next block (and its LFO runs on it), other banks take new settings at once (the exact generalization of part 1's rule, where every cable targeted bank 0). Timeline/on_cabled per (kind, inst). Per-instance cv meters (LfoMeter.cv per LFO instance; CvMeter.to becomes a ParamRef). RackSettings::remove takes off the cables into the removed instance and, for an LFO, those out of its outputs.
4. orb-ui: minimal (live.rs shows only rings for instance #1 controls, tests build CvMeter with ParamRef::first). No change to the files of task-211.
5. Tests: key print/parse per instance, coverage test over every control of every instance (keys unique, round trip, each ref writes only its bank and every non-excluded field of every bank is reached), two-EQ CV test (LFO #2 into eq#2 moves only EQ #2; LFO #1 into eq#1 independent), remove per instance; default patch equivalence and corpus_golden unchanged.
6. Docs: master_rack.md 3b and modular_rack.md 7 (and 11's "until task-205" notes).
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-a8ee14a868afef6ce (worktree .claude/worktrees/agent-a8ee14a868afef6ce, based on main bdf49bc).

Research (2026-12-14): params.rs had one row per control (ParamId = table index), FROZEN_KEYS 138 keys (params/tests.rs). RackSettings::cv was the panel's 17-slot CvPatch (patch.rs), cables only ran while ORB-LFO2000 #1 was in the plan (MasterRack::patched, plan.lfos().first()==Some(&0)), control_block applied them to bank 0 only, Timeline's on_cabled was per kind for inst 0 only, RackSettings::remove only handled inst 0, LfoMeter.cv only filled for #1.

Implementation:
- params.rs: Unit::copies (Input 1, others MAX_COPIES); ParamRef { id, inst } with private fields, new()/first()/From<ParamId>, get/set on [MasterRackSettings; 4], Display/key()/from_key() (`unit#n.rest`, n one digit 1..=4, `#1` reads as plain key); refs(), refs_of(); pub(super) instance_number shared with lfo.rs.
- lfo.rs: CvSource { inst, out } (68, keys lfo1.out1 / lfo#2.lfo1.out1 / lfo#2.sum), RackCvCable { from: CvSource, to: ParamRef, trim }, RackCvPatch ([Option<RackCvCable>; 68], plug/unplug/set_trim/cable_*/retain, from_panel). The panel's CvPatch/CvCable stay as they are (deviation from the letter of modular_rack.md 7.3, documented there): orb-ui, .rbr v2 and ui.toml keep the 17-slot instance-#1 type until task-206/207.
- master_rack.rs: a cable is live while its source LFO instance is in the plan (is_live/live_cv/patched); control_block steps every LFO, then per live cable apply_cv(&banks[to.inst], to.id, ...) into eff[to.inst]; modulated_banks(): a bank with a live cable keeps eff until the next block on a settings change (take_settings) and its LFO runs on the last block's effective controls. With every cable into bank 0 (part 1) this is exactly the old rule (patched => bank 0 modulated), so equivalence stays bit for bit. on_cabled per (kind, inst). !eff_valid resets every LFO of the plan (was #1 only); any LFO entering sets eff_valid=false (was #1 only). CvMeter.to is a ParamRef; LfoMeter.cv per instance.
- patch.rs: RackSettings::cv: RackCvPatch (from_panel converts); remove() takes off the cables into that instance's controls and, for an LFO, out of that instance.
- orb-ui (not task-211's files): live.rs draws rings only for inst #1 controls (m.to.inst()==0) and uses m.to.param(); masterrack.rs tests build CvMeter with .into() and check an eq#2 meter is not listed.
- equivalence.rs: the meters hash keys the control through ParamRef::from_key(&c.to.key()) (index + inst), since CvMeter.to differs from the frozen copy's ParamId.

No failed hypotheses of note; one clippy fix (then -> then_some).

Verification (2026-12-14, CARGO_TARGET_DIR in the scratchpad):
- cargo test --no-fail-fast: 930 passed, 0 failed, 10 ignored (exit 0); orb-engine lib 330 passed (incl. master_rack/equivalence: the default patch bit for bit with cables, and the 8 new tests), orb-player no_alloc passing.
- cargo test --release -p orb-engine --test corpus_golden: 4 passed, 0 failed.
- cargo clippy --all-targets -- -D warnings: clean. cargo +nightly fmt --all --check: clean.
- main did not move (bdf49bc); no rebase needed. git diff main --stat lists only this task's files.

AC evidence:
#1 crates/orb-engine/src/master_rack/params.rs:351 (ParamRef, Display, from_key at :397); test params/tests.rs:770 instance_keys_print_and_parse (eq#2.band3.freq, #1 = frozen key, eq#1 read as eq, rejects); FROZEN_KEYS unchanged (keys_never_change passes).
#2 lfo.rs:374 CvSource, :476 RackCvPatch; master_rack.rs control_block applies apply_cv(&banks[to.inst]) into eff[to.inst]; test patch/tests.rs:996 a_cable_drives_the_control_of_its_instance_only (two EQs, two LFOs: LFO #2 -> eq#2 moves only eff[1]; opposite trims give opposite gains; a cable from an absent LFO gives the uncabled samples bit for bit), :1083 (ON switch of instance #2 keeps it in the path), :1107 (remove per instance).
#3 params/tests.rs:826 every_control_of_every_instance_has_a_key_and_reaches_its_bank: 549 unique keys (4 x 138 - 3), all read back, #1 = FROZEN_KEYS, each instance's controls write only their bank and reach every field of it (bar NOT_CV_TARGETS and input_trim_db outside bank 1).
#4 docs/master_rack.md:285 (3b, Claves por instancia); docs/modular_rack.md:691 and :717 (7.2/7.3 Implementado), plus the closed notes in sections 11 and 12.

Review round 1 (send back; the 7.3 deviation accepted):
1. swap_in set eff_valid = false whenever any ORB-LFO2000 entered, so process_part reset every LFO of the plan (panel settings, forget_cables): inserting LFO #2 wiped the running LFO #1's CV-hold state and ran a cabled LFO #1 one block on panel controls. Fixed (master_rack.rs:1975-1981): only the entering slot resets (LfoModule::reset forgets its cables) and takes its bank's panel LFO controls; eff_valid and the surviving LFOs are untouched. Part 1 was the same with one source (without #1 there were no live cables, so eff_valid was already false). New test patch/tests.rs:1086 inserting_an_lfo_keeps_the_running_lfos_state: LFO #1 cabled into its own rate, a switch and EQ #1's gain; LFO #2 inserted at call 123 of 400 (100-frame calls); LFO #1's meters, eff[0], cv_hold and the control grid stay equal to a run without the insert. With the old line temporarily restored the test fails at call 123 (LFO #1 out 0.92751414 vs 0.9308839), then reverted.
2. Stale docs fixed: master_rack.rs:39 (RackCvPatch), lfo.rs module doc (rack vs panel cable types), docs/modular_rack.md:711 (the 7.3 CvPatch bullet struck and marked superseded by task-205); 7.3 note rewritten for an entering LFO (:752).
3. master_rack.rs:1861 eff_cv starts as RackCvPatch::default() (only live cables in it).
Verification: cargo test --no-fail-fast (totals in the final summary), corpus_golden release 4 passed, no_alloc release 3 passed, clippy -D warnings clean, nightly fmt --check clean.
<!-- SECTION:NOTES:END -->

## Comments

<!-- COMMENTS:BEGIN -->
author: @supervisor
created: 2026-12-16T01:11:34Z

---

Merged by @supervisor on 2026-12-15 after review round 2 (merge verdict). Rebased by the supervisor onto main ea9b77b (task-211) without conflicts. Supervisor checks on the rebased aa22cfc: cargo test --no-fail-fast 74 binaries, 936 passed, 0 failed, 10 ignored; corpus_golden release 4 passed; no_alloc release 3 passed; clippy -D warnings clean; nightly fmt --check clean.

---
<!-- COMMENTS:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Instance-aware registry and CV for the modular Master Rack (docs/modular_rack.md 7).

- params.rs: ParamRef { id, inst } (private fields; ParamRef::new refuses inst past Unit::copies: 4, or 1 for MASTER IN's input.trim_db), key/Display/from_key: #1 keeps the frozen key, #n is `unit#n.rest` (eq#2.band3.freq), `#1` reads as the plain key; refs()/refs_of(); get/set on the four banks. Table, ParamId, Param and apply_cv unchanged.
- lfo.rs: CvSource (68 outputs, lfo1.out1 / lfo#2.lfo1.out1), RackCvCable { from: CvSource, to: ParamRef, trim }, RackCvPatch (68 slots). RackSettings::cv is now a RackCvPatch; the panel's 17-slot CvPatch/CvCable (orb-ui, .rbr v2, ui.toml) stay and convert through from_panel. This is a documented deviation from the letter of 7.3 (which grows CvPatch itself), so that orb-ui and the v2 file are untouched until task-206/207.
- master_rack.rs: a cable runs while its source LFO instance is in the rack; every LFO steps, each cable applies apply_cv on its target instance's bank; an entering LFO resets only its own slot; a bank with a live cable keeps the block's effective copy (the exact generalization of part 1's bank-0 rule); on_cabled, remove and the CV meters are per instance; CvMeter.to is a ParamRef.
- orb-ui: live.rs shows rings only for instance #1 controls; tests adjusted (not task-211's files).
- Docs: master_rack.md 3b, modular_rack.md 7.2/7.3 (+ notes in 11 and 12).

Tests: cargo test 931 passed / 0 failed / 10 ignored; corpus_golden 4 passed; no_alloc 3 passed; default patch equivalence bit for bit; clippy and nightly fmt clean. Review round 1: an entering ORB-LFO2000 resets only its own slot (the running LFOs keep their state), test inserting_an_lfo_keeps_the_running_lfos_state; stale docs fixed. Branch worktree-agent-a8ee14a868afef6ce, one commit.
<!-- SECTION:FINAL_SUMMARY:END -->
