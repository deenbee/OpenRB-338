---
id: TASK-270
title: >-
  Master Rack: the controls of ORB-EQ1, STEREO, ORB-Vinyl, ORB-Rotary and
  ORB-LIMAX that still click when they move
status: Done
assignee:
  - '@agent-complex'
created_date: '2026-12-23T23:35:33Z'
updated_date: '2026-12-24T21:49:17Z'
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
- [x] #1 Every control in the list, moved by hand, by a jump and by an LFO cable, reads no more than its still run plus 0.0006 in moving.rs, or its note says why the jump is the sound the control is meant to make
- [x] #2 Tests in moving.rs that fail on the code before this task
- [x] #3 With still controls the output is bit-equal to before (equivalence.rs, with the smoothed controls in HELD); corpus_golden and no_alloc pass
- [x] #4 The cost per block of each changed module is measured, still and moving
- [x] #5 docs/master_rack.md says which controls are smoothed and how
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. moving.rs first: tests of every control in the list (hand drag, jump, LFO cable; tone and bass mix) with the bound of AC #1 (still + 0.0006), run on the present code to see them fail; the survey before; costs per block of each module before.
2. Filters (ORB-EQ1's bands, cuts and SUB CLEAN, STEREO's bass mono, ORB-Vinyl's cartridge, ORB-Rotary's crossover): a Filter that at rest is today's TDF2 biquad bit for bit, and while a knob glides (two one-poles of 5 ms, a step per 32 samples of its own grid) runs in direct form 1 with the coefficients interpolated per sample, because its state is the signal's history and not a product of the old coefficients. A band or cut that comes and goes (ON, target, gain through 0 dB) fades its share in 10 ms (OnFade) and starts from the present signal.
3. Unit switches: OnFade for ORB-EQ1, STEREO, F38-BCSH, SOLO; F38-BCSH's MODE crosses two crushers for 10 ms.
4. ACTIVE of the delaying units by hand: no duck (a silence of 3 ms) but a crossfade of the old and the new timeline: the rack keeps the timeline it runs and, when a switch changes it, every place that waits (the module, the mixer's lines, ORB-ClassComp's key) crosses in the same 10 ms.
5. Depths, CEILING, SOFT CLIP amount, preamp: glide per sample (same two one-poles; one pole leaves a corner above the bound). ORB-LIMAX's switch: the gain stage comes in before the boost and leaves after it.
6. Compressors: measure stale against reset gain reduction, then decide.
7. equivalence.rs HELD, survey and cost after, docs, full tests, corpus_golden, no_alloc.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
From the review of task-269: COMPRESSOR and ORB-ClassComp come back on with the gain reduction and sidechain state of the moment they were switched off (older than task-269; the fade hides the switch). Decide here whether to reset it.

Branch: worktree-agent-a4aada628279477f9 (on integ-rack 51d49d1)

SURVEY, before -> after (moving.rs, `survey_every_control`; largest second difference; each cell is drag jump cable on the tone / drag jump cable on the bass mix; "still" is the control not moving):

