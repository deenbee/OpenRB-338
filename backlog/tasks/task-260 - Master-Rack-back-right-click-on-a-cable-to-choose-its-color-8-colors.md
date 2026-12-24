---
id: TASK-260
title: 'Master Rack back: right click on a cable to choose its color (8 colors)'
status: Done
assignee:
  - '@agent-worker'
created_date: '2026-12-23T00:14:27Z'
updated_date: '2026-12-24T18:43:13Z'
labels:
  - ui
milestone: m-9
dependencies:
  - TASK-259
references:
  - crates/orb-ui/src/masterrack/patch.rs
  - crates/orb-ui/src/masterrack/back.rs
  - crates/orb-ui/src/rack_file.rs
  - docs/master_rack.md
priority: medium
type: feature
ordinal: 267000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The user, 2026-12-22: "si se hace click derechos sobre los cables se pueden cambiar de color, al menos hacer 8 colores diferentes de cables" (a right click on a cable lets the user change its color, at least 8 different colors).

Today only the jacks take a right click (Disconnect, masterrack/patch.rs), the cable itself takes none. A CV cable gets the next of the 8 CV_COLORS and keeps it while plugged, also when an end is moved; the color is not saved. An audio cable, automatic or by hand, has the color of the module it leaves (back::audio_color, WIRE_COLORS, the R lead a little darker).

