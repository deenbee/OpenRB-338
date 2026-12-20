---
id: TASK-208
title: 'Master Rack UI: audio jacks and cables on the back, splitter and mixer fronts'
status: Done
assignee:
  - '@agent-complex'
created_date: '2026-12-12T22:42:02Z'
updated_date: '2026-12-20T14:32:23Z'
labels:
  - ui
milestone: m-9
dependencies:
  - TASK-206
  - TASK-207
references:
  - docs/modular_rack.md
  - crates/orb-ui/src/masterrack/patch.rs
  - crates/orb-ui/src/masterrack/back.rs
priority: medium
type: feature
ordinal: 222000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why

Per task-201 item 2, audio is auto-routed when a module is inserted, and on the back the user can re-cable by hand, with a splitter and a 4-channel mixer for parallel routing. The back already has CV jacks and cable dragging from m-8 (task-196, `crates/orb-ui/src/masterrack/patch.rs`); this task adds audio jacks and audio cables to it, and the fronts of the splitter and mixer.

## Context

- Design: `docs/modular_rack.md` (task-202) sections 3 to 5.
- `masterrack/patch.rs` (drag, move an end, drop in the void or right-click to disconnect, valid jacks lit while dragging, cable sag and sway, 8 CV cable colors) and `masterrack/back.rs` (rear plates, labels, CV OUTPUT strip), docs/master_rack.md section 3d.
- Engine cable operations and the cycle refusal come from task-204.

## Scope

- Stereo audio IN/OUT jacks on the back of every module (one pair or more as the design gives each module), MASTER IN outputs (mix, 808 key, 909 key) and the MASTER OUT input.
- Audio cables drawn apart from CV cables (thicker, their own colors), dragged with the same interaction; a cable that would make a cycle is refused with a visible hint; an input takes one cable.
- Auto-routed cables shown like hand-made ones.
- Fronts of the splitter and the 4-channel mixer in the rack's skin and texture.

## From the design (task-202)

