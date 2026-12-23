---
id: TASK-259
title: >-
  Master Rack: a module dropped in the rack always joins the chain there, and
  the line says where
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-23T00:07:06Z'
labels:
  - engine
  - ui
milestone: m-9
dependencies:
  - TASK-258
references:
  - crates/orb-engine/src/master_rack/patch.rs
  - crates/orb-ui/src/masterrack/column.rs
  - docs/modular_rack.md
  - docs/master_rack.md
priority: medium
type: enhancement
ordinal: 266000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The user, 2026-12-22: "si el usuario agrega un modulo nuevo el cable se auto conecta justo en la cadena donde se solto el modulo, la idea que aparezca una linea visual que identifique donde cae el nuevo modulo" (a new module is cabled by itself into the chain right where it was dropped, and a line shows where it falls).

Both exist in part. An amber line shows the place while a module is dragged (column.rs, drop_line, drawn 3 points wide). The auto-route (docs/modular_rack.md 4, RackPatch::auto_route) puts the new module M into the cable from the module above, A, to the one below, B, but only when that very cable exists. When the user cabled by hand, or moved a module with the arrows of task-258 (which leave the cables alone), A and B are often not cabled to each other, and then M gets only the free ports: it can end up with no cable, or with one end only, and is not heard.

New rule for the audio of a module inserted between A and B (main ports, as today):
1. cable A to B: M goes into it (as today, so the default rack behaves the same);
2. else, A's output is cabled to some X: M goes into that cable, A to M to X (right after the module above);
3. else, B's input is fed by some Y: M goes into that cable, Y to M to B;
4. else: the free ports, as today, with the cycle check.
Going into an existing cable cannot close a cycle and leaves every other cable alone. An LFO takes no audio cable. The front's drag of a module by its title uses the same auto_route and so gets the same rule.

The line: easy to see on every skin, in front and on the back; next to the module in the hand, say in short where it goes in the chain, by the cable it will join and not by the neighbors on screen when they differ (for example ORB-EQ1 > new > STEREO). On the back, the cable that will be opened is highlighted while the module is over it.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Engine: rules 1 to 4, each with a test, hand-cabled and arrow-moved racks included; no other cable changes; the default rack inserts exactly as before
- [ ] #2 A module dropped in a rack whose neighbors are not cabled to each other ends up with its input and its output cabled whenever A's output or B's input has a cable (test)
- [ ] #3 While dragging, the line and the text name the place and the chain neighbors the drop then really makes (test that compares them with the patch after the drop, front and back)
- [ ] #4 On the back the cable that will be opened is highlighted (test); nothing of it stays after the drop or Escape
- [ ] #5 docs/modular_rack.md section 4 and docs/master_rack.md state the new rules; corpus_golden and no_alloc pass; a 1x screenshot of the drag, front and back, is given for the user
<!-- AC:END -->