- eq.sub_clean.enabled: 0.42418 0.38957 0.38853 / 1.71341 1.46156 1.34162 -> 0.00038 0.00038 0.00038 / 0.00137 0.00138 0.00131 (still 0.00030 / 0.00121)
- eq.sub_clean.cutoff_hz: 0.00032 0.00161 0.00030 / 0.00121 0.00348 0.00122 -> 0.00029 0.00030 0.00029 / 0.00121 0.00121 0.00121 (still 0.00029 / 0.00121)
- eq.enabled: 0.87642 0.89703 0.88296 / 2.13010 1.95632 2.15472 -> 0.00033 0.00033 0.00033 / 0.00127 0.00122 0.00124 (still 0.00029 / 0.00121)
- eq.low_cut.enabled: 0.70789 0.70794 0.68914 / 1.44007 1.42991 1.46100 -> 0.00033 0.00033 0.00033 / 0.00129 0.00127 0.00121 (still 0.00029 / 0.00121)
- eq.low_cut.freq: 0.00056 0.01278 0.00032 / 0.00137 0.02744 0.00127 -> 0.00029 0.00030 0.00029 / 0.00118 0.00119 0.00118 (still 0.00029 / 0.00119)
- eq.low_cut.steep: 0.46984 0.46238 0.46238 / 1.96479 1.85496 1.51536 -> 0.00033 0.00033 0.00033 / 0.00126 0.00127 0.00123 (still 0.00029 / 0.00121)
- eq.high_cut.enabled: 0.36956 0.36956 0.61373 / 1.19729 1.01042 1.41717 -> 0.00029 0.00029 0.00029 / 0.00121 0.00121 0.00121 (still 0.00029 / 0.00121)
- eq.high_cut.freq: 0.01897 0.85757 0.00429 / 0.02679 1.53587 0.01019 -> 0.00029 0.00030 0.00029 / 0.00121 0.00122 0.00121 (still 0.00029 / 0.00121)
- eq.high_cut.steep: 0.36966 0.36966 0.36886 / 0.82923 0.65725 0.62908 -> 0.00029 0.00029 0.00029 / 0.00121 0.00121 0.00121 (still 0.00029 / 0.00121)
- eq.band1.enabled: 0.29307 0.29218 0.29200 / 1.05357 1.05575 0.97501 -> 0.00032 0.00032 0.00032 / 0.00126 0.00125 0.00122 (still 0.00029 / 0.00121)
- eq.band1.freq: 0.01675 0.23205 0.00305 / 0.02224 0.58630 0.00752 -> 0.00050 0.00057 0.00051 / 0.00227 0.00228 0.00228 (still 0.00050 / 0.00228)
- eq.band1.gain_db: 0.01090 0.00422 0.01022 / 0.02728 0.01246 0.02391 -> 0.00029 0.00030 0.00029 / 0.00120 0.00121 0.00120 (still 0.00029 / 0.00121)
- eq.band1.q: 0.00034 0.00473 0.00030 / 0.00129 0.01689 0.00120 -> 0.00029 0.00029 0.00029 / 0.00121 0.00121 0.00121 (still 0.00029 / 0.00121)
- eq.band1.target: 0.56657 0.51007 0.71171 / 1.44511 1.53033 0.98984 -> 0.00034 0.00032 0.00034 / 0.00127 0.00124 0.00125 (still 0.00032 / 0.00125)
- eq.band2.enabled: 0.29853 0.33615 0.33552 / 1.36128 1.49443 1.36679 -> 0.00032 0.00032 0.00032 / 0.00126 0.00123 0.00123 (still 0.00029 / 0.00121)
- eq.band2.freq: 0.00543 0.29645 0.00120 / 0.01152 0.41603 0.00423 -> 0.00046 0.00062 0.00046 / 0.00184 0.00177 0.00182 (still 0.00045 / 0.00157)
- eq.band2.gain_db: 0.01264 0.00538 0.01271 / 0.03421 0.02211 0.06414 -> 0.00029 0.00030 0.00029 / 0.00120 0.00121 0.00120 (still 0.00029 / 0.00121)
- eq.band2.q: 0.00043 0.00273 0.00033 / 0.00124 0.00692 0.00125 -> 0.00033 0.00033 0.00033 / 0.00124 0.00125 0.00124 (still 0.00033 / 0.00125)
- eq.band2.target: 0.49884 0.46339 0.61189 / 1.30649 2.03888 1.52857 -> 0.00034 0.00032 0.00034 / 0.00124 0.00122 0.00125 (still 0.00031 / 0.00124)
- eq.band3.enabled: 0.85282 0.86021 0.89761 / 1.49414 1.27603 1.39563 -> 0.00032 0.00032 0.00032 / 0.00124 0.00121 0.00122 (still 0.00029 / 0.00121)
- eq.band3.freq: 0.00648 0.36828 0.00142 / 0.02182 0.66889 0.00609 -> 0.00030 0.00047 0.00030 / 0.00178 0.00176 0.00180 (still 0.00029 / 0.00152)
- eq.band3.gain_db: 0.02373 0.01854 0.03056 / 0.02204 0.04922 0.03419 -> 0.00029 0.00030 0.00029 / 0.00120 0.00121 0.00120 (still 0.00029 / 0.00121)
- eq.band3.q: 0.00052 0.00571 0.00034 / 0.00173 0.02261 0.00134 -> 0.00029 0.00029 0.00029 / 0.00125 0.00126 0.00125 (still 0.00029 / 0.00126)
- eq.band3.target: 0.88058 1.28919 0.89274 / 1.31622 2.24606 1.04570 -> 0.00032 0.00032 0.00032 / 0.00121 0.00121 0.00123 (still 0.00029 / 0.00123)
- eq.band4.enabled: 0.85573 0.85509 0.90641 / 1.25983 0.73473 0.83327 -> 0.00032 0.00032 0.00032 / 0.00122 0.00121 0.00121 (still 0.00029 / 0.00121)
- eq.band4.freq: 0.01281 0.73203 0.00276 / 0.02796 0.99459 0.00725 -> 0.00045 0.00060 0.00045 / 0.00172 0.00169 0.00172 (still 0.00045 / 0.00145)
- eq.band4.gain_db: 0.02774 0.04442 0.03509 / 0.02019 0.08930 0.01658 -> 0.00029 0.00030 0.00029 / 0.00119 0.00121 0.00120 (still 0.00029 / 0.00121)
- eq.band4.q: 0.00111 0.01971 0.00045 / 0.00295 0.05066 0.00156 -> 0.00033 0.00033 0.00033 / 0.00126 0.00126 0.00125 (still 0.00033 / 0.00126)
- eq.band4.target: 0.67166 1.26289 0.76330 / 0.99290 1.44176 0.77718 -> 0.00032 0.00032 0.00032 / 0.00121 0.00121 0.00122 (still 0.00031 / 0.00122)
- eq.band5.enabled: 0.28663 0.28663 0.31282 / 0.46068 0.38395 0.38108 -> 0.00030 0.00030 0.00030 / 0.00121 0.00121 0.00121 (still 0.00029 / 0.00121)
- eq.band5.freq: 0.01806 0.98271 0.00349 / 0.02842 1.12768 0.00759 -> 0.00058 0.00076 0.00058 / 0.00121 0.00108 0.00120 (still 0.00058 / 0.00110)
- eq.band5.gain_db: 0.01192 0.18957 0.00418 / 0.01241 0.39230 0.00343 -> 0.00029 0.00030 0.00029 / 0.00118 0.00121 0.00119 (still 0.00029 / 0.00121)
- eq.band5.q: 0.00458 0.10813 0.00119 / 0.00976 0.22466 0.00312 -> 0.00030 0.00030 0.00030 / 0.00122 0.00122 0.00122 (still 0.00030 / 0.00122)
- eq.band5.target: 0.19929 0.34031 0.20291 / 0.31057 0.40664 0.21921 -> 0.00031 0.00030 0.00031 / 0.00121 0.00121 0.00121 (still 0.00030 / 0.00121)
- eq.band6.enabled: 1.30189 1.30189 2.20750 / 3.92386 3.40767 4.16005 -> 0.00030 0.00030 0.00030 / 0.00122 0.00121 0.00121 (still 0.00029 / 0.00121)
- eq.band6.freq: 0.03945 0.80239 0.00684 / 0.06350 1.64180 0.01487 -> 0.00041 0.00041 0.00041 / 0.00210 0.00212 0.00211 (still 0.00041 / 0.00212)
- eq.band6.gain_db: 0.06805 1.98919 0.02289 / 0.11583 4.03496 0.03377 -> 0.00029 0.00030 0.00029 / 0.00121 0.00121 0.00121 (still 0.00029 / 0.00121)
- eq.band6.q: 0.00862 0.22723 0.00203 / 0.01789 0.45375 0.00483 -> 0.00029 0.00029 0.00029 / 0.00120 0.00121 0.00120 (still 0.00029 / 0.00121)
- eq.band6.target: 1.71269 1.53854 1.60743 / 3.40985 4.01926 2.33326 -> 0.00030 0.00030 0.00030 / 0.00126 0.00125 0.00128 (still 0.00030 / 0.00128)
- stereo.enabled: 0.15877 0.15854 0.16512 / 0.27210 0.19554 0.23614 -> 0.00009 0.00009 0.00009 / 0.00053 0.00053 0.00053 (still 0.00007 / 0.00053)
- stereo.bass_mono: 0.15877 0.15854 0.16512 / 0.27210 0.19554 0.23614 -> 0.00010 0.00010 0.00010 / 0.00054 0.00053 0.00053 (still 0.00007 / 0.00053)
- stereo.bass_mono_hz: 0.00010 0.00177 0.00008 / 0.00053 0.00204 0.00053 -> 0.00008 0.00008 0.00008 / 0.00053 0.00053 0.00053 (still 0.00008 / 0.00053)
- stereo.width: 0.00008 0.00018 0.00008 / 0.00057 0.00059 0.00057 -> 0.00008 0.00018 0.00008 / 0.00057 0.00059 0.00057 (still 0.00008 / 0.00058)
- vinyl.enabled: 0.52927 0.54519 0.00038 / 0.67620 0.55540 0.00106 -> 0.00010 0.00010 0.00038 / 0.00048 0.00049 0.00106 (still 0.00007 / 0.00048)
- vinyl.cartridge: 0.52086 0.18404 0.51081 / 0.56873 0.21372 0.63118 -> 0.00007 0.00007 0.00007 / 0.00047 0.00046 0.00048 (still 0.00006 / 0.00049)
- vinyl.rpm45: 0.02063 0.01958 0.01492 / 0.03038 0.02624 0.01653 -> 0.00006 0.00006 0.00006 / 0.00045 0.00045 0.00045 (still 0.00006 / 0.00045)
- vinyl.wow: 0.00291 0.15909 0.00128 / 0.00397 0.18905 0.00224 -> 0.00006 0.00006 0.00006 / 0.00045 0.00046 0.00046 (still 0.00006 / 0.00045)
- vinyl.flutter: 0.00021 0.00768 0.00010 / 0.00054 0.00864 0.00048 -> 0.00006 0.00006 0.00006 / 0.00045 0.00045 0.00045 (still 0.00006 / 0.00045)
- vinyl.wear: 0.00291 0.15609 0.00091 / 0.00441 0.20851 0.00129 -> 0.00006 0.00006 0.00006 / 0.00046 0.00046 0.00046 (still 0.00006 / 0.00046)
- bitcrush.enabled: 0.01978 0.01978 0.02139 / 0.03145 0.03137 0.03144 -> 0.01566 0.01566 0.01566 / 0.01586 0.03137 0.02939 (still 0.01566 / 0.03145)
- bitcrush.mode: 0.02520 0.01730 0.02208 / 0.03138 0.03145 0.03145 -> 0.01569 0.01566 0.01569 / 0.03130 0.03145 0.03143 (still 0.01569 / 0.03145)
- rotary.enabled: 0.42412 0.42481 0.00051 / 0.67620 0.55051 0.00114 -> 0.00018 0.00018 0.00051 / 0.00109 0.00113 0.00114 (still 0.00017 / 0.00112)
- rotary.drive: 0.00453 0.16605 0.00165 / 0.00474 0.16100 0.00318 -> 0.00076 0.00094 0.00092 / 0.00370 0.00367 0.00339 (still 0.00094 / 0.00427)
- rotary.crunch: 0.21646 0.21646 0.14084 / 0.16004 0.14988 0.17542 -> 0.00068 0.00068 0.00068 / 0.00330 0.00346 0.00346 (still 0.00068 / 0.00346)
- rotary.xover_hz: 0.00110 0.04232 0.00037 / 0.00128 0.04046 0.00113 -> 0.00018 0.00021 0.00019 / 0.00112 0.00111 0.00112 (still 0.00019 / 0.00112)
- classcomp.solo: 0.27926 0.27926 0.28553 / 0.57979 0.55526 0.36646 -> 0.00006 0.00006 0.00006 / 0.00045 0.00044 0.00044 (still 0.00005 / 0.00044)
- limiter.enabled: 0.50495 0.50495 0.29870 / 0.68636 0.51276 0.40137 -> 0.00016 0.00017 0.00016 / 0.00087 0.00088 0.00083 (still 0.00015 / 0.00078)
- limiter.ceiling_db: 0.00015 0.00015 0.00015 / 0.00200 0.05852 0.00190 -> 0.00015 0.00015 0.00015 / 0.00075 0.00071 0.00069 (still 0.00015 / 0.00074)
- limiter.soft_clip: 0.00015 0.00015 0.00015 / 0.27728 0.27446 0.01078 -> 0.00015 0.00015 0.00015 / 0.00097 0.00115 0.00114 (still 0.00015 / 0.00121)
- limiter.soft_clip_amount: 0.00041 0.00231 0.00019 / 0.00236 0.07352 0.00171 -> 0.00015 0.00015 0.00015 / 0.00164 0.00186 0.00164 (still 0.00015 / 0.00186)

