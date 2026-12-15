---
id: TASK-211
title: 'Master Rack: ReBirth''s master meters show the rack''s output when it is active'
status: Done
assignee:
  - '@agent-complex'
created_date: '2026-12-12T22:54:06Z'
updated_date: '2026-12-16T00:59:35Z'
labels:
  - player
  - ui
milestone: m-5
dependencies: []
references:
  - crates/orb-engine/src/frame/mod.rs
  - crates/orb-player/src/lib.rs
  - crates/orb-ui/src/link.rs
priority: medium
type: bug
ordinal: 214700
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why

The user reported (2026-12-12): with the Master Rack active, ReBirth's own master level meters on the main panel (the original's L/R master VU LEDs) still show the level of ReBirth's mix before the rack, not what is actually heard. With the rack active they must show the rack's output, with the same look and behaviour as the original's meters. With the rack inactive (bypass) they must keep working exactly as today, from the original engine.

## Context

- The original's master meters are computed in the engine, bit-exact with ReBirth: `crates/orb-engine/src/frame/mod.rs` around line 905 (0x10013189..0x100131FD): per control block, `master_peak[k]` clipped at 1.0 (`0x7F`) or turned into a byte with `meter_byte` (trunc(x * 127)), then decayed by `METER_DECAY`. The peak is gathered in the mixer block (`sub_10013444`) from the master buses.
- orb-player copies `f.state.master_meter` into `Snapshot::master_meters` (`crates/orb-player/src/lib.rs` about line 957); the UI maps it with `meter_state` to 0..=10 LEDs into `master.meter_l` / `master.meter_r` (`crates/orb-ui/src/link.rs` `Link::follow`, about line 1185).
- The Master Rack runs after the engine in the player (`MasterRack::process_stereo_keyed`); its own meters are `MasterRackMeters` (docs/master_rack.md section 3, item 10).
- The engine must stay bit-exact (corpus_golden); this change belongs in the player or the rack, not in the engine's state.

## Scope

- With the rack active, the master meters in the snapshot come from the rack's output, computed with the original's meter rule (the same block timing, peak, clip at full scale, `meter_byte` scale and `METER_DECAY` decay), in the same scale the engine's master peak uses (find how the engine's master bus level relates to the output samples and state it in the notes).
- With the rack in bypass the values are the engine's, unchanged.
- Switching the rack on or off mid-song shows no jump beyond what the level change itself gives.
- The per-channel mixer meters and the device meters stay the engine's.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 With the rack active, Snapshot::master_meters come from the rack's output by the original's meter rule; a test feeds a known signal through an active rack that changes its level (e.g. +6 dB trim) and checks the meter bytes follow the rack's output, not the engine's
- [x] #2 With the rack in bypass the master meters equal the engine's master_meter exactly (test)
- [x] #3 The scale relation between the engine's master peak and the output samples is stated in the notes with the code it comes from
- [x] #4 corpus_golden passes in release and orb-player's no_alloc test passes; docs/master_rack.md describes the meters
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. orb-engine frame/mod.rs: factor the master meter rule into shared code without changing the engine's state or output: free functions for the update (0x10013189..0x100131FD) and the peak take (0x10013960) used by Frame, plus a pub MasterMeters {peak, meter} that replays the engine's block clock (counter, meter_index, leftover_pos before and after a call, fault) over another signal of the same call (the rack's output), including the partial block's sample that falls in the next call.
2. Engine::meter_clock() accessor (read only).
3. orb-player: Audio keeps a MasterMeters. Bypass: synced from the engine's master_peak/master_meter after every call (so a switch on continues from the engine's peak, no jump). Active: replayed over the rack's f32 output (master_l/r after process_stereo_keyed, before the int16 rounding, so overs show 0x7F as in the engine). publish(): master_meters from it when the rack is active, else the engine's.
4. Tests: engine unit test (replay over the engine's own float output reproduces master_peak/master_meter exactly per call, with odd call sizes/leftover, and with the player's 1024); player test: rack active +6 dB trim follows the rack output and not the engine; bypass equals engine exactly; on/off switching.
5. docs/master_rack.md: the meters (scale relation, timing). corpus_golden, no_alloc, clippy, fmt.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-ab0d72b3c34e15ebe

