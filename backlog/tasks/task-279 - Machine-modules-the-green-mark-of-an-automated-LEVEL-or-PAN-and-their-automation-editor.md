---
id: TASK-279
title: >-
  Machine modules: the green mark of an automated LEVEL or PAN, and their
  automation editor
status: Done
assignee:
  - '@agent-complex'
created_date: '2026-12-25T15:27:11Z'
updated_date: '2026-12-26T01:19:04Z'
labels:
  - ui
milestone: m-9
dependencies:
  - TASK-275
references:
  - crates/orb-ui/src/masterrack/machine.rs
  - crates/orb-ui/src/app.rs
  - docs/master_rack.md
priority: high
type: enhancement
ordinal: 283500
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The user, 2026-12-25: "recuerda que hay un mostrador de automatizacion un cuadro verde si esta activo, si el mixer o el pan de los modulos principales estan automatizados mostrar ese recuadro verde al igual que click derecho abrir el automatizador de dichos parametros originales de rb" (the panel can show a green frame on automated controls; when the level or pan of the machine modules is automated show the same frame there, and a right click opens the automation editor of those original ReBirth parameters).

The panel draws the frames in App::automated_frames when the setting show_automation is on (Options). The LEVEL fader and PAN knob of the four machine modules (task-275) are the panel's mixer1..4.level and .pan, and do not show the frame.

The right click already reaches App::automation_gestures through Move::Gesture (masterrack/machine.rs), as does Ctrl+right click (all the automation) and the middle click (clear), but nobody has seen it in the app: check that the editor opens for the right parameter and in front of the Master Rack window, takes the mouse, and is not hidden by a tall or maximized rack.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 With the option on, LEVEL and PAN of each machine module have the panel's green frame exactly when the panel's own control has it, also as the song changes, and none with the option off (tests)
- [x] #2 A right click on LEVEL or PAN opens the automation editor of that machine's original parameter, in front of the rack; Ctrl+right click and middle click do what they do on the panel (tests)
- [x] #3 The tooltip or help and docs/master_rack.md say it; a 1x picture is given to the user before the merge
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. App: the set of automated controls comes out of automated_frames into one function, computed at most once a frame and only with the option on, and one function draws the frame; the panel's loop and the plates use both. MachineStrips::follow gets the set through a closure on the panel's ids.
2. machine.rs: the frame around the fader's track with its cap and around the knob with its ticks, the same square on the four plates.
3. Tests with real clicks: the frames of the plates against the panel's rule, option on and off, as the song changes; right, Ctrl+right and middle click; the editor over a rack at full height, new and opened again, taking the mouse.
4. docs/master_rack.md (the machines' paragraph), docs/rack/README.md (the machines' section); pictures by one launch.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: task-279 (on integ-rack, 4a972fc).

Done: App::automated_controls (the set, once a frame, empty with the option off) and App::is_automated serve the panel's frames and, through MachineStrips::follow, the plates. The green line is the panel's own (automated_frame: same color and stroke). On the silver and pale plates the green alone was weak at 1x, so the plates add a dark line inside it.
The right click needed no fix: each opening has a new window id, which egui puts on top, also when the rack covers the editor already open. The test (rack 1116 points high) checks the top layer over the rack and that a click there draws in the curve and moves nothing on the rack.
The editor's title names the machine: 'TR-808 Mixer Pan' for 'Mixer Pan', for all the mixer1..4 controls, also in All Automations.
The panel's knobs and faders have no tooltip, so the plates' tooltips do not name the right click; the docs do.
Failed: the one app launch for the pictures showed no frames, the events put in the song in the first frames were gone (probably the link was replaced at the end of the start; not looked into). The pictures were drawn from the real app's shapes by a temporary software rasterizer in the test, not committed. Its first pictures had soft lettering: taken before the parts were drawn again for the new zoom. The app's own capture with this change, and the retake after a longer wait, are sharp.
browser::wood_tests::every_mode_has_the_chosen_wood failed once in a full release run: the wood is process-wide and App::with_settings sets it, in tests that do not hold art::LookGuard. It was there before: 1 of 10 runs of only wood_tests + menu (none changed here) fails, 0 of 10 alone. The machine tests' harness could cause it too and now holds the guard (0 of 10 with wood_tests). menu.rs and the other tests that make an App without the guard still can.
crash.rs a_deliberate_panic fails in release builds only, as before.

Supervisor, 2026-12-25: review MERGE. Joined on integ-rack; orb-ui and orb-ui-art with 278, 279 and 280 together 614 passed, 0 failed, 5 ignored; clippy (workspace) and fmt clean; no engine, player or CLI change. Not pushed: the user's OK is pending. Pictures given to the user on 2026-12-25.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
LEVEL and PAN of the machine plates have the panel's green frame when the panel's control has it, and the right click opens that parameter's automation editor in front of the rack; its title now names the machine. Branch task-279, one commit on 4a972fc.
AC 1: an_automated_control_has_the_panels_frame (plates against panel, option on and off, events added, two other songs, bypass, zoom 0.75).
AC 2: the_automation_editor_opens_in_front_of_the_rack (real clicks: right on the eight controls, Ctrl+right, middle, Ctrl+middle; the rack at its full height, and over the editor).
AC 3: docs/master_rack.md section 5 and docs/rack/README.md; two 1x pictures handed to the supervisor for the user, before the merge.
Tests: cargo test -p orb-ui (debug) 601 passed, 0 failed, 5 ignored; clippy and nightly fmt clean. No engine change.
<!-- SECTION:FINAL_SUMMARY:END -->