Every control of the list is within its still run + 0.0006. Closest: vinyl.enabled by a cable on the mix, 0.00106 against 0.00048. Not in the list and left alone, over the bound on a jump: gains on one one-pole (eq.output_db 0.0046 / 0.010, compressor.makeup_db 0.0011 / 0.0022, classcomp.output_db 0.0017 / 0.0020, limiter.boost_db 0.0012 / 0.0015, rotary.volume_db, bitcrush.level_db, classcomp.input_db; classcomp.attack_ms on the mix 0.0014). input.pad was fixed by task-268 and is as it was.

THE JUMP THAT IS THE SOUND: F38-BCSH's ACTIVE and MODE are smoothed (10 ms), but the measure sees mostly the crusher's own steps (still 0.0157 / 0.031), so it says little about them. RATE and BITS are not smoothed: their steps are the effect.

WHAT THE LISTENER HEARS
- ACTIVE of ORB-Vinyl, ORB-Rotary and ORB-LIMAX by hand: a 10 ms crossfade from the old latency to the new one, so a short comb coloring; no gap and no click. The duck of a plan change was not used. On white noise in windows of 64 samples (`a_latency_change_leaves_no_hole`) the lowest level is -1.1 dB still, -2.4 to -3.4 dB in the crossing, -12.0 dB in the duck, and silence (-185 dB) for ORB-Vinyl's switch before this task. The mixer's compensation lines and ORB-ClassComp's key cross in the same 10 ms.
- WOW, FLUTTER and 45 RPM settle in about 0.1 s, as a small pitch bend.
- ORB-LIMAX's switch takes 20 ms: the limiting stage first, then BOOST and SOFT CLIP; off in reverse. Before, a cable on its ON let the boost through unlimited (peak 3.18 with a ceiling of 0.99; now 0.989, `the_limiter_switches_without_a_burst`).
- A switch turned back during its fade waits for its end, at most 10 ms.

