---
id: TASK-208
title: 'Master Rack UI: audio jacks and cables on the back, splitter and mixer fronts'
status: To Do
assignee:
  - '@agent-complex'
created_date: '2026-12-12T22:42:02Z'
updated_date: '2026-12-12T22:59:56Z'
labels:
  - ui
milestone: m-9
dependencies:
  - TASK-206
  - TASK-207
references:
  - docs/modular_rack.md
  - crates/orb-ui/src/masterrack/patch.rs
  - crates/orb-ui/src/masterrack/back.rs
priority: medium
type: feature
ordinal: 222000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why

Per task-201 item 2, audio is auto-routed when a module is inserted, and on the back the user can re-cable by hand, with a splitter and a 4-channel mixer for parallel routing. The back already has CV jacks and cable dragging from m-8 (task-196, `crates/orb-ui/src/masterrack/patch.rs`); this task adds audio jacks and audio cables to it, and the fronts of the splitter and mixer.

## Context

- Design: `docs/modular_rack.md` (task-202) sections 3 to 5.
- `masterrack/patch.rs` (drag, move an end, drop in the void or right-click to disconnect, valid jacks lit while dragging, cable sag and sway, 8 CV cable colors) and `masterrack/back.rs` (rear plates, labels, CV OUTPUT strip), docs/master_rack.md section 3d.
- Engine cable operations and the cycle refusal come from task-204.

## Scope

- Stereo audio IN/OUT jacks on the back of every module (one pair or more as the design gives each module), MASTER IN outputs (mix, 808 key, 909 key) and the MASTER OUT input.
- Audio cables drawn apart from CV cables (thicker, their own colors), dragged with the same interaction; a cable that would make a cycle is refused with a visible hint; an input takes one cable.
- Auto-routed cables shown like hand-made ones.
- Fronts of the splitter and the 4-channel mixer in the rack's skin and texture.

## From the design (task-202)

- One cable per jack at both ends for audio as for CV; fan-out only through the splitter (docs/modular_rack.md 3.3).
- MASTER IN's key808 and key909 are ordinary audio output jacks; the internal key of ORB-ClassComp (KEY 808/909) is not a cable and is not drawn (2.3).
- The mixer front: per channel LEVEL and PAN (1.5); the splitter has no controls.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Every module shows its audio jacks on the back as the design gives them; MASTER IN shows mix, 808 key and 909 key outputs and MASTER OUT its input
- [ ] #2 Audio cables are dragged, moved and removed with the same interaction as CV cables, drawn thicker and in their own colors; an input takes one cable
- [ ] #3 A cable that would close a cycle is refused with a visible hint (test)
- [ ] #4 The splitter and 4-channel mixer have fronts in the rack's skin and texture
- [ ] #5 A headless test patches a splitter to two modules into the mixer with real pointer drags, and the engine receives that patch; docs/master_rack.md section 3d is updated
<!-- AC:END -->
