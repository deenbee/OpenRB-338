---
id: TASK-253
title: 'UI: third-party module fronts, the module column and faults'
status: To Do
assignee:
  - '@agent-complex'
created_date: '2026-12-22T00:52:52Z'
updated_date: '2026-12-26T16:20:20Z'
labels:
  - ui
  - tests
milestone: m-10
dependencies:
  - TASK-251
  - TASK-252
references:
  - docs/third_party_modules.md
priority: medium
type: feature
ordinal: 260000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Draws modules from their panel.svg and manifest. Read docs/third_party_modules.md, sections 6 and 7 (7.4, the back, is the
next task), and 2.4 and 5.4 for the messages. The look of the column is task-246's.

- The title row, ACTIVE, screws and texture come from unit_with (crates/orb-ui/src/masterrack.rs);
  plate.rs and column.rs are lists of built-in kinds today and must take modules known at run time.
- part_texture and raster (crates/orb-ui/src/app.rs) take `&'static [u8]` art: accept shared bytes,
  with the module's id, version and hash in the cache key, and drop textures after a RESCAN.
- Rasterize on a worker, with the preview that exists. Never on the audio thread.
- Undo, the preset menu and .rbr saving follow the built-in modules.

A module stopped by the overload guard (section 2.3 of the document) shows its own reason, and says that an
export will play it. Export asks before it starts for missing modules and for modules stopped by
their own fault, with a different text for each and in one question; it does not ask for guard stops,
and names them when it ends. The table is in section 10. USE with the installed version's number is
a button on the plate of a module saved by another major version (5.3).
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 The example module shows its panel, its six parts work, and drag, Shift, wheel and double click behave as on ORB-EQ1
- [ ] #2 Panels and knobs are as sharp as the built-in ones at 1x, 1.5x and 2x zoom (screenshots looked at)
- [ ] #3 The column lists the third-party modules as task-246 decided, bad ones dimmed with their problem, and RESCAN works
- [ ] #4 FAULT with its reason, RESTART and LOAD are on the plate, and the status bar says a fault once
- [ ] #5 docs/master_rack.md and the help of the keys describe it
- [ ] #6 A missing module shows its plain plate and keeps its place
- [ ] #7 Export follows the table of section 10: it asks for a missing module and for one stopped by its own fault, each with its reason, does not ask for a guard stop, and says at the end which modules were stopped live or faulted in the export
- [ ] #8 A module without panel.svg is drawn on the rack's plate and follows the SKIN button, one with it looks the same at every position; own and rack knobs work on both kinds of panel (tests over the four combinations and the skins, screenshots looked at)
- [ ] #9 Without parts in the manifest the controls are laid out by the rule of 7.1, with no overlap at 1 to 64 controls and 0 to 8 meters (test)
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
The user, 2026-12-22: "si el modulo tiene skin propio se usa ese, en caso que el modulo no tenga skin se usan los predeterminados funcional con el boton de alternar skins" and "al igual que los knobs se usan knobs predeterminados en caso que el modulo no tenga knobs propietarios del mismo". docs/third_party_modules.md 7.1 has the rule: panel.svg and the knobs own art are optional and independent of each other.

From the user's idea of a tape machine module (draft-004, 2026-12-23): the panel of docs/third_party_modules.md 7 has a bar meter and an LED, but no needle and no picture that turns or glows with a meter. Consider adding both (a needle meter with VU ballistics, a turning or glowing picture) to the format before building this task: it is cheaper than changing the format later.

2026-12-26, from task-245: the module's tooltip shows its license too, with the author (docs/third_party_modules.md 9.4).
<!-- SECTION:NOTES:END -->
