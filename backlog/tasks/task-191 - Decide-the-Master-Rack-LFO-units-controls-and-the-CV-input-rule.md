---
id: TASK-191
title: 'Decide: the Master Rack LFO unit''s controls and the CV input rule'
status: Done
assignee:
  - '@pingw33n'
created_date: '2026-12-08T23:03:29Z'
updated_date: '2026-12-08T23:09:44Z'
labels:
  - decision
  - ui
  - engine
milestone: m-8
dependencies: []
references:
  - docs/master_rack.md
  - crates/orb-ui/src/masterrack/back.rs
priority: high
type: spike
ordinal: 206000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why

The user wants a modulation unit in the Master Rack: two LFOs whose CV outputs are patched with cables, on the back of the rack, into CV inputs that every Master Rack unit has for each of its knobs and switches, each input with a small gain trim knob next to its jack (the way hardware-style software racks are patched). The user gave a screenshot of a commercial two-LFO rack device only as an example of the idea; the unit is our own design, names and art, drawn with OpenRB's plate textures. Audio outputs are out of scope: the LFO unit has CV outputs only. This decision fixes what the first version offers, so the engine, UI and file tasks of m-8 implement one agreed list.

## Context

- The Master Rack is a post-process of the engine's mix (docs/master_rack.md section 1): bypass is the original sound bit for bit. Its settings are `orb_engine::master_rack::MasterRackSettings`, sent whole to the player (`Command::MasterRack`) and saved in `.rbr` (crates/orb-ui/src/rack_file.rs).
- The back of the rack already exists (crates/orb-ui/src/masterrack/back.rs, FLIP RACK / Tab): rear plates with audio jacks and fixed audio cables that sag and sway.
- The modulation must be computed in the engine (audio thread), not in the UI, so the live player and the export (`frame/export.rs`) give the same audio, and two renders are equal.

## Questions, options and recommendation

1. **Name and place.** Options: a unit at the top of the rack, before the input unit (it processes no audio, so its place in the chain does not matter); or at the bottom. Name e.g. `ORB-MODLFO` / `ORB-PULSE2`. Recommended: top, under the meters, named `ORB-LFO2`.
2. **Controls per LFO.** Recommended: ON/OFF, RATE (0.01 to 30 Hz free, or a tempo division when SYNC is on), WAVEFORM (sine, triangle, saw up, saw down, square, random step (sample and hold), random smooth), LEVEL (0 to 100 %), PHASE (0 to 360 deg), SHUFFLE (swing of every other cycle, 0 to 75 %), LAG (slew of the output, 0 to 100 %). Plus one cross knob: LFO 2 to LFO 1 RATE (-100 to +100 %), shown with a tooltip such as `LFO2 to LFO1 Rate: 0%`. No envelope sync (the rack has no note events).
3. **Tempo sync.** Recommended: divisions 4 bars, 2 bars, 1 bar, 1/2, 1/4, 1/8, 1/16, 1/32, each with dotted and triplet; synced LFOs follow the song tempo and the song position, so the phase restarts at the same point on every play and render from the start.
4. **Outputs.** Recommended: per LFO two normal and two inverted CV outputs, plus one LFO 1+2 sum output; no audio outputs. One cable per output jack (a second cable from the same signal uses the second jack), one cable per input jack.
5. **What a CV input does.** Recommended: a continuous control gets `value = knob + cv * trim * span`, where cv is -1 to +1, trim is the input's knob (-100 to +100 %, default 50 %), span is the control's full range in its own curve (linear, or logarithmic for frequencies and times), clamped to the range; the knob on the front shows the live value with a ring. A switch or stepped control (bypass, mode, cartridge) toggles or steps where cv crosses a threshold with hysteresis. Smoothing: the modulated values are updated every 32 samples and the rack's existing smoothers keep it free of zipper noise; filter coefficients are recalculated only for the bands that are modulated.
6. **Determinism.** Recommended: the random waveforms use xorshift with a fixed seed reset at the start of a render and at play from the start, like the vinyl unit.

## Recommendation

Accept 1 to 6 as written. The CV of the ReBirth devices (303, 808, 909, effects) is a separate decision (task-192).
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 The final summary lists the unit's name and place, each control with its range, the sync divisions, the outputs, the CV rule for continuous and switch controls, and the seed rule, with the decision date
<!-- AC:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Decided by @pingw33n on 2026-12-08.

1. **Name and place**: `ORB-LFO2000`, at the top of the rack, under the meters (before the input unit). It processes no audio.
2. **Controls per LFO** (as recommended): ON/OFF, RATE (0.01 to 30 Hz free, or a tempo division with SYNC), WAVEFORM (sine, triangle, saw up, saw down, square, random step, random smooth), LEVEL (0 to 100 %), PHASE (0 to 360 deg), SHUFFLE (0 to 75 %), LAG (0 to 100 %). One cross knob LFO 2 to LFO 1 RATE (-100 to +100 %), with a value tooltip (`LFO2 to LFO1 Rate: 0%`). No envelope sync.
3. **Tempo sync** (as recommended): 4 bars, 2 bars, 1 bar, 1/2, 1/4, 1/8, 1/16, 1/32, each also dotted and triplet; follows the song tempo and position.
4. **Outputs**: CV only, no audio outputs. **Eight CV outputs per LFO**: four normal and four inverted (the user asked for 8 per LFO instead of the screenshot's 4), plus one LFO 1+2 sum output. One cable per output jack, one cable per input jack.
5. **CV rule** (as recommended): a continuous control gets `value = knob + cv * trim * span` (cv -1..+1, trim the input's knob -100..+100 %, default 50 %, span the control's full range in its own curve), clamped; the front knob shows the live value. A switch or stepped control toggles or steps when cv crosses a threshold, with hysteresis. Modulated values update every 32 samples; the existing smoothers stay; only modulated filters are recalculated.
6. **Determinism** (as recommended): random waveforms use xorshift with a fixed seed, reset at the start of a render and at play from the start.
<!-- SECTION:FINAL_SUMMARY:END -->