Research (code, addresses from the engine's comments, already corpus-verified; no new fact about the original, so no IDA session):
- Master peak: crates/orb-engine/src/frame/mod.rs Frame::block, 0x10013960: after the master gain, per block ONE sample per side, bus[mi] with mi = (meter_index + 23) & 63 (0x10013481), |x| by clearing the sign bit, replaces master_peak when larger. Not a max over the block.
- Meter update: Frame::mixer_update, 0x10013189..0x100131FD, at the start of a block with counter & 15 == 0 (UPDATE_PERIOD 16; COUNTER_INIT 10, so in the player the update falls on block 6 of each 16-block call): peak bits > 1.0 bits (integer compare) -> peak 1.0, byte 0x7F; else trunc(peak*127); then peak *= 0.92 (f32 store).
- Scale (AC #3): the master bus float is the output in units of int16 full scale: Engine::render_keyed -> to_i16 (0x10013C4E) = trunc(clamp(x*32768, -32768, 32767)). So master_peak 1.0 = int16 full scale. orb-player Audio::call feeds the rack i16/32768 (master_l/r) and turns its output back with round(clamp(y*32768)); the rack's f32 output is therefore in the engine's master-bus scale. The rack meter takes that f32 before the int16 rounding (as the engine takes the bus before to_i16), so an over still gives 0x7F.
- Player calls are CALL_FRAMES = REALTIME_FRAMES = 1024 = 16 whole blocks, so leftover_pos stays 0; MasterMeters::follow still handles partial blocks (a sample past the call is taken at the start of the next call) and a faulting last block (no master stage).

Implementation:
- frame/mod.rs: the rule factored into pub fns update_master_meters and take_master_peak (Frame calls them; same operations and order), pub MeterClock + Engine::meter_clock(), pub MasterMeters {peak, meter, pending} with of() and follow(). Engine state unchanged.
- orb-player lib.rs: Audio::master_meters; active: follow() over master_l/r after process_stereo_keyed; bypass: MasterMeters::of(engine state) after each call and in make_current; publish(): rack's bytes when settings.active, else f.state.master_meter.
- No change needed in orb-ui link.rs: it maps Snapshot::master_meters as before. No master_rack* file touched (task-205 runs in parallel).

Evidence:
- frame::tests::master_meters_follow_the_engines_timing: replaying MasterMeters over the engine's own float output gives master_meter exactly after every call (and master_peak when nothing is pending): 60 calls of 1024 (meters in 1..126), 60 calls with a source over full scale (0x7F seen), 90 calls of odd sizes [100,28,100,300,7,1024,63,65,0,64,1000,129,5000,1,2,3,17,640] cycled, 30 calls with a PCF that faults from its 200th call.
- crates/orb-player/tests/master_meters.rs (full_mix playing): bypass 60 calls shown == engine exactly; rack active, units off, +6 dB trim, 80 calls: shown == the meter rule over the heard int16 output within 1, and in >= 90% of the calls with the engine meter in 8..60 shown >= 1.7x engine (seen e.g. [49,38] vs [24,19], [31,26] vs [15,13]); switching on at call 30 (0 dB, units off) and off at 60: shown within 1 of the engine throughout, exact after the switch off.
- corpus_golden release: 4 passed. no_alloc release: 3 passed. clippy -D warnings clean, nightly fmt check clean.

Full run: cargo test --no-fail-fast: 926 passed, 0 failed, 10 ignored. main still bdf49bc (no rebase needed). git diff main --stat lists only this task's files.

Review round 1 (send back), rebased onto main 5ce7ec0 (task-214 decision):
1. Decision task-214 (user, 2026-12-14, option A) applied: orb-player Audio::call now mixes the preview AFTER the Master Rack and after the rack-active master meter measurement (moved after the rack/bypass block). The rack's units never process the preview and the meters never show it; bypass output unchanged (the rack does not touch buf there). Test the_preview_goes_after_the_rack_and_its_meters (crates/orb-player/tests/master_meters.rs): rack active +6 dB, with and without the startup sound: master meters identical every call, and the output equals the no-preview output with mix_preview applied call by call. preview.rs tests still pass. docs/master_rack.md (meters section) and docs/export_state.md 8 updated.
2. MasterMeters::follow dropped a pending partial-block sample silently. It cannot be placed: the engine drops the rest of the leftover block (leftover_pos -> rem <= 0) after a 0-frame call or one shorter than the rest of the leftover, so the frame is never output and there is nothing to measure, while the engine's peak already took it from the bus. follow now returns true in that case and the docs state the limit and that exactness holds only without it; the player (always 1024-frame calls, no partial block) never reaches it. Test: exact runs assert no drop (1024 calls, over-full-scale, odd sizes [100,28,100,300,1024,63,65,64,1000,129,5000,640,77,200] cycled, leaving partial blocks); the drop case is built explicitly (k whole calls, 100 frames, then 0 or 7 frames, k chosen so the partial block's meter index lies past the short call) and asserts drops == [k+1] and meters/peaks <= the engine's from there.
3. Rule slip recorded: in round 0 the first version of the engine test (follow_own_output and master_meters_follow_the_engines_timing in crates/orb-engine/src/frame/tests.rs) was appended with a shell heredoc instead of Edit/Write. Every later change to it went through Edit/Write and nightly fmt.

Round 1 checks: cargo test --no-fail-fast 927 passed, 0 failed, 10 ignored; corpus_golden release 4 passed; no_alloc release 3 passed; clippy -D warnings clean; nightly fmt check clean.

Review round 2 (send back, text only): the comment in MasterMeters::follow now says what happens with a fault (a faulted call takes the pending sample like any other call; only its own last block adds no sample, so it leaves nothing pending), replacing the wrong 'a fault clears pending'; docs/export_state.md section 8's orb paragraph re-wrapped to the file's width. Checks: nightly fmt check clean; cargo test -p orb-engine --lib frame passed.
<!-- SECTION:NOTES:END -->

## Comments

<!-- COMMENTS:BEGIN -->
author: @supervisor
created: 2026-12-16T00:59:35Z

---

Merged by @supervisor on 2026-12-15 after review round 3 (merge verdict). Supervisor checks on 989a96e: cargo test --no-fail-fast 74 binaries, 927 passed, 0 failed, 10 ignored; corpus_golden release 4 passed; no_alloc release 3 passed; clippy -D warnings clean; nightly fmt --check clean.

---
<!-- COMMENTS:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
ReBirth's master L/R meters now show what is heard. With the Master Rack active, Snapshot::master_meters come from the rack's f32 output (before its int16 rounding) by the engine's own meter rule and block timing; in bypass they are the engine's master_meter byte for byte. Per decision task-214 the preview sound is mixed after the rack and its meters: the rack never processes it and the meters never show it.

- orb-engine frame/mod.rs: the master meter rule factored into update_master_meters (0x10013189..0x100131FD) and take_master_peak (0x10013960), used by Frame unchanged; MeterClock, Engine::meter_clock(), MasterMeters (of, follow). follow returns true when a partial block's sample is never output (a 0-frame or too-short call after a partial block, where the engine drops the rest of the leftover but its peak took the sample); exactness holds only without that case, which the player's 1024-frame calls never reach. Engine output unchanged: corpus_golden passes.
- orb-player lib.rs: Audio::master_meters follows the rack's output while active, copied from the engine in bypass and at a song switch (no jump); publish() picks it when active; the preview is mixed after the rack.
- Scale: master bus 1.0 = int16 full scale (to_i16 0x10013C4E, x*32768); the rack gets i16/32768 and returns round(y*32768).
- docs/master_rack.md (section 'Los medidores master de ReBirth (task-211)'), docs/export_state.md 8.

Tests: frame::tests::master_meters_follow_the_engines_timing; crates/orb-player/tests/master_meters.rs (bypass exact, +6 dB ~2x and = heard output within 1, switching without a jump, preview after the rack and its meters). cargo test --no-fail-fast 927 passed / 0 failed / 10 ignored; corpus_golden release 4 passed; no_alloc release 3 passed; clippy and nightly fmt clean. Review round 1 fixed. Branch worktree-agent-ab0d72b3c34e15ebe, one commit.
<!-- SECTION:FINAL_SUMMARY:END -->
