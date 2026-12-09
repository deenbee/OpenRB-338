---
id: TASK-194
title: 'Master Rack: the LFO unit and CV modulation in the engine'
status: Done
assignee:
  - '@agent-complex'
created_date: '2026-12-08T23:03:50Z'
updated_date: '2026-12-10T00:17:04Z'
labels:
  - engine
milestone: m-8
dependencies:
  - TASK-193
references:
  - crates/orb-engine/src/master_rack.rs
  - crates/orb-player/src/lib.rs
  - crates/orb-engine/src/frame/export.rs
  - docs/master_rack.md
priority: high
type: feature
ordinal: 208000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why

The LFO unit and the modulation have to run in the engine, at control rate on the audio thread, so the real-time player and the export render the same audio and two renders are equal. The UI only edits settings and draws the live values.

## Context

- `orb_engine::master_rack::MasterRack::process_stereo_keyed` runs the chain; the player sets `transport_playing` every call (crates/orb-player/src/lib.rs). The export goes through `frame/export.rs`.
- The parameter registry and `apply_cv` come from task-193; the controls, ranges, waveforms, outputs and the CV rule from task-191's final summary.
- The vinyl unit's fixed-seed xorshift and its reset are the model for the random waveforms.
- docs/master_rack.md section 1: with the rack in bypass, or with no cable, the output must not change.

## Scope