COMPRESSORS: decided to reset the gain reduction and the sidechain when they come back on. Measured against a compressor that always had the same level (110 Hz, -24 dB, 8:1, `a_compressor_comes_back_without_its_old_reduction`). Off in a loud part and on in a quiet one, stale: 13.2 dB (ORB-VCA200) and 14.3 dB (ORB-ClassComp) too low, and still over 1 dB low 500 ms later; reset: 0.0 dB from the first window. On in a loud part, stale: 0.0 dB; reset: 5.0 dB too loud after the fade, under 1 dB after 30 ms (the attack). The stale state is right only when the level did not change while it was off.

COST, ns per block of 32 samples (725,600 ns of real time), median of 4 alternated runs of the old and the new build on this machine (`rack_cost`; "by hand" = settings every UI frame; every unit off included, 1800 -> 2210):

| unit | still before -> after | by hand | cables |
|---|---|---|---|
| ORB-EQ1, everything on | 2550 -> 3610 | 2650 -> 4960 | 4610 -> 6360 |
| 4 x ORB-EQ1, the worst case | 5500 -> 8130 (1.1 %) | 5420 -> 13390 (1.8 %) | 9640 -> 16550 (2.3 %) |
| STEREO | 1850 -> 2430 | 1890 -> 2650 | 2580 -> 3360 |
| ORB-Vinyl | 4690 -> 5040 | 4830 -> 5320 | 5420 -> 5930 |
| F38-BCSH | 1980 -> 2410 | 2240 -> 2520 | 2670 -> 3120 |
| ORB-Rotary | 4570 -> 5190 | 4570 -> 7050 | 5300 -> 7700 |
| ORB-LIMAX | 5680 -> 5990 | 5800 -> 6170 | 6400 -> 6720 |
| ORB-ClassComp (3 runs) | 2820 -> 3390 | 2430 -> 3120 | 3310 -> 3970 |

