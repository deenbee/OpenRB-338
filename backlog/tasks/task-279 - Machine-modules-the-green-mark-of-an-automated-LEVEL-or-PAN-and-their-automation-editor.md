---
id: TASK-279
title: >-
  Machine modules: the green mark of an automated LEVEL or PAN, and their
  automation editor
status: To Do
assignee:
  - '@agent-complex'
created_date: '2026-12-25T15:27:11Z'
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
- [ ] #1 With the option on, LEVEL and PAN of each machine module have the panel's green frame exactly when the panel's own control has it, also as the song changes, and none with the option off (tests)
- [ ] #2 A right click on LEVEL or PAN opens the automation editor of that machine's original parameter, in front of the rack; Ctrl+right click and middle click do what they do on the panel (tests)
- [ ] #3 The tooltip or help and docs/master_rack.md say it; a 1x picture is given to the user before the merge
<!-- AC:END -->
