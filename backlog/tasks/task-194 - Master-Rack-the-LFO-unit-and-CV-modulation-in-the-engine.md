---
id: TASK-194
title: 'Master Rack: the LFO unit and CV modulation in the engine'
status: To Do
assignee:
  - '@agent-complex'
created_date: '2026-12-08T23:03:50Z'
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
- [ ] #1 The two LFOs have exactly task-191's controls, waveforms, sync divisions and outputs, working in the real-time player and in the export
- [ ] #2 With no cable, or the rack in bypass, the output equals the output before this task sample for sample (a test), and corpus_golden passes
- [ ] #3 Two renders of the same song with the same LFO settings and cables are sample for sample equal, including the random waveforms (a test)
- [ ] #4 A synced LFO's period equals the tempo division at two tempos, and its phase at the song start is the same on every render (a test)
- [ ] #5 A cable from an LFO into the EQ band gain moves the band's gain over time within the trim's span, measured on a sine (a test); a cable into a switch toggles it at the threshold
- [ ] #6 The meters carry each LFO's output and the effective value of each modulated control
- [ ] #7 docs/master_rack.md describes the unit, the CV rule, the block rate and the determinism
<!-- AC:END -->
