---
id: TASK-215
title: 'Decide: the app settings do not keep the rack''s CV cables'
status: Done
assignee:
  - '@pingw33n'
created_date: '2026-12-16T01:22:46Z'
updated_date: '2026-12-16T01:56:37Z'
labels:
  - decision
  - ui
milestone: m-9
dependencies: []
references:
  - crates/orb-ui/src/app.rs
  - crates/orb-ui/src/settings.rs
  - docs/modular_rack.md
priority: medium
type: spike
ordinal: 225000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Context: since task-197 the app writes ORB-LFO2000's controls, the CV cables and the CV trims to ui.toml (rack_lfo, rack_cv, rack_cv_trim; crates/orb-ui/src/app.rs about lines 367 and 1506) and restores them at the next start, and docs/modular_rack.md 8.3 planned to add the modular patch (rack_patch, rack_lfos). The user found cables connected after reopening the app without having saved anything.

The user's words (translated): the wiring must not be kept if the song was not saved; when the app opens, the default rack must have no CV connected; it is kept only if the user saved the rbs.

Options:
A. ui.toml keeps nothing of the rack's patch: no CV cables, trims, LFO controls, modules or audio cables. The rack starts as the default patch, and the patch is kept only in the NAME.rbr written beside a saved song (rack on) or in a .rbr saved by hand.
B. Keep restoring the last session (as today).
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 The user chose an option
<!-- AC:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Decided by @pingw33n on 2026-12-15: option A, for the whole rack. At start the app loads no knob and no setting of the rack (CV cables, trims, LFO controls, modules, audio cables, unit controls); only the visual preferences are restored, such as the chosen skin (rack_texture; also rack_zoom and rack_cable_anim). The rack's state is kept only with a saved song (NAME.rbr) or a .rbr saved by hand. The same day the user extended it to changing songs: File > New, and opening a song without its .rbr, return the rack to its default state instead of keeping the previous song's. Applied by task-206.
<!-- SECTION:FINAL_SUMMARY:END -->
