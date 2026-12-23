---
id: TASK-269
title: 'Master Rack: SATURATION clicks when DRIVE or WARMTH moves while playing'
status: To Do
assignee:
  - '@agent-complex'
created_date: '2026-12-23T23:21:59Z'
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
- [ ] #1 Moving DRIVE, WARMTH and MIX, by hand steps and by an LFO cable, gives no jump above what the slow change itself makes: numbers before and after in the notes, and a test that fails on the present code
- [ ] #2 ACTIVE on and off and DRIVE through 0 make no click (test)
- [ ] #3 With still controls the output is bit-equal to before; corpus_golden and no_alloc pass; the module's cost with still and with moving controls is measured
- [ ] #4 Every control of every module is measured for jumps while it moves; the findings are in the notes, and what is not fixed here is a new task
- [ ] #5 docs/master_rack.md explains the smoothing
<!-- AC:END -->
