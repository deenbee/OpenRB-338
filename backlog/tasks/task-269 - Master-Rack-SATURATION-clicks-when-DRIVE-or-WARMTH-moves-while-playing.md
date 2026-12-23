---
id: TASK-269
title: 'Master Rack: SATURATION clicks when DRIVE or WARMTH moves while playing'
status: Done
assignee:
  - '@agent-complex'
created_date: '2026-12-23T23:21:59Z'
updated_date: '2026-12-23T23:53:19Z'
labels:
  - engine
milestone: m-9
dependencies: []
references:
  - crates/orb-engine/src/master_rack/modules.rs
  - crates/orb-engine/src/master_rack.rs
  - docs/master_rack.md
priority: high
type: bug
ordinal: 276000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The user, 2026-12-23: "el modulo saturador de cinta que ya tenemos diseñado, ver porque al mover los potes en caliente con el audio sonando pega unos chasquiditos finos, si eso se podria mejorar" (moving the tape saturator's knobs while the audio plays makes fine little clicks; can it be improved).

Cause (found by the supervisor by reading the code and with a small simulation). SaturationModule::process builds a new Shaper from DRIVE and WARMTH for every slice. Adaa (master_rack.rs) computes y = (F(x) - f1) / (x - x1), where f1 is the antiderivative at the last sample made with the PREVIOUS shaper. In the first sample after a change the two belong to different curves, and the difference is divided by a small dx: a spike of one sample. Simulated on a 110 Hz sine at 0.3: DRIVE 4 to 4.1 gives a median error of 0.096, 0.86 at the 95th percentile and 19.8 at worst (full scale is 1); 4 to 4.02 gives 0.02, 0.17 and 4.0. With f1 computed again from x1 with the new shaper, the step is 0.0004 (at most 0.0008).

The same happens on every control block when an ORB-LFO2000 cable moves DRIVE or WARMTH.

To do:
1. The history must belong to the curve in use: recompute f1 when the shaper changes.
2. The remaining step of the curve (d, c, k) and of the bias's DC into the DC blocker: ramp the controls or crossfade the two curves over the slice, whichever is clean and cheap. Shaper::new costs 64 tanh, so not once per sample.
3. ACTIVE on and off, and DRIVE crossing 0.01 (where the effect switches off), jump today between dry and wet: check, and smooth them the same way if they click.
4. With still knobs the output stays bit-equal to today's.
5. Look for the same mistake in the other modules (a state computed with old coefficients, unsmoothed gains) by a test that moves each control of each module while a tone plays and measures the largest jump against the still run. Fix the small ones here; list the rest in the notes, with numbers, as a follow-up.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Moving DRIVE, WARMTH and MIX, by hand steps and by an LFO cable, gives no jump above what the slow change itself makes: numbers before and after in the notes, and a test that fails on the present code
- [x] #2 ACTIVE on and off and DRIVE through 0 make no click (test)
- [x] #3 With still controls the output is bit-equal to before; corpus_golden and no_alloc pass; the module's cost with still and with moving controls is measured
- [x] #4 Every control of every module is measured for jumps while it moves; the findings are in the notes, and what is not fixed here is a new task
- [x] #5 docs/master_rack.md explains the smoothing
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. master_rack/moving.rs (test only): a harness that moves a control by hand steps (735 frames per call), by jumps and by an LFO cable and reads the largest second difference of the output against still runs; the failing tests of SATURATION; the survey of every control and the cost, both #[ignore]d.
2. SATURATION: DRIVE and WARMTH glide like the rack's other knobs (one-pole, 10 ms), advanced once per 32 samples of the module's own grid; within the 32 samples the output crosses linearly from the curve in use to the next one, each with its own ADAA history (F of the last sample recomputed with the new curve). Snaps to the knob, then one cached curve: a still knob keeps every bit.
3. ACTIVE and DRIVE through 0.01: the wet part fades in and out over 10 ms (smoothstep), a unit that comes on starts with a fresh history.
4. Survey: apply the same fade where it is a few lines and safe (ACTIVE of COMPRESSOR and ORB-ClassComp, ORB-Rotary's unsmoothed BLEND and MIC DISTANCE); the rest in one follow-up task.
5. equivalence.rs: the frozen copy keeps the old clicks, so its scenarios hold these controls still (random positions as before) and move all the others.
6. docs/master_rack.md, tests, corpus_golden, no_alloc, cost before and after.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-a401e277eabd9ca45

Reproduced on the present code (moving.rs; the measure is the largest second difference of the output: a step reads its height, a one-sample spike twice its height; MIX 100 %, DRIVE 4, WARMTH 0.7).
BEFORE, tone 110 Hz at 0.3 / bass-heavy mix (still: tone at most 0.00013, mix at most 0.00085):
- DRIVE drag of 0.02 per UI frame 0.52 / 4.9; 0.1 per frame 2.4 / 19.4; 1.0 per frame 20.3 / 109; jumps 1 to 9 75.9 / 507; LFO cable 3 Hz 65.6 / 252
- WARMTH drag of 0.002 per frame 0.096 / 0.54; 0.01 per frame 1.24 / 9.8; 0.1 per frame 10.4 / 50.7; jumps 58.9 / 159; cable 48.9 / 114
- MIX: no click (0.000095 / 0.00051 at most)
- ACTIVE (DRIVE 4) 0.038 / 0.23, by a cable 0.031 / 0.079; DRIVE 0 to 4 and back 0.035 / 0.25; DRIVE drag around 0 0.74 / 6.95
- cost per block of 32: still 2353 ns, DRIVE moving 2473 ns, off 959 ns (it built the curve while off too)

AFTER, same runs, tone / mix (each at or near its still run):
- DRIVE drag 0.00013 / 0.00077, jumps 1 to 9 0.00030 / 0.00084, cable 0.00013 / 0.00074
- WARMTH drag 0.000088 / 0.00053, jumps 0.00015 / 0.00054, cable 0.000084 / 0.00053
- MIX unchanged (it was smoothed already)
- ACTIVE 0.000079 / 0.00052, by a cable 0.000078 / 0.00052; DRIVE 0 to 4 and back 0.00011 / 0.00052; DRIVE drag around 0 0.000082 / 0.00049
- cost per block of 32 (three runs within 10 ns): still 1564 ns (the curve is computed once), moving 3908 ns (two curves; 0.54 % of real time, +1435 ns), off 178 ns
SATURATION now follows its knobs in about 10 ms (one-pole), as the rack's gains; a cable on DRIVE is smoothed the same way.
Also smoothed here (small): ACTIVE of COMPRESSOR 0.077 / 0.16 to 0.00008 / 0.00055 and of ORB-ClassComp 0.16 / 0.50 to 0.00008 / 0.00048 (OnFade); ORB-Rotary BLEND jump 0.15 to 0.00038, drag 0.0059 to 0.00017, MIC DISTANCE jump 0.035 to 0.00018 (Smooth per sample).
The frozen copy (master_rack/legacy) clicks on these seven controls, so equivalence.rs holds them still within a scenario (HELD), at random positions; the other controls and cables move as before.
Survey of every control (moving.rs, survey_every_control; ignored test that prints): clean are MASTER IN's TRIM, STEREO's WIDTH, all of COMPRESSOR, all of ORB-ClassComp but SOLO, the mixer (only channel 1 is wired in the harness, the others run the same code), the MIX, LEVEL and VOLUME knobs, ORB-Rotary's speed controls and DOPPLER. The one-pole gains add up to 0.002 on a jump of half their range at once: the corner of a 10 ms glide, not a click. The rest click and are task-270 with the numbers: the switches of ORB-EQ1, STEREO, ORB-Vinyl, ORB-Rotary, ORB-LIMAX and SOLO (0.02 to 4), and the knobs of the EQ bands, WOW, WEAR, FLUTTER, ORB-Rotary DRIVE and X-OVER, CEILING and the SOFT CLIP amount.
Limits of the survey: ORB-Vinyl's CRACKLE, DENSITY and HISS and F38-BCSH's RATE, BITS, MODE and ACTIVE make steps or noise of their own that hide a jump. ORB-LFO2000's own controls have no audio: what they move is the cable column. The rack's POWER is a hard bypass by design and was not measured.

ORB-ClassComp's ATTACK jumped over half its range reads 0.0014 on the mix (still 0.00016): the gain reduction starts to move faster, no step in the signal; left as it is.

Review, 2026-12-23: SEND BACK for one sentence of docs/master_rack.md (it said that every gain control is smoothed; ORB-EQ1's band GAIN is not). Corrected by the supervisor, docs only; the code had no defect.

Merged by @supervisor on 2026-12-23 after review (MERGE, round 2). Supervisor's run on 2af8577 (later amends are docs and backlog only): 1154 passed, 0 failed, 13 ignored in 80 programs; corpus_golden 4, no_alloc 3; clippy and nightly fmt clean.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
SATURATION no longer clicks when DRIVE or WARMTH moves, by hand or by a cable, nor when ACTIVE switches or DRIVE passes 0. The cause was the antiderivative kept from the previous curve and differenced against the new one's; each curve now has its own history, the knobs glide in 10 ms (a step per 32 samples, the output crossing between the two curves), and the switch fades in 10 ms. A still knob keeps every bit.

Largest second difference on a 110 Hz sine at 0.3: DRIVE drag of 0.1 per UI frame 2.4 to 0.00013 (still run 0.00013), LFO cable 65.6 to 0.00013, WARMTH cable 48.9 to 0.00008, ACTIVE 0.038 to 0.00008. Cost per block of 32: still 2.35 to 1.56 us, moving 2.47 to 3.91 us (0.54 % of real time).

The same fade went into the ACTIVE of COMPRESSOR and ORB-ClassComp, and ORB-Rotary's BLEND and MIC DISTANCE are smoothed. Every other control was measured; those that still click are task-270.

Tests: cargo test -p orb-engine all pass (341 unit tests, five new; the saturation ones fail on the code before); corpus_golden and no_alloc pass in release; clippy -D warnings and nightly fmt clean. ORB_CD_ISO was not set, so what needs the CD image was skipped. Branch worktree-agent-a401e277eabd9ca45, one commit.
<!-- SECTION:FINAL_SUMMARY:END -->
