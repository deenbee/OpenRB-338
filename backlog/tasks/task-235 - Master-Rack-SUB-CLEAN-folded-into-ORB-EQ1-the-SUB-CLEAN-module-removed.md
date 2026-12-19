---
id: TASK-235
title: 'Master Rack: SUB CLEAN folded into ORB-EQ1, the SUB CLEAN module removed'
status: Done
assignee:
  - '@agent-complex'
created_date: '2026-12-18T23:52:32Z'
updated_date: '2026-12-19T23:50:50Z'
labels:
  - engine
  - ui
milestone: m-9
dependencies:
  - TASK-236
references:
  - crates/orb-engine/src/master_rack/modules.rs
  - crates/orb-engine/src/master_rack/patch.rs
  - crates/orb-ui/src/rack_file.rs
  - docs/modular_rack.md
priority: medium
type: enhancement
ordinal: 244000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why
The user decided on 2026-12-18 (task-234) to fold SUB CLEAN into ORB-EQ1 and remove the SUB CLEAN module. This reverses task-212's split for SUB CLEAN only; STEREO stays a module of its own.

## Context
- Engine: `SubCleanModule` in crates/orb-engine/src/master_rack/modules.rs (about line 379): two cascaded biquad high-passes per channel, `bank.sub_clean.enabled` and `cutoff_hz`. It is in the path when enabled or when a CV cable targets it.
- `ModuleKind::SubClean` is in patch.rs (`ALL`, `MOVABLE`, COUNT 15). Its parameters `sub_clean.enabled` and `sub_clean.cutoff_hz` are in params.rs (about line 831), with `Unit::SubClean` "SUB CLEAN".
- The default order is MASTER IN, LFO, SUB CLEAN, EQ, so the EQ follows SUB CLEAN directly.
- Other uses: crates/orb-engine/src/master_rack/{equivalence.rs, legacy/, tests.rs, params/tests.rs, patch/tests.rs}, crates/orb-player/tests/{master_meters.rs, no_alloc.rs}, crates/orb-ui/src/masterrack/{back.rs, column.rs, patch.rs, plate.rs}, crates/orb-ui/src/masterrack.rs (factory presets), crates/orb-ui/src/rack_file.rs (.rbr v3), and docs master_rack.md, master_rack_dsp.md, modular_rack.md (section 1.2 records task-212).

## What to do
1. **Engine.** The EQ module runs SUB CLEAN first, with the same filters, numerics and operand order, then its cuts and bands.
   - Each EQ copy has its own SUB CLEAN state.
   - Remove `ModuleKind::SubClean` and `SubCleanModule`.
   - The parameters become per-EQ keys, for example `eq.sub_clean.enabled` / `eq#2.sub_clean.cutoff_hz` under the ParamRef scheme of task-205, and they stay CV targets.
   - The EQ is in the path when its own rule holds or its SUB CLEAN is on.
   - The default patch stays bit-for-bit equal (equivalence.rs) and the corpus golden passes. Check the no_alloc and reserved-memory tests.
2. **.rbr and settings migration.** Old files open with the same sound.
   - A v3 file's SUB CLEAN instance folds into the EQ that follows it in the patch, which is the default case.
   - With no EQ after it, an EQ with flat settings is inserted in its place. If a flat EQ is not exactly transparent, find the bit-exact way, for example a bypassed band stage, and document it; if there is none, create a `Decide:` task rather than choosing.
   - CV cables to `sub_clean.*` are remapped to that EQ's keys.
   - Files of version 1 and 2 and the legacy (pre-modular) settings fold into the first EQ.
   - Decide with the version rules of rack_file.rs whether this needs .rbr v4. Writing old versions is not required.
   - The factory presets keep their sound.
