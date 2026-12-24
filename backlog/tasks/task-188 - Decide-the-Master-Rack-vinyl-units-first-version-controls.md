---
id: TASK-188
title: 'Decide: the Master Rack vinyl unit''s first-version controls'
status: Done
assignee:
  - '@pingw33n'
created_date: '2026-12-02T00:29:52Z'
updated_date: '2026-12-24T19:25:21Z'
labels:
  - decision
  - engine
  - ui
milestone: m-5
dependencies: []
references:
  - docs/master_rack.md
  - crates/orb-ui/src/masterrack.rs
priority: medium
type: spike
ordinal: 204000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why

The user wants a new Master Rack unit that adds the sound of a vinyl record: crackle, hiss and rumble, with several cartridges to choose from. It is inspired by vinyl/lo-fi rack effects (such as Reason's Audiomatic), but it is our own design: no copy of another product's panel, names or art. The unit goes into the Master Rack (`orb_engine::master_rack`, `crates/orb-ui/src/masterrack.rs`, docs/master_rack.md), so with the rack in bypass the classic ReBirth sound stays untouched.

This decision fixes what goes into the first version, so that the implementation task can be written against a fixed list.

## Options

**Noise sources** (each with its own level):
- Crackle: sparse clicks, with Density (clicks per second) and Size (fine or thick clicks). Optionally stereo (different clicks per channel).
- Pops: rare large clicks (dust, scratches).
- Hiss: the groove's background noise, with its own high-pass.
- Rumble: the turntable motor's low noise, about 20 to 60 Hz.
- Scratch loop: one click repeated once per turn of the record (33 1/3 rpm: every 1.8 s; 45 rpm: every 1.33 s), optionally synced to the song's tempo.

**Cartridges** (each an EQ curve plus light saturation, and a color of the noise):
- Classic moving magnet: warm mids, soft highs.
- Moving coil: more detail and air.
- Cheap ceramic (portable player): narrow band, pushed mids, some distortion.
- Shellac 78 rpm: very narrow band (about 300 Hz to 5 kHz), much noise.
- Worn stylus: loses highs, distorts on peaks.

**Record and turntable:**
- Wow and flutter: slow and fast pitch variation.
- Wear / Age: one knob that raises the noise, cuts the highs and adds flutter together.
- Mono / stereo switch (old records are mono).
- Miscalibrated RIAA: a small EQ tilt.

**Behavior and UI:**
- Noise only / Through: whether the noise also plays while the song is stopped or silent.
- A spinning record as the unit's indicator, at the chosen speed.
- Mix and bypass with an LED, like the other units.

**Determinism:** the noise from a generator with a fixed seed, so that a render with the unit on is the same every time (option: a seed control, or a fixed seed only).

## Recommendation

First version: crackle (with Density), hiss, rumble, four cartridges (moving magnet, moving coil, ceramic, shellac 78), wow and flutter, the Wear knob, Mix and bypass, the spinning record, a fixed seed, noise only while the transport plays. Pops, the scratch loop with tempo sync, the worn stylus, the RIAA tilt and the noise in silence go to a later task.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 The user has chosen the noise sources, cartridges, record and turntable controls and behaviors of the first version
- [x] #2 The final summary lists the chosen controls and the date
<!-- AC:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Decided 2026-12-24 by the user ("Sí, cerralas"), who accepted the unit as it was built. Controls of the first version, the recommendation of the description plus the speed switch: ACTIVE; CARTRIDGE (MM, MC, CERAMIC, SHELLAC 78); RPM 33 or 45; CRACKLE with DENSITY; HISS; RUMBLE; WOW; FLUTTER; WEAR; MIX; the spinning record; a fixed noise seed; noise only while the transport plays. Left out: pops, the scratch loop, the worn stylus, the RIAA tilt and noise in silence.
<!-- SECTION:FINAL_SUMMARY:END -->