FAILED ON THE WAY
- Fades that turned around midway: a corner, 0.0018 to 0.0044 with a switch moved every UI frame. OnFade now finishes first.
- One one-pole for the glides: its starting corner is over the bound; two in a row are not.
- `Crossing::path` copied the 1 KB timeline per step and slice: +1300 ns with every unit off. It borrows it now, and compares it once per call.
- ORB-Vinyl primed itself on an empty call, and seed 184 of equivalence.rs differed.

OLD TESTS CHANGED: equivalence.rs holds the smoothed controls still (HELD, `eq.band*`), ORB-ClassComp's KEY and HPF too while SOLO is on, its cable into limiter.enabled has no trim, and its settings changes no longer add or remove a delaying unit from the path in the middle of a scenario (the frozen copy jumps there). orb-ui's tests/old_rack_files.rs: 8 of 10 old rack files and the 7 factory presets keep their hashes; e_cv_cables.rbr and i_v2.rbr, whose cables move SUB CLEAN's cutoff and switch, have new ones, because those moves clicked. With their cables pulled out both render the same hash on 51d49d1 and here, and the test now checks that too (STILL). A song saved with cables into a smoothed control sounds different from before while it moves, that is, without the clicks. No other old test's expectation changed.

ORB-ClassComp's KEY and HPF WITH SOLO ON were not in the list and clicked the same way (KEY 0.19 0.19 0.21 / 0.50 0.39 0.44, HPF 0.38 on the tone); done here too. What SOLO lets hear crosses from the old key to the new one in 10 ms; the detector still takes the new key at once, so with SOLO off nothing changed. After: 0.00009 / 0.00050 (still 0.00007 / 0.00048). Test `the_key_does_not_click_in_solo`.