3. **UI.** The SUB CLEAN controls (ON and cutoff, with the same look as today) go on the EQ's plate, front and back. The back also gets CV INPUT jacks for the new keys.
   - The module column no longer lists SUB CLEAN; the plate count and the 24-module limit follow.
   - Keep the EQ plate tidy: the user dislikes clutter (task-222). If the plate needs to grow, say so and include a screenshot.
4. **Docs.**
   - docs/modular_rack.md section 1.2: record the reversal with the date and task-234.
   - Update docs/master_rack.md and docs/master_rack_dsp.md.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 ORB-EQ1 runs SUB CLEAN at its input with the same numerics, one per EQ copy, its keys are per-EQ CV targets; ModuleKind::SubClean and SubCleanModule are gone
- [x] #2 The default patch is bit-for-bit equal (equivalence), corpus_golden and no_alloc pass
- [x] #3 Old .rbr files (v1, v2, v3 with SUB CLEAN before an EQ, without an EQ after it, with CV cables to sub_clean) and the factory presets open with the same sound (render-equal tests)
- [x] #4 The EQ plate shows SUB CLEAN's ON and cutoff (front) and their CV jacks (back); the column no longer lists SUB CLEAN; screenshot or test evidence
- [x] #5 docs record the reversal of task-212 with the date and task-234
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. Engine: EqModule takes SUB CLEAN's two biquad cascades per channel and its filters_for cutoff; set_filters and process run the SUB CLEAN code unchanged (same condition, same cascade, same order) before the cuts and bands; in_path = eq.enabled || sub_clean.enabled || on_cabled. Remove SubCleanModule, ModuleKind::SubClean (COUNT 14, MOVABLE 12, DEFAULT_PATCH 10), the slot, Unit::SubClean. The settings stay in each bank's sub_clean (bank i = EQ instance i), so RackSettings::from_panel (single-bank / legacy settings, factory presets) folds into EQ #1 by itself.
2. Registry: the two rows keep their table position (ParamId indexes and the frozen copy's Debug form unchanged) and become eq.sub_clean.enabled (SUB ON) and eq.sub_clean.cutoff_hz (SUB CUTOFF), unit Eq; eq#n.sub_clean.* via ParamRef. equivalence.rs maps the new keys to the frozen copy's sub_clean.* keys.
3. .rbr v4: the EQ's table holds a sub_clean subtable; the writer writes v4. Reader: v1/v2 root sub_clean -> bank 1 (EQ #1), CV keys sub_clean.* -> eq.sub_clean.*; v3 migrated at the TOML level before parsing: each SUB CLEAN whose only output cable goes to an EQ's in folds into that EQ (its table -> the EQ's sub_clean, its input cable -> the EQ's in); else it is replaced in place by the lowest free EQ copy with enabled = false (a disabled EQ is out = in exactly, so transparent) holding its SUB CLEAN; every other EQ gets sub_clean.enabled = false; CV cables and cv_trim keys remapped; a v3 rack without audio is cabled in order first. No free EQ copy: Decide task, provisional drop-and-count.
4. UI: EQ plate front gets SUB CLEAN (LED switch + CUTOFF knob, as LOW CUT) at the start of its bottom row; back gets the two CV jacks from the registry; back bypass light: EQ or SUB on; column drops SUB CLEAN (MOVABLE); Eq reset resets sub_clean too.
5. Tests: render-equal for v1/v2/v3 cases and factory presets (pre-change renders captured in the scratchpad with the old code and compared after; committed tests compare with the equivalent v4 rack), equivalence, corpus_golden, no_alloc, column/plate tests. Docs: modular_rack.md 1.2 reversal (2026-12-18, task-234), master_rack.md, master_rack_dsp.md.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-a52e86519d4abe74e (worktree .claude/worktrees/agent-a52e86519d4abe74e), based on main def4686.

Research: SubCleanModule (modules.rs, was ~379) and EqModule run every slice whether in the path or not (MasterRack::run processes every plan step; in_path only sets the latency, and both have latency 0), so SUB CLEAN then EQ per sample in one module is the same arithmetic as the two modules in series (f64 buffer between them, no rounding). A disabled EQ writes out = in exactly (EqModule::process), so a flat EQ (enabled = false) is bit-exact transparent: no Decide needed for the no-EQ-after case. Settings already live per bank (banks[i].sub_clean), so EQ instance i takes bank i's sub_clean; RackSettings::from_panel (single-bank legacy settings and the factory presets) folds into EQ #1 with no code. response_db already drew SUB CLEAN in the EQ graph.

Engine: SubCleanStage (the old module's fields, reset and set_filters unchanged) inside EqModule; process runs the old cascade before the EQ stage; in_path = eq.enabled || sub_clean.enabled || on_cabled. ModuleKind::SubClean, SubCleanModule, the slot and Unit::SubClean removed (COUNT 14, MOVABLE 12, DEFAULT_PATCH 10). Registry rows keep their table position (ParamId indexes and the frozen copy's Debug form unchanged) and are now eq.sub_clean.enabled ('SUB ON') and eq.sub_clean.cutoff_hz ('SUB CUTOFF'); equivalence.rs maps them to the frozen copy's sub_clean.* keys (frozen_key/live_key).

.rbr: version 4 (the EQ table holds [eq.sub_clean]); a v3 reader would silently lose the SUB CLEANs, so the version rule calls for a bump (v3 readers refuse >3). Older files are converted at the TOML level before parsing (crates/orb-ui/src/rack_file/migrate.rs): no rack -> root sub_clean into EQ #1, CV sub_clean.* -> eq.sub_clean.*; v3 rack -> fold into the EQ the SUB CLEAN's single output cable feeds, else replace in place by the lowest free EQ copy with enabled=false + that SUB CLEAN, other EQs get sub_clean.enabled=false, CV cables and cv_trim keys follow, a rack without audio is first cabled in series as the old reader did, stray sub_clean tables still counted. Four EQ copies taken: provisional drop-and-count (cables joined), Decide task-236 created (recommendation A, keep that).

Render evidence against the PRE-CHANGE code (temporary test, not committed): before any change, 10 .rbr files (v3 default order; sub_clean#2 before eq#3 in a custom order; SUB CLEAN followed by STEREO; SUB CLEAN last into MASTER OUT; CV cables to sub_clean.cutoff_hz and sub_clean#2.enabled with an LFO running and a cv_trim; two SUB CLEANs in a row; v3 rack without audio with two SUB CLEANs; v2 with CV cables to sub_clean.*; v1; v3 with SUB CLEAN off) and the 7 factory presets were rendered (3 s, signal with 0.0012 rad/sample bass, tempo 131 BPM, process_interleaved_f32_keyed) into scratchpad/ref/*. After the change the same files read through the new reader + migration: all 17 renders EQUAL byte for byte (report empty for all). Committed tests: migrate.rs (6 cases against hand-written v4 files: settings equal, renders equal, SUB CLEAN audible), orb-engine tests.rs an_eq_with_only_sub_clean_on_is_the_old_sub_clean_module_bit_for_bit (EQ off + SUB on == two set_highpass biquads per channel in f64, bit for bit; both off == input).

UI: EQ front bottom row now starts with a SUB CLEAN LED switch and CUTOFF knob (20-40 Hz, locked when off), the front's height unchanged (knob count 64 unchanged). Back: the EQ's CV strip has 40 jacks (SUB ON, SUB CUTOFF first): 4 rows at 1x instead of 3 (the 4th holds OUTPUT only); the plate does not grow because its front is taller (needed 248 < front). BYPASS light: EQ on or SUB on. Column no longer lists SUB CLEAN (MOVABLE). Inserting an EQ copy resets its sub_clean to the default too (on, 25 Hz), consistent with the EQ's defaults being on. Plate numbers (serial / cable color index) of kinds after the removed one shift by one kind (cosmetic). Screenshots (manual, --rack/--rack-back at zoom 0.75, scratch ORB_UI_CONFIG): C:/Users/dnbst/AppData/Local/Temp/claude/s/312240598610/scratchpad/rack_front.png and rack_back.png.

Rebased onto main 0a63864 (task-223's tracker zoom) with git rebase main: no conflicts. Checks on the rebased tree (CARGO_TARGET_DIR in the scratchpad; a stale locked orb_ui test exe from the paused run had to be moved aside, LNK1104):
- cargo test --no-fail-fast: exit 0, 66 test programs + 8 doc-test runs (74 results), 991 passed, 0 failed, 11 ignored.
- cargo test --release -p orb-engine --test corpus_golden: 4 passed.
- cargo test --release -p orb-player --test no_alloc: 3 passed.
- cargo clippy --all-targets -- -D warnings: clean. cargo +nightly fmt --all --check: exit 0.

AC evidence:
- AC1: crates/orb-engine/src/master_rack/modules.rs:381 SubCleanStage (the old biquad code moved unchanged), :412 EqModule.sub_clean, :525 cascade before the EQ per sample; params.rs:832 eq.sub_clean.enabled / eq.sub_clean.cutoff_hz in the old table slot (per-EQ CV targets eq#N.sub_clean.*); patch.rs:82 MOVABLE has 12 kinds, no ModuleKind::SubClean, no SubCleanModule.
- AC2: equivalence (200 scenarios, default patch bit for bit) in the orb-engine lib tests; tests.rs:148 EQ with only SUB on equals two set_highpass biquads per channel bit for bit; corpus_golden and no_alloc pass (above).
- AC3: crates/orb-ui/src/rack_file/migrate.rs:120 sub_clean_into_eq (rack_file.rs:331 for version < 4, VERSION 4 at :57) with 7 tests from migrate.rs:354 (fold, flat EQ replacement, no audio, CV and trims, version 2, fifth EQ dropped, keys); 10 .rbr fixtures (v1, v2, v3 with SUB CLEAN before an EQ, without an EQ after it, with CV cables) and the 7 factory presets rendered EQUAL byte for byte against renders of the pre-change code, empty load reports (notes above).
- AC4: crates/orb-ui/src/masterrack.rs:2193 SUB CLEAN LED and CUTOFF in ORB-EQ1's bottom row; back.rs:186 the EQ plate lights when SUB is on; the CV strip has 40 EQ jacks starting SUB ON / SUB CUTOFF (masterrack/patch.rs tests); the column lists MOVABLE without SUB CLEAN (column/tests.rs). Screenshots: C:/Users/dnbst/AppData/Local/Temp/claude/s/312240598610/scratchpad/rack_front.png and rack_back.png.
- AC5: docs/modular_rack.md:101 (reversal of task-212, task-234, 2026-12-18) and :815 (version 4); docs/master_rack.md (.rbr version 4) and docs/master_rack_dsp.md.

Main moved to 45831dd (task-224) before the commit: rebased again with git rebase main, no conflicts, and reran every check on that tree: cargo test --no-fail-fast exit 0, 66 programs + 8 doc-test runs, 993 passed, 0 failed, 11 ignored; corpus_golden 4 passed; no_alloc 3 passed; clippy clean; nightly fmt --check exit 0.

Review round 1 (2026-12-19; the reviewer's one blocking point was the task-236 decision, now made by the user):
1. task-236 decided (option A; the SUB CLEAN default stays on at 25 Hz in the default rack and in every new EQ copy): task-236 has its final summary and is Done; the commit adds Decision: task-236. Docs: docs/modular_rack.md 1.2 (the defaults, [U]) and 8.1 (the drop path, decided), docs/master_rack.md (.rbr version 4); migrate.rs comments no longer say provisional. Behavior unchanged (SubCleanSettings::default is on at 25 Hz).
2. Regression guard committed: crates/orb-ui/tests/old_rack_files.rs with the 10 old .rbr fixtures in crates/orb-ui/tests/old_rbr/ (v1, v2, v3: SUB CLEAN before an EQ, with no EQ after it, last, in a row, CV cables, no audio, SUB CLEAN off, copies in a custom order) and the 7 factory presets. The expected values are FNV-1a 64 hashes of the f32 renders made with the pre-change code on def4686 (scratchpad/ref, the same 3 s signal, seed 12345), computed with Python from those files. The test also requires an empty load report. Runs in debug: 4.9 s.
3. migrate.rs drop path: a dropped SUB CLEAN with several cables on its ports (only possible by hand; a port takes one cable, the old reader kept the first valid of each and dropped and counted the rest) now joins every source to the first target and the first source to every target, in file order and at the place of its first cable. The reader then keeps the same pair the old reader kept, also when one of the first two cables was invalid, and drops the rest as before. Before, nothing was joined, so the downstream module lost its input. A full cross join would also make the pair of two extra cables, which the old reader never connected (a sound change), so it is not used. New test a_dropped_sub_clean_with_extra_cables_keeps_the_chain_connected (with and without an invalid first cable: audio_dropped 2 and 3, as the old reader).
4. (optional) Not done: --screenshot at rack_zoom 1.0 and 1.5 shows only the top of the rack, not the EQ's bottom row (scratchpad/rack_front_1.0.png, rack_front_1.5.png). The bottom row was checked at 0.75x only (rack_front.png).

Review round 1 checks, on main a7b15a6 (task-225) after git rebase main (no conflicts): cargo test --no-fail-fast exit 0, 67 test programs + 8 doc-test runs (75 results), 1005 passed, 0 failed, 11 ignored; cargo test --release -p orb-engine --test corpus_golden 4 passed; cargo test --release -p orb-player --test no_alloc 3 passed; cargo clippy --all-targets -- -D warnings clean; cargo +nightly fmt --all --check exit 0.

Merged by @supervisor on 2026-12-19 after review (MERGE, round 3). Supervisor checks on 9f2edd7 (on a7b15a6; 1d950dd differs only in task-236's Final Summary): cargo test --no-fail-fast exit 0, 75 programs, 1005 passed, 0 failed, 11 ignored; corpus_golden 4 passed; no_alloc 3 passed; clippy -D warnings clean; nightly fmt clean.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
SUB CLEAN is now ORB-EQ1's input stage (task-234's decision, reversing task-212): ModuleKind::SubClean, SubCleanModule and Unit::SubClean are gone; each EQ copy runs the moved SUB CLEAN biquads (unchanged numerics) before its bands, with its parameters eq.sub_clean.enabled / eq.sub_clean.cutoff_hz in the old table slot, so they are per-EQ CV targets. The EQ plate shows SUB CLEAN and CUTOFF on the front and SUB ON / SUB CUTOFF jacks on the back; the column no longer offers SUB CLEAN. .rbr is version 4 (sub_clean inside eq); older files migrate at the TOML level (crates/orb-ui/src/rack_file/migrate.rs): a SUB CLEAN folds into the EQ it feeds, else a free EQ with its EQ off takes its place, else (a fifth EQ needed) it is dropped and counted with its cables joined around it (task-236, decided by the user 2026-12-19, who also kept SUB CLEAN's default on at 25 Hz in every EQ). Default patch bit for bit (equivalence); 10 old .rbr fixtures and the 7 factory presets render as with the pre-change code, now a committed test (crates/orb-ui/tests/old_rack_files.rs, hashes of the pre-change renders). Branch worktree-agent-a52e86519d4abe74e, one commit. Tests: see the last notes entry (cargo test, corpus_golden, no_alloc, clippy, nightly fmt). Notes: plate numbers and cable colors of the kinds after the removed one shift (cosmetic).
<!-- SECTION:FINAL_SUMMARY:END -->