What to build:
- A right click on any cable, audio or CV, opens a menu at the pointer: 8 named color swatches with the present one marked, Automatic (what it does today), and Disconnect. A right click on a jack with a cable has the same color choice beside its Disconnect.
- The hit test follows the drawn curve, with its swing, at every zoom, within a few pixels; where cables cross, the one drawn on top wins; a jack, a knob or an arrow (task-258) under the pointer wins over a cable. The cable under the pointer is lit a little, so that the user sees which one the click takes. A left click or drag on a cable does nothing new.
- One set of 8 colors for both kinds, easy to tell apart on every skin and from the red of a refused loop (LOOP_RED). The two leads of a stereo audio cable change together, R a little darker as today.
- A color the user chose belongs to that cable: it stays when an end or a module is moved, and goes when the cable is pulled out, or when the auto-route puts another in its place.
- It is saved with the rack in the .rbr (which goes with the song): an optional color by name on the cable. Files without it open as today and the older reader ignores unknown keys, so check that and keep the version if it holds. STORE and the presets keep it too. An unknown name is read as automatic. A change of color marks the song as modified, as another rack edit does, but does not disturb the audio: no new plan is sent to the player for it.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 A right click on a CV cable and on an audio cable opens the menu and the chosen color is drawn at once, both leads for audio (tests with real pointer events, at 0.75x, 1x and 1.5x)
- [x] #2 Hit test: crossing cables give the one on top; jacks, trims and arrows win; a right click away from every cable opens nothing (tests)
- [x] #3 The color stays when an end or a module is moved, and is gone after the cable is pulled out; Automatic brings back today's color (tests)
- [x] #4 Saved in and read from the .rbr with the song, and by STORE; older files open as before; an unknown name is automatic (tests); the audio is not touched by a color change (test)
- [x] #5 docs/master_rack.md describes the menu, the colors and the key; a 1x screenshot with the menu open and several colors is given for the user
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. rack_file/colors.rs: CableColor (8 named), Cable (audio from/to, CV from/to, the 3 fixed), CableColors side table kept by the window (not in the engine's RackSettings, so no plan is sent).
2. .rbr: optional color = "name" on [[audio]] and [[cv]], a [fixed_cable_colors] table; version stays 4 (the reader takes only the keys it knows). Save condition counts colors.
3. Keep/drop: a moved end carries the color; every other change prunes colors of cables that no longer exist (drop, disconnect, insert/move/remove).
4. back.rs: one background widget under jacks/trims/arrows; leads listed in draw order, hit on the Bezier, topmost wins, hovered cable lit; menu at the pointer; jacks' menus get the same choice.
5. A color change marks the song modified (the task's words) and returns no rack change. Premise check: other rack edits do NOT set doc.modified today; file a Decide task for that.
6. Tests, docs, screenshots, README picture.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-a55781a38931bc374 (on top of integ-rack ec27265).

Implementation:
- rack_file/colors.rs: CableColor (yellow, orange, green, cyan, blue, purple, pink, white; none red), Cable (audio from/to, CV from/to, fixed), CableColors kept by the window (PatchUi::chosen), not in RackSettings: no plan reaches the player.
- back.rs: one click widget under every jack, knob, arrow and button (cables_id); hit test on the drawn Bezier with its swing, the line under the pointer first (topmost), else the topmost within 4 screen points; arrows excluded, also disabled ones. Lit cable = 35 % toward white.
- .rbr: color = "name" on [[audio]] / [[cv]], [fixed_cable_colors] for the three fixed cables; version stays 4. Older readers take cables with get("from"/"to"/"trim") only and ignore other keys (read in cables_from_value and patch_from_values).
- Choices made within the task's text: "any cable" includes the three fixed ones (Disconnect disabled on them). A dragged module has its audio cables remade by the auto-route, so those lose the color; the arrows and every cable that stays keep it; CV cables are never touched by a module move.
- The task says other rack edits mark the song modified: they do not (app.rs only calls send_rack). Colors mark it, as required; task-272 (Decide) asks about the rest.
- Base: integ-rack ec27265 (not yet on main), as the supervisor asked; not rebased onto main.
Evidence:
- cargo test -p orb-ui: 532 passed, 0 failed, 5 ignored. clippy --all-targets -D warnings: exit 0. cargo +nightly fmt --all --check: clean. Engine unchanged (no file of orb-engine), so no golden or no_alloc run.
- Existing tests changed: patch.rs unit tests call auto_color(out) where they called color(out), which now takes the cable. No assertion changed.
- Screenshots (temporary raw_input_hook in app.rs, removed; ORB_UI_CONFIG on a scratch ui.toml; no mouse driven): 1x back with the menu over a lit CV cable in scratchpad/shot/cable_colors.png; skins 1, 2 and 3 looked at with colored cables (purple, green, white, orange, yellow, cyan read well beside the red ones; blue and pink were off screen there).
- assets/readme/rack-back.webp retaken: 719x776, 99196 bytes (was 87520). Recipe as task-261: --size 1000x800 --ppp 1 --rack-back, rack_zoom 0.75, crop 719x776+201+116; rack of shot/readme/back.rbr with ORB-Vinyl and ORB-EQ1 added and some cables colored.
- Not verified: a real mouse in a live window (tests send egui pointer events).

Supervisor: reviewer verdict MERGE on 946da06. Supervisor's checks on the four rack tasks together (268, 259, 271, 260 at 029394f): 1196 passed, 0 failed, 13 ignored (80 programs); corpus_golden 4 and no_alloc 3 in release; clippy and nightly fmt clean. The picture was given to the user in the session, 2026-12-24. Open for the user: a dragged module's audio cables go back to the automatic color.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
A right click on any cable on the back of the Master Rack (or on a jack with one) picks one of 8 colors or Automatic; the menu also has Disconnect. The color stays with its cable (moved ends, arrows), goes when the cable is pulled out or remade by the auto-route, is saved in the .rbr with the song and by STORE, and marks the song modified without touching the audio. cargo test -p orb-ui 532 pass, clippy and fmt clean. ACs: 1 a_right_click_on_a_cable_gives_it_a_color (0.75x, 1x, 1.5x); 2 the_cable_on_top_wins, jacks_trims_and_arrows_win_over_a_cable; 3 the_color_stays_with_its_cable; 4 the_colors_are_saved_in_the_rbr, a_cable_color_is_saved_with_the_song, store_keeps_the_colors; 5 docs/master_rack.md 3d and scratchpad/shot/cable_colors.png. Branch worktree-agent-a55781a38931bc374, one commit on integ-rack (ec27265). Follow-up decision: task-272.
<!-- SECTION:FINAL_SUMMARY:END -->
