---
id: TASK-270
title: >-
  Master Rack: the controls of ORB-EQ1, STEREO, ORB-Vinyl, ORB-Rotary and
  ORB-LIMAX that still click when they move
status: To Do
assignee:
  - '@agent-complex'
created_date: '2026-12-23T23:35:33Z'
updated_date: '2026-12-23T23:43:24Z'
labels:
  - engine
milestone: m-9
dependencies:
  - TASK-269
references:
  - crates/orb-engine/src/master_rack/modules.rs
  - crates/orb-engine/src/master_rack/moving.rs
  - docs/master_rack.md
priority: medium
type: bug
ordinal: 277000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
task-269 took the clicks out of SATURATION, of the ACTIVE of COMPRESSOR and ORB-ClassComp and of ORB-Rotary's BLEND and MIC DISTANCE, and measured every control of every module while it moves. This task is the rest of that list.

The measure: the largest second difference of the output on a 110 Hz sine at 0.3 / on a bass-heavy mix (a step of the waveform reads its height; still runs read about 0.0003 / 0.0012 in ORB-EQ1 and 0.0001 to 0.0002 / 0.0005 to 0.0011 elsewhere). 'drag' is 1 % of the turn per UI frame, 'jump' a quarter to three quarters of the turn at once (a double click, a preset). Print the table again with: cargo test --release -p orb-engine --lib -- --ignored --nocapture survey

Switches and selectors (each flip jumps between two signals, or takes up a filter whose state is stale):
- ORB-EQ1: ACTIVE 0.90 / 2.2; SUB CLEAN on 0.42 / 1.7; LOW CUT on 0.71 / 1.5, its slope 0.47 / 2.0; HIGH CUT on 0.61 / 1.4, its slope 0.37 / 0.83; a band's on 0.29 to 2.2 / 0.46 to 4.2; a band's STEREO/MID/SIDE 0.20 to 1.7 / 0.31 to 4.0
- STEREO: ACTIVE and BASS MONO 0.17 / 0.27
- ORB-Vinyl: ACTIVE by hand 0.55 / 0.68 (by a cable it is clean); cartridge 0.52 / 0.63; 45 RPM 0.021 / 0.030
- ORB-Rotary: ACTIVE by hand 0.42 / 0.68 (by a cable it is clean); CRUNCH 0.22 / 0.18
- ORB-ClassComp: SOLO 0.29 / 0.58
- ORB-LIMAX: ACTIVE 0.50 / 0.69 by hand, 0.30 / 0.40 by a cable; SOFT CLIP 0.28 on the mix
- The ACTIVE of ORB-Vinyl, ORB-Rotary and ORB-LIMAX by hand also moves the rack's latency (192, 40 and 64 samples), so a plain dry/wet fade is not enough: the duck of a plan change (SWAP_FADE) is a candidate.
- F38-BCSH's ACTIVE and MODE switch hard between dry and crushed (read in the code; the crusher's own steps hide it in the measure).

Knobs (drag; jump):
- ORB-EQ1: a band's GAIN 0.011 to 0.068 / 0.012 to 0.12 on a drag through 0 dB (below 0.01 dB the band is skipped and its state goes stale), jump up to 2.0 / 4.0; FREQ drag 0.005 to 0.039 / 0.012 to 0.064, jump up to 0.98 / 1.6; Q drag up to 0.0086 / 0.018, jump up to 0.23 / 0.45; HIGH CUT's FREQ drag 0.019 / 0.027, jump 0.86 / 1.5; LOW CUT's FREQ jump 0.013 / 0.027
- ORB-Vinyl: WOW and WEAR drag 0.0029 / 0.004, jump 0.16 / 0.2 (the delay jumps with the depth); FLUTTER jump 0.008 / 0.009
- ORB-Rotary: DRIVE drag 0.0045, jump 0.17; X-OVER drag 0.0011, jump 0.042
- ORB-LIMAX: CEILING drag 0.002, jump 0.059 (mix); SOFT CLIP's amount jump 0.0023 / 0.074
- Small, only on a jump: SUB CLEAN's cutoff 0.0016 / 0.0035, BASS MONO's frequency 0.0018 / 0.0020

What to do, from the likely causes:
1. Switches: OnFade and fade_to (master_rack.rs, task-269) are the ready fade; a filter that comes on runs all the time, or starts fresh under the fade.
2. Filters: run the bands through 0 dB instead of skipping them (check that a band at 0 dB stays the identity bit for bit), and glide frequency, gain and Q per control block, with the coefficients interpolated or two filters crossed.
3. Depths, ceiling and preamp gains: Smooth per sample.
A still control keeps every bit. The frozen copy in master_rack/legacy keeps the old jumps: add each control smoothed here to HELD in equivalence.rs. Measure the cost: ORB-EQ1 has 6 bands and 2 cuts.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Every control in the list, moved by hand, by a jump and by an LFO cable, reads no more than its still run plus 0.0006 in moving.rs, or its note says why the jump is the sound the control is meant to make
- [ ] #2 Tests in moving.rs that fail on the code before this task
- [ ] #3 With still controls the output is bit-equal to before (equivalence.rs, with the smoothed controls in HELD); corpus_golden and no_alloc pass
- [ ] #4 The cost per block of each changed module is measured, still and moving
- [ ] #5 docs/master_rack.md says which controls are smoothed and how
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
From the review of task-269: COMPRESSOR and ORB-ClassComp come back on with the gain reduction and sidechain state of the moment they were switched off (older than task-269; the fade hides the switch). Decide here whether to reset it.
<!-- SECTION:NOTES:END -->
