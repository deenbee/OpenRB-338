---
id: TASK-211
title: 'Master Rack: ReBirth''s master meters show the rack''s output when it is active'
status: To Do
assignee:
  - '@agent-complex'
created_date: '2026-12-12T22:54:06Z'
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
- [ ] #1 With the rack active, Snapshot::master_meters come from the rack's output by the original's meter rule; a test feeds a known signal through an active rack that changes its level (e.g. +6 dB trim) and checks the meter bytes follow the rack's output, not the engine's
- [ ] #2 With the rack in bypass the master meters equal the engine's master_meter exactly (test)
- [ ] #3 The scale relation between the engine's master peak and the output samples is stated in the notes with the code it comes from
- [ ] #4 corpus_golden passes in release and orb-player's no_alloc test passes; docs/master_rack.md describes the meters
<!-- AC:END -->