REPRODUCE: `cargo test --release -p orb-engine --lib -- --ignored --nocapture survey` and `... rack_cost`. The "before" numbers are 51d49d1 with this moving.rs.

TESTS: orb-engine, orb-player and orb-ui in full (debug, --no-fail-fast): 968 passed, 1 failed (old_rack_files, above; it passes since its update), 10 ignored. Release corpus_golden 4 passed, no_alloc 3 passed. clippy -D warnings and nightly fmt --check clean. ORB_CD_ISO is not set here, so the tests that need the CD image skip. Nobody has listened to it: all by measurement. orb-engine's unit tests took 162 s in debug on a busy machine; moving.rs has the slowest ones (the time before was not measured).

Supervisor: reviewer verdict MERGE on 82f8836; its comment and doc points are done. Checked on the base 51d49d1: with the new old_rack_files.rs only the two files whose cables move SUB CLEAN differ, and both STILL hashes match the old engine. Checks with task-221 (80e0c59): 1222 passed, 0 failed, 14 ignored (80 programs); corpus_golden 4 and no_alloc 3 in release. Not listened to yet.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
The Master Rack controls of the list no longer click. By hand, by a jump and by a cable each reads at most its still run + 0.0006 (before: up to 2.2 on the tone and 4.2 on the mix). Filters glide (glide.rs), switches fade for 10 ms, and the ACTIVE of ORB-Vinyl, ORB-Rotary and ORB-LIMAX crosses between the two latencies with no gap instead of ducking. ORB-VCA200 and ORB-ClassComp come back on without their old gain reduction. ORB-ClassComp's KEY and HPF with SOLO on, found on the way, are done too.

With still controls every bit is as before (equivalence.rs, corpus_golden, 8 of 10 old rack files and the presets; the other two move SUB CLEAN by cable, and are equal with the cables out).

Cost of the worst case, four ORB-EQ1 with everything on: 0.8 to 1.1 % of real time still, 0.7 to 1.8 % by hand, 1.3 to 2.3 % under cables.

Branch worktree-agent-a4aada628279477f9, one commit on 51d49d1. Tests in the notes.
<!-- SECTION:FINAL_SUMMARY:END -->