- `master_rack/lfo.rs`: two LFOs with the controls of task-191, the LFO 2 to LFO 1 rate cross modulation, LAG, SHUFFLE, PHASE, tempo sync from the song tempo and position (the player passes both per call, like `transport_playing`; the export passes them per block), the normal, inverted and sum outputs.
- `LfoSettings` and `cables: Vec<CvCable { from: CvOutput, to: ParamId, trim: f32 }>` in `MasterRackSettings` (one cable per input and per output; invalid patches rejected).
- Per block of 32 samples: compute the outputs, build the effective settings by `apply_cv` on the patched controls, and recalculate only the filters whose parameters moved; the existing smoothers stay in place.
- `MasterRackMeters`: each LFO's current output (for the UI's LEDs) and the effective normalized value of each modulated control (for the rings on the front knobs).
- docs/master_rack.md: the LFO unit, the CV rule, the block rate and the determinism.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 The two LFOs have exactly task-191's controls, waveforms, sync divisions and outputs, working in the real-time player and in the export
- [x] #2 With no cable, or the rack in bypass, the output equals the output before this task sample for sample (a test), and corpus_golden passes
- [x] #3 Two renders of the same song with the same LFO settings and cables are sample for sample equal, including the random waveforms (a test)
- [x] #4 A synced LFO's period equals the tempo division at two tempos, and its phase at the song start is the same on every render (a test)
- [x] #5 A cable from an LFO into the EQ band gain moves the band's gain over time within the trim's span, measured on a sine (a test); a cable into a switch toggles it at the threshold
- [x] #6 The meters carry each LFO's output and the effective value of each modulated control
- [x] #7 docs/master_rack.md describes the unit, the CV rule, the block rate and the determinism
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. Golden first: a test hashing a busy rack's output and meters (calls of 1024/333 frames, sidechain key, every unit on) and the offline i16 path, its hashes recorded on the pre-task code (ab1dc10) and hard-coded; it must still pass with LFO settings varied and no cable.
2. master_rack/lfo.rs: LfoSettings (per LFO on, rate_hz 0.01-30 log, sync, division index into 24 divisions sorted by length (4 bars..1/32, straight/dotted/triplet), waveform 7, level, phase_deg, shuffle 0-0.75, lag) + cross (-1..1); Lfo state with xorshift64* fixed seed; per 32-sample control block: free phase from rate, or synced phase from the song position (ticks, 768/bar) and tempo; shuffle as a long/short pair of cycles; random step/smooth drawn per cycle; lag one-pole; outputs bipolar -1..1; CvOutput (4 normal + 4 inverted per LFO + sum).
3. Cables: CvCable { from: CvOutput, to: ParamId, trim: f32 } in a fixed array CvPatch inside MasterRackSettings (keeps Settings Copy and the audio thread allocation-free; the task text said Vec), plug() rejects a second cable on an output or an input, a non-target, a bad trim.
4. Registry: Unit::Lfo rows (lfo1.*, lfo2.*, lfo.cross), keys appended to FROZEN_KEYS; NOT_CV_TARGETS gains cables (prefix match in the coverage test).
5. MasterRack: song_tempo + song_ticks fields set per call like transport_playing; control blocks aligned to an absolute 32-sample grid; with no cable the old body runs over the whole call (bit exact) while the LFO only advances; with cables the call is cut at block edges, each block builds an effective copy of the settings (apply_cv per cable, one CvHold per cable kept across blocks, reset on re-plug and reset()), recalculates only the filter groups whose fields moved (sub clean, cuts, each band, bass mono, compressor sidechain), and runs the body. The user's settings are never written. LFO reset at reset() and when play starts at tick 0.
6. Meters: lfo outputs [2], sum, and per cable slot the effective normalized value of its control.
7. Player passes song tempo/position (seq.pos before the call's render) per call; the export (process_interleaved_*_keyed) takes a SongTransport (tempo, loop start) and passes the position per chunk; orb-ui export passes the song's tempo and loop start.
8. Tests: bypass+cables untouched, golden unchanged, two renders equal with random waves, call-split invariance, synced period at 120 and 90 BPM and the start phase, EQ gain within the trim span on a sine, switch toggles at the threshold, meters. docs/master_rack.md section 3c. Then cargo test, clippy, nightly fmt, corpus_golden.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-acfa6dcd4be8b8104 (fast-forwarded from 4177caf to main ab1dc10, task-193's registry).

Golden before the change: master_rack::tests::the_rack_without_cables_sounds_as_before_cv (busy_settings: every unit on incl. vinyl, bitcrush HighCrush, rotary AUTO 5 s, ClassComp on the 808 key, M/S bands, cuts, soft clip; 3 s of two tones + LCG noise, key = decaying kick; calls alternating 1024/333 frames; FNV-1a over the f32 output bits and six meters per call; plus process_interleaved_i16_keyed's output) measured on ab1dc10 before any code change: (0xa70862f65035713b, 0x042087ed362f66fb), hard-coded as GOLDEN_BEFORE_CV.

Implementation:
- crates/orb-engine/src/master_rack/lfo.rs (new): Waveform (7), SYNC_DIVISIONS (24, sorted longest to shortest, 1/4 = index 13), LfoSettings, LfoUnitSettings { lfo: [_; 2], cross }, CvOutput (17 jacks with stable keys lfo1.out1..4, lfo1.inv1..4, lfo2.*, sum; sum = clamp(l1+l2)), CvCable, CvPatch (fixed [Option<CvCable>; 17], one slot per output; plug() rejects OutputTaken, InputTaken, BadTrim), Lfo (two Osc, xorshift64* per LFO, LFO_SEED fixed). Per control block: synced phase = ticks/(bars*768) + phase; free phase counts cycles from reset; shuffle maps a pair of cycles to 1+s and 1-s; random step/smooth draw per (shuffled) cycle id; lag one-pole tau = 1 s * lag^2. Cross knob = the CV rule on LFO1's rate (log range) or division (stepped with CV_STEP_HYSTERESIS), LFO2 computed first.
- params.rs: Unit::Lfo first (rack order), 19 rows lfo.lfo1.* / lfo.lfo2.* / lfo.cross appended to FROZEN_KEYS; NOT_CV_TARGETS = [active, cables] with is_excluded() covering the paths under an exclusion (the coverage test uses it).
- master_rack.rs: settings.lfo and settings.cables; MasterRack.song_tempo / song_ticks (set per call); control blocks of 32 samples on a grid from the render start (ctl_left). No cable: LFO only advances, then the old body runs once over the whole call with the panel settings (bit exact). Cables: the call is cut at block edges; each block copies the settings, apply_cv per cable from the panel values with one CvHold per output slot (reset when that slot's cable changes, on reset(), and on play from tick 0), set_filters(eff, Some(old)) recalculates only the groups that moved (sub clean, low cut, high cut, each band's enabled/freq/gain/q, bass mono, compressor sidechain), the body runs with the copy; settings never written. Body moved into run() with an Acc of the meter accumulators; finish_meters() once per call. recalculate_filters() = set_filters(settings, None) + K-weighting.
- Meters: lfo [2], lfo_sum, cv [Option<CvMeter { to, norm }>; 17].
- SongTransport { tempo, start_ticks } (export: song tempo and loop start); process_interleaved_{i16,f32}_keyed take it and set song_ticks per 4096 chunk. orb-ui menu.rs passes SongTransport::export(&song.globals). orb-player call(): reads seq.globals.tempo and seq.pos before render_keyed and sets them on the rack.
- Deviation from the task text: cables are a fixed array, not a Vec, so MasterRackSettings stays Copy and the audio thread allocation-free.
Failed first run: the_meters_carry_the_lfos_and_the_modulated_controls got lfo [0,0]: on the first patched block the LFOs used lfo_settings left at the defaults; fixed by loading the panel's LFO settings when the cables are just plugged.
Known effect (documented): a cable toggling vinyl/rotary/limiter changes the rack latency live; the export compensates the panel's latency only.
Verification: cargo test (debug) 854 passed, 0 failed, 9 ignored (incl. orb-player reserved test); cargo clippy --all-targets -D warnings clean; cargo +nightly fmt --all --check clean; cargo test --release -p orb-engine --test corpus_golden 4 passed. master_rack lib tests 84 passed (release).

AC evidence:
#1 lfo/tests.rs: the_divisions_run_from_the_longest_to_the_shortest (24 = 8 lengths x straight/dotted/triplet), the_waveforms_have_their_shapes (7), level_off_phase_lag_and_shuffle, the_cross_knob_moves_lfo1s_rate (full cross: 4 saw wraps in 200 blocks = 30 Hz), the_output_jacks_and_their_keys (4+4 per LFO + sum), a_patch_takes_one_cable_per_jack; registry rows checked by params tests (FROZEN_KEYS, round trips, coverage). Player: orb-player call() sets song_tempo/song_ticks per call; export: process_interleaved_*_keyed with SongTransport per 4096 chunk, orb-ui export passes the song's tempo and loop start.
#2 the_rack_without_cables_sounds_as_before_cv and the_lfo_unit_without_cables_changes_nothing give the hashes measured on ab1dc10 before the change; bypass_with_cables_leaves_samples_untouched; corpus_golden 4 passed.
#3 two_modulated_renders_are_equal_and_differ_from_the_unmodulated (random step synced + random smooth, three cables), the_control_blocks_do_not_depend_on_the_calls (1024 vs 333 frames), play_from_the_start_resets_the_lfos.
#4 a_synced_lfo_follows_the_tempo_and_the_song_position: 1/4 saw at 120 and 90 BPM, mean period within one block of 689.06 / 918.75 blocks; trace[0] = -1 at the start on two renders; tick 96 -> 0; PHASE 90 -> -0.5; 1 bar at 120 BPM wraps after 2 s.
#5 a_cable_moves_the_eq_band_gain_within_the_trim_span (900 Hz sine, band 3, trim 25 %: norm 0.25..0.75, 10 ms levels top 5.5..6.2 dB, bottom -6.2..-5.5 dB, panel gain stays 0); a_cable_toggles_a_switch_at_the_threshold (saw into band 3 ON, trim 100 %: toggles at cv > 0.25, back below 0.15, 8 flips in 2.1 s).
#6 the_meters_carry_the_lfos_and_the_modulated_controls (lfo [1,1], sum clamped 1, cv[14] input.trim_db norm 0, cv[16] release_auto norm 1, others None; settings unchanged incl. release 640 ms; no cables -> all None).
#7 docs/master_rack.md section 3c (unit, controls, outputs, CV rule application, 32-sample block rate, filters, tempo/position, determinism, meters, latency effect) and the tests list in section 8.

Review round 1 (send back, two defects):
1. A cable switching vinyl/rotary/limiter changed the delay mid-render while the export padded by the panel latency. Fix (the supervisor's choice): MasterRackSettings::delay_paths() counts a unit as in the path when it is on or when a cable drives its ON switch (vinyl.enabled, rotary.enabled, limiter.enabled). latency_samples(), the sidechain key delay and so the export padding use it; in run() a unit switched off by a cable stays in its path dry: vinyl with mix 0, rotary with mix 0 and volume 0 dB (both smoothed), limiter outputs its delayed signal without gain. With no such cable the paths equal the ON switches (golden hashes unchanged). Test a_cable_switching_a_delaying_unit_keeps_the_timeline: three 3 Hz square cables into the three ON switches (panel off, wet parts out): latency 296 = 64+192+40, the 1024-call output is the input exactly 296 frames late, process_interleaved_f32 keeps the length and matches the input within 1e-6 at every sample; without such cable (or with a cable elsewhere) latency 0 and delay_paths equal the panel's. Before the fix latency_samples gave 0 for these settings, so the test fails on the old code.
2. CvHold state survived unplugging every cable. Fix: the patched path's !eff_valid branch clears cv_hold and cv_cables. Test unplugging_every_cable_forgets_the_inputs_state (toggled at trim 100 %, unplug all, re-plug the same from/to at 20 %: fresh input not toggled; the old state would hold it).
docs/master_rack.md 3c updated (constant latency with cables; state cleared on unplug-all).
Accepted deviations, recorded: cables are a fixed array of 17 (one per output jack; plug() enforces one per input and one per output) instead of a Vec; a cable into one of the LFO's own controls acts one control block (32 samples) later.
Re-run: cargo test 856 passed, 0 failed, 9 ignored; clippy -D warnings clean; nightly fmt --check clean; corpus_golden 4 passed.
<!-- SECTION:NOTES:END -->

## Comments

<!-- COMMENTS:BEGIN -->
author: @supervisor
created: 2026-12-10T00:17:04Z

---

Merged by @supervisor on 2026-12-09 after review round 1 (send back: cable-driven latency change, CV hold state kept after unplug-all; both fixed) and the reviewer's merge verdict on c6b1be4. Supervisor run on the branch: cargo test 856 passed, 0 failed; corpus_golden 4 passed; clippy clean. Reviewer note: a cable switching vinyl or ORB-Rotary off with a nonzero panel mix fades to dry over the 10 ms smoother (intended).

---
<!-- COMMENTS:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
ORB-LFO2000 and CV modulation in the engine (branch worktree-agent-acfa6dcd4be8b8104, one commit on ab1dc10, amended after review round 1).

- master_rack/lfo.rs: two LFOs with task-191's controls (ON, RATE 0.01-30 Hz or 24 sync divisions 4 bars..1/32 straight/dotted/triplet, 7 waveforms, LEVEL, PHASE, SHUFFLE 0-75 %, LAG) and the LFO2 to LFO1 RATE cross knob (the CV rule on the rate or the division); 17 CV outputs (4 normal + 4 inverted per LFO, sum) with stable keys; CvCable and CvPatch (fixed array of 17, one cable per output and per input, bad trims refused); xorshift64* per LFO with a fixed seed, reset at render start, reset() and play from tick 0.
- MasterRack: settings.lfo and settings.cables; song_tempo/song_ticks set per call by the player (sequencer position before the call) and per 4096-frame chunk by the export (SongTransport: tempo and loop start; orb-ui passes the song's). Modulation per 32-sample block on a grid from the render start: an effective copy of the settings via apply_cv per cable (one CvHold per cable across blocks, cleared when the cable changes or all are unplugged), only the moved filter groups recalculated, the user's settings never written. With no cable the old body runs once over the call: bit exact.
- Constant latency: a unit whose ON switch a cable drives (vinyl, ORB-Rotary, limiter) stays in the path while off (dry through its delay), so latency_samples, the key delay and the export padding never move (review round 1).
- Registry: Unit::Lfo with 19 rows appended to FROZEN_KEYS; NOT_CV_TARGETS adds cables (prefix match).
- Meters: lfo[2], lfo_sum, cv[17] (control and effective normalized value).
- docs/master_rack.md section 3c and the tests list.
- Tests: golden hashes measured before the change still match with and without LFO settings; bypass with cables untouched; equal modulated renders (random waves) and call-split invariance; synced period at 120/90 BPM and start phase; EQ gain within the trim span on a sine; switch toggles at the threshold; meters; constant timeline with cables on the delaying units; hold state cleared on unplug-all.
- Results: cargo test 856 passed, 0 failed, 9 ignored; clippy -D warnings and nightly fmt clean; corpus_golden 4 passed.
- Accepted deviations: cables as a fixed array (not a Vec); cables into the LFO's own controls act one block later. Switch thresholds on cv*trim still await the user's confirmation (task-193 review).
<!-- SECTION:FINAL_SUMMARY:END -->
