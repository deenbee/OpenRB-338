---
id: TASK-202
title: 'Modular Master Rack: design document'
status: To Do
assignee:
  - '@agent-complex'
created_date: '2026-12-12T22:41:30Z'
labels:
  - engine
  - ui
  - docs
milestone: m-9
dependencies:
  - TASK-201
references:
  - docs/master_rack.md
  - crates/orb-engine/src/master_rack.rs
  - crates/orb-ui/src/masterrack/back.rs
  - crates/orb-ui/src/rack_file.rs
priority: high
type: spike
ordinal: 216000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why

m-9 turns the fixed Master Rack into a modular rack (decisions in task-201). The engine, file format and UI tasks that follow need one written design to agree on before code: how a module looks to the engine, how the graph is built and run without allocating, how latency is compensated, how instances are keyed, and what `.rbr` version 3 holds. Writing it first avoids three agents inventing three models.

## Context

- Fixed chain today: `MasterRack::run` in `crates/orb-engine/src/master_rack.rs` (one per-sample loop; smoothing, meters accumulated in `Acc`; per-unit state in `MasterRack`), `delay_paths()` and `DelayPaths`, the sidechain key delayed by `VINYL_DELAY` + `ROTARY_DELAY` before ORB-ClassComp, `latency_samples` used by the export.
- Units with their own files: `master_rack/rotary.rs`, `classcomp.rs`, `lfo.rs`; registry `params.rs` with `FROZEN_KEYS` (stable string keys such as `eq.band3.freq`) and `apply_cv`.
- CV: `CvPatch` (17 output slots), `delay_paths()` keeps a CV-switched delaying unit in the path.
- UI: `crates/orb-ui/src/masterrack.rs` (fronts), `masterrack/back.rs` (UNITS = 12, fixed list), `masterrack/patch.rs` (cable drag), `rack_file.rs` (.rbr v2), `settings.rs` (ui.toml `rack_*`).
- docs/master_rack.md sections 1-3d, 5, 8.

## Scope: write `docs/modular_rack.md` (Spanish, like docs/master_rack.md) covering

1. Module model: a `RackModule` trait (or an enum of module kinds, whichever keeps no-alloc and no dynamic dispatch cost acceptable; justify), its audio ports (stereo in/out; splitter 1→2; mixer 4→1 with per-channel level and pan or none: specify), its CV ports, its latency, reset, meters, and how existing units map onto modules (which current "unit" becomes which module: e.g. input trim + Sub Clean + stereo, today one plate).
2. Fixed modules: MASTER IN (ReBirth mix out, 808 and 909 key buses out), meters, MASTER OUT (one stereo in). ORB-LFO2000 becomes a movable module with CV outputs only.
3. Patch model: module instances (max 4 per kind, 24 total), audio cables (an input takes one cable; an output can feed several or not: decide and state), CV cables as today but addressed per instance; the processing order is a topological sort; a cable that would make a cycle is refused.
4. Auto-route rules (task-201 item 2): what happens on insert between two modules, on remove (reconnect neighbours?), on move, and when the user has re-cabled by hand (auto-route touches only the cables it would have made).
5. Latency compensation: per-path delay so that paths joining at a mixer (and the sidechain key) are aligned; the rack's total latency for the export; how a CV-switched delaying module keeps the timeline fixed (generalize `delay_paths()`).
6. Real time: the patch is compiled to a run plan off the audio thread and swapped in without locks or allocation (e.g. preallocated slots plus an atomic swap, or the existing settings handoff in orb-player: find and describe it); state of a module survives a re-patch when the module stays; what happens to audio during a swap (no click: state a rule).
7. Instance keys in the registry: instance 1 keeps today's keys (`eq.band3.freq`), instance n>1 is `eq#n.band3.freq`; migration of v1/v2 `.rbr` and ui.toml.
8. `.rbr` version 3 and ui.toml: modules with kind, instance, position and settings; audio cables; CV cables and trims; how v1/v2 load as the default patch; factory presets as patches.
9. The equivalence test: the default patch with any settings gives the same samples as the current fixed chain (compare against a frozen copy of the current `run`, or against renders captured before the refactor: choose and state).
10. A task breakdown check: confirm or adjust the split into task-203..task-208 and their dependencies, and list anything they miss.

Mark what is decided by the user (task-201) and what is a design choice of this document. A question that only the user can answer becomes a `Decide:` task (`--type spike -l decision,engine -a @pingw33n`) that this task depends on; do not decide it yourself.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 docs/modular_rack.md exists and covers the ten points of the scope, each marked as the user's decision (task-201) or a design choice
- [ ] #2 The real-time section names the existing settings handoff between the UI and orb-player's audio thread, with file and function, and shows how a patch swap allocates nothing on the audio thread
- [ ] #3 The latency section gives the compensation rule with a worked example (two parallel paths of different latency joining at the mixer, and the sidechain key)
- [ ] #4 The equivalence-test section states how the default patch is proven sample-equal to today's fixed chain
- [ ] #5 The task breakdown task-203..task-208 is confirmed or adjusted, with any change applied to those tasks through the backlog CLI and listed in the notes
- [ ] #6 Any question only the user can answer is a Decide: task assigned to @pingw33n that this task depends on
<!-- AC:END -->
