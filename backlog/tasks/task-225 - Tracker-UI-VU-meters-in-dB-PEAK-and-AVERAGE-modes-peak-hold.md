---
id: TASK-225
title: 'Tracker UI: VU meters in dB, PEAK and AVERAGE modes, peak hold'
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-17T23:57:20Z'
updated_date: '2026-12-18T23:52:45Z'
labels:
  - ui
milestone: m-5
dependencies:
  - TASK-223
references:
  - crates/orb-ui/src/tracker.rs
  - crates/orb-ui/src/link.rs
  - crates/orb-engine/src/frame/mod.rs
priority: medium
type: enhancement
ordinal: 235000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why

The user (2026-12-17) finds that the tracker's VU meters barely move and often show only two green segments. They asked for a better meter, for example a peak mode, so the meters use their whole height.

## Cause, found by the supervisor

- The tracker's VU bars (crates/orb-ui/src/tracker.rs: `vu_level` about line 395, `vu_bar` about line 2190, `vu_color` about line 2180) show each mixer channel's meter byte (crates/orb-engine/src/frame/mod.rs about line 1012).
- That byte is post-fader: `T[level] * peak`, linear amplitude 0..127, with the peak decaying by 0.92 per mixer update.
- The tracker maps it linearly onto 10 segments with `link::meter_state` (crates/orb-ui/src/link.rs about line 319, `ceil(byte * 10 / 127)`).
- Linear amplitude halves every 6 dB, so -6 dB lights 5 segments, -12 dB lights 3, -18 dB lights 2 and -24 dB lights 1. The channels of a mix usually peak between about -18 and -10 dB, so the meters sit in the first two or three green segments.
- The drum channels' LEDs (`about line 417`) use the same meter.

## What to do (tracker only)

1. **A dB scale.** Map the channel's level to the 10 segments in decibels. Proposed thresholds: -36, -30, -24, -18, -12, -9, -6, -3 and -1 dB, with the 10th segment at 0 dB or above as clip, in red.
   - Keep the green / yellow / orange / red colors, with yellow from about -9 dB, orange from -3 dB and red at clip.
   - Write the thresholds once, as named constants, and document them.
   - The meter byte has a resolution of 1/127 (about -42 dB for 1), which is enough for the -36 dB floor. If the player exposes the channel peaks as floats at no cost, using them is fine too; say which in the notes.
2. **A peak-hold mark.** A thin line at the highest segment reached, held about 1 s, then falling. It is shown on the VU bars of the TB-303s and the PAT columns. For the drum LEDs, decide in the notes whether a hold makes sense.
3. **Display ballistics.** The shown level rises at once and falls smoothly, at about 20 dB per second, so the bar does not flicker. Time-based, so independent of the frame rate.
4. Stopping playback clears the meters and the holds.

## Constraints

- The main panel's meters and ReBirth's master meters keep the original's rule. This is for the tracker only, and `link::meter_state` stays as it is for the panel.
- No engine or audio change; nothing new on the audio thread.
- task-223 (the tracker's ZOOM) and task-224 (its loop displays) change the same file. This task starts after task-223 has merged, and the bars scale with the zoom.

## Tests

- The level-to-segment mapping at each threshold: -36, -12, -6, -1, 0 dB and above.
- The hold: kept for about 1 s, then falls.
- The release: from 10 segments to 0 in the expected time, independent of the frame rate.
- Cleared on stop.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 The tracker's VU bars map the channel level to 10 segments on a dB scale (thresholds as named constants, -36 dB to 0 dB clip), so a channel at -12 dB lights at least 5 segments (test at each threshold)
- [ ] #2 A peak-hold mark stays about 1 s at the highest segment, then falls (test)
- [ ] #3 The shown level rises at once and falls smoothly at a time-based rate independent of the frame rate; stop clears meters and holds (tests)
- [ ] #4 The panel's meters and ReBirth's master meters are unchanged (link::meter_state untouched for them); no engine or audio-thread change
- [ ] #5 The bars scale with the tracker's zoom (task-223); docs describe the scale and the hold
- [ ] #6 A PEAK / AVG switch beside the VU checkbox: PEAK as described, AVG with about 300 ms averaging on the same dB scale; both keep the peak hold (tests of both ballistics)
- [ ] #7 The mode is stored as tracker_vu_mode in ui.toml and restored at start; missing or bad gives peak (test)
- [ ] #8 With a machine switched off (each of the four) or its mixer level at 0, the tracker lights none of its meters, LEDs or holds while playing (tests through the app)
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Added by the supervisor from the user's answer (2026-12-17, "agrega promedio y modo peak"): a mode switch beside the tracker's VU checkbox, PEAK and AVG.
- PEAK: the behavior in the description (dB scale, the shown level rises at once and falls at about 20 dB/s, peak-hold mark).
- AVG: the same dB scale with VU-like ballistics, slower and averaged. The meter byte is a decaying peak, not the signal, so the average is computed from it: an integration of about 300 ms toward the level, both rising and falling. Do not add an engine or audio-thread RMS for this. Say in the docs that AVG is an average of the channel's meter, not a true RMS. Keep the peak-hold mark in both modes.
- The mode is a visual preference: store it in ui.toml as tracker_vu_mode (peak or avg; missing or bad gives peak), as task-215 allows for visual preferences.

Bug added by the supervisor from the user's report of 2026-12-18: with the TR-909 switched off, the tracker's meters for it still light. Likely causes, to confirm: (a) drum_led (crates/orb-ui/src/tracker.rs about line 417) returns meters[r].max(1) on any hit of the playing step, so a drum LED shows at least the first green while the machine is off; (b) the PAT bar takes mixer{r+1}.meter, which may not be 0 for a channel that is off (the engine's meter uses T[level] with level 0 when the channel is off, crates/orb-engine/src/frame/mod.rs about line 999; check what T[0] is), or the byte is stale. Check the same for the TB-303s and the TR-808, and for the mixer channel's own mute (level 0). Fix so a machine that is off (or silent) lights nothing in the tracker, in both PEAK and AVG and for the hold.
<!-- SECTION:NOTES:END -->