- One cable per jack at both ends for audio as for CV; fan-out only through the splitter (docs/modular_rack.md 3.3).
- MASTER IN's key808 and key909 are ordinary audio output jacks; the internal key of ORB-ClassComp (KEY 808/909) is not a cable and is not drawn (2.3).
- The mixer front: per channel LEVEL and PAN (1.5); the splitter has no controls.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Every module shows its audio jacks on the back as the design gives them; MASTER IN shows mix, 808 key and 909 key outputs and MASTER OUT its input
- [x] #2 Audio cables are dragged, moved and removed with the same interaction as CV cables, drawn thicker and in their own colors; an input takes one cable
- [x] #3 A cable that would close a cycle is refused with a visible hint (test)
- [x] #4 The splitter and 4-channel mixer have fronts in the rack's skin and texture
- [x] #5 A headless test patches a splitter to two modules into the mixer with real pointer drags, and the engine receives that patch; docs/master_rack.md section 3d is updated
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. patch.rs: one Jack type for CV and audio (AudioOut/AudioIn of a PortRef); grab, accepts and drop work on RackSettings (RackPatch for audio, RackCvPatch for CV) with the same interaction: drag from a free jack, move a plugged end, drop on nothing to unplug, right click Disconnect; one cable per jack (RackPatch::connect refuses a taken port). A free audio jack where the cable would close a loop is drawn with a red ring while the cable is in the hand and refuses it; dropping on it puts the reason in the status bar (MasterRack::notice).
2. back.rs: the patchable audio jacks are the ports of the patch (MASTER IN mix/808/909 outputs, MASTER OUT input, every module's ports); the fixed wires (ReBirth to MASTER IN, MASTER OUT to the output and the meters) stay fixed. Both jacks of a stereo pair take the drag. Audio cables keep their colors by source plate and their thickness (CV 0.6); the held cable is drawn following the pointer as a pair.
3. plate.rs: the mixer's front (per channel LEVEL -60..+6 dB, -60 shown OFF, and PAN as balance) and the splitter's front (no controls, a small engraved IN to A/B mark) in the rack's skin; the mixer gets its CV jacks (cv_unit).
4. Tests: unit tests for audio grab/accepts/drop and the cycle refusal; a headless test with real pointer drags (MasterRack window, back) that patches a splitter to two modules into the mixer, checks the RackSettings the app sends (RackUpdate::new accepts it, the plan has the cables) and the .rbr round-trip; flip the jack-count tests for the mixer.
5. Docs: docs/master_rack.md 3d and 5, docs/modular_rack.md 2.1 implementation note.
6. Screenshot of the back and the fronts at 0.75x; full test suite, corpus_golden, no_alloc, clippy, nightly fmt; one commit.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-afe9289b86396c08f (worktree based on main 9b1c00a).

Research: main already had the audio jack groups drawn on every rear plate (back.rs groups: MASTER IN MIX/808/909 OUT, MASTER OUT AUDIO IN, PROCESSOR, SPLITTER OUT A/B, MIXER AUDIO OUT + IN 1-4) and the audio cables drawn from RackPatch::cables, but not patchable; the mixer had no CV jacks (Plate::cv_unit excluded it) and the splitter and mixer had plain fronts (plate.rs plain_unit). The engine side was complete: RackPatch::connect refuses NoSuchPort / InputTaken / OutputTaken / Cycle (DFS reaches()), disconnect, disconnect_output (crates/orb-engine/src/master_rack/patch.rs). .rbr v4 already stores hand-made audio cables ([[audio]], rack_file.rs patch_to_values / patch_from_values, test at rack_file.rs ~1501); no file format change needed, the new UI test round-trips a patch made with the pointer.

Implementation:
- patch.rs: Jack gains AudioOut(PortRef) / AudioIn(PortRef); grab / fit / accepts / drop / disconnect take &RackSettings (CV through RackCvPatch as before, audio through RackPatch). fit() returns Takes / Loop / No: for audio it tries RackPatch::connect on a copy with the held cable taken out, so a moved end is checked without itself. A Loop jack gets a red ring (LOOP_RED, LOOP_R) instead of the green light; a drop on it sets MasterRack::notice ('Not patched: MIXER AUDIO OUT to SPLITTER AUDIO IN would close a loop'). The cable in the hand for audio is a pair of leads from the L and R jacks, full thickness, in the source plate's color.
- back.rs: patch_jack() maps a plate group to a patchable Jack (the fixed cables' ports: header, meters, MASTER IN's input, MASTER OUT's outputs are not); audio_jacks() lists L and R of each; the held cable is skipped in the wire drawing; audio_color() is the existing per-plate palette (unchanged colors).
- plate.rs: splitter front (no controls, an engraved IN -> OUT A / OUT B flow mark), mixer front (per channel IN n: LEVEL -60..+6 dB shown OFF at -60, PAN shown C / L n / R n, thin engraved separators); cv_unit gives the mixer its 8 CV jacks.
- Tests flipped: every_control_has_one_jack (one jack per control incl. the mixer when a mixer is in the rack; splitter none), the lights test comment. New: an_audio_cable_is_made_one_per_port, a_cable_that_closes_a_loop_is_refused, an_audio_end_moves_or_comes_out, the_audio_ports_are_named_as_on_the_back (patch.rs); every_port_has_its_jacks_on_the_back (back.rs); a_splitter_feeds_two_modules_into_the_mixer_by_dragging and the_mixer_and_the_splitter_have_fronts (masterrack.rs).
- Failed first attempt in the drag test: the red-ring counter pre-filtered on the red channel, which gamma_multiply(0.6) changes (1 ring found instead of 2); then 6 rings, which is right: the mixer's own free IN 3 and IN 4 are loops too (from == to module).
- Engine numbers: after the drags, splitter -> STEREO (off) -> mixer IN 1 and splitter -> ORB-EQ1 (off, SUB CLEAN off) -> mixer IN 2: input 0.25 / -0.125 gives exactly 0.5 / -0.25 on all 4096 frames (mixer at 0 dB centered is the exact sum); the engine's plan equals RackUpdate::new(settings).plan.
- Screenshots (release OpenRB-338 --rack-back / --rack --size 1100x1000 --screenshot, ORB_UI_CONFIG with rack_zoom 0.75 and rack_texture grain, a diag song with a NAME.rbr of rack [splitter, stereo, saturation, mixer] cabled in parallel): scratchpad shot/rack_back.png and shot/rack_front.png.

Verification: cargo test --no-fail-fast exit 0, 75 test programs ran, 1012 passed, 0 failed, 11 ignored; cargo test --release -p orb-engine --test corpus_golden: 4 passed (no engine change); cargo test --release -p orb-player --test no_alloc: 3 passed; cargo clippy --all-targets -- -D warnings clean; cargo +nightly fmt --all --check clean. git diff main --stat lists only this task's files (orb-ui masterrack, docs/master_rack.md, docs/modular_rack.md, this task file); main is still 9b1c00a, so no rebase was needed. No Decide task: the look of the loop hint (red ring + status bar text) and the fronts follow the task and the design (1.5: LEVEL and PAN per channel, splitter without controls).

Merged by @supervisor on 2026-12-20 after review (MERGE, round 1; non-blocking: no test inserts/removes a module after hand cabling, no .rbr round trip with copies or File > New in between, master_rack.md ~615-621 still counts the Mixer among the 78-point plates, a held cable from an input takes the input's color). Supervisor checks on 16eaa22 (on 9b1c00a): cargo test --no-fail-fast exit 0, 75 programs, 1012 passed, 0 failed, 11 ignored; corpus_golden 4 passed; no_alloc 3 passed; clippy -D warnings clean; nightly fmt clean.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Audio cables are patched by hand on the back of the Master Rack, and the splitter and the 4-channel mixer have fronts.

- AC1: every port of every module, MASTER IN's MIX/808 KEY/909 KEY outputs and MASTER OUT's input are patchable stereo jack pairs (back.rs patch_jack / audio_jacks; test every_port_has_its_jacks_on_the_back). The fixed cables (ReBirth to MASTER IN, MASTER OUT to the output and the meters) stay fixed.
- AC2: one Jack type for CV and audio (patch.rs AudioOut/AudioIn): drag from a free jack, move a plugged end, drop on nothing to unplug, right click Disconnect; one cable per port (RackPatch::connect). Audio cables are full thickness in the per-plate palette, CV 0.6 thick in their own 8 colors. Tests an_audio_cable_is_made_one_per_port, an_audio_end_moves_or_comes_out.
- AC3: a cable that would close a loop is refused: the jack gets a red ring while the cable is in the hand and the status bar says 'Not patched: X to Y would close a loop' (tests a_cable_that_closes_a_loop_is_refused and, with the pointer, a_splitter_feeds_two_modules_into_the_mixer_by_dragging).
- AC4: splitter front (no controls, an engraved IN to OUT A/OUT B mark) and mixer front (LEVEL -60 (OFF) to +6 dB and PAN per channel) in the rack's skin and texture; the mixer has its 8 CV jacks (test the_mixer_and_the_splitter_have_fronts, every TEXTURE).
- AC5: the headless test patches splitter -> STEREO and ORB-EQ1 -> mixer with real pointer drags at 0.75x and 1x; the engine's plan equals RackUpdate::new's and the output is exactly twice the input; the patch round-trips through the .rbr text (v4 already stored [[audio]], no format change). docs/master_rack.md 3d and 5 and docs/modular_rack.md 2.1 updated.

Branch worktree-agent-afe9289b86396c08f, one commit. Tests: cargo test 1012 passed 0 failed (75 programs), corpus_golden 4 passed, no_alloc 3 passed, clippy and nightly fmt clean. Screenshots at 0.75x in the session scratchpad (shot/rack_back.png, shot/rack_front.png).
<!-- SECTION:FINAL_SUMMARY:END -->
