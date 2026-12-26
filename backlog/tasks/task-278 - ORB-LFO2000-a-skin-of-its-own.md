---
id: TASK-278
title: 'ORB-LFO2000: a skin of its own'
status: Done
assignee:
  - '@agent-worker'
created_date: '2026-12-25T14:26:36Z'
updated_date: '2026-12-26T01:19:05Z'
labels:
  - ui
milestone: m-9
dependencies:
  - TASK-275
references:
  - crates/orb-ui/src/masterrack.rs
  - docs/master_rack.md
  - docs/third_party_modules.md
priority: low
type: enhancement
ordinal: 284000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The user, 2026-12-25: "me gustarai que el modulo del lfo tenga skin propios, dejar anotado para despues re diseñar mas que nada su skin propio, el resto queda igual de momento" (the LFO module should have its own skin; noted for later: redesign mostly its skin, the rest stays as it is for now). Start it when the user says so.

ORB-LFO2000 is drawn with the rack's common plate and follows the SKIN button. Give it a look of its own, as task-275 gave the four machine modules (own art in assets/ui, drawn whatever SKIN says; the user liked those: "Me gustan así").

- Only the look: background, lettering, the two LFO panels, wave displays, lights, and the knobs and buttons in the module's own style. The controls, their places, ranges, values, height, CV jacks, sound and the .rbr format stay as they are.
- The back keeps the rack's common look, with at most a small accent of the module's color, as the machine modules have.
- Every copy of the module has the same skin.
- Labels, values and lights read well at every zoom; the art is ours, vector, without logos or brand names; static parts are cached.
- The user chooses the style: before building, show two or three different proposals as 1x pictures of the whole module (for example an analog modular style, a dark laboratory instrument with green or cyan displays, a colored metal plate), and build the chosen one.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 The user chose the style from pictures of two or three proposals
- [x] #2 ORB-LFO2000 has that look under the three SKIN choices, and its layout, controls, sound and files are unchanged (tests)
- [x] #3 docs/master_rack.md and docs/rack/README.md are up to date, with the module's new picture, and 1x pictures of the front and back are given to the user before the merge
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. Show three skins as 1x pictures (this round); the user chooses (AC 1).
2. Keep the chosen one: remove the other two, current() and shot_tmp.rs; move its static art (plate, section boxes) to cached parts in orb-ui-art / assets/ui as task-275 did.
3. Update the rate LED test, add tests (same look under the three SKIN choices, unchanged heights and controls); a small color accent on the back.
4. docs/master_rack.md, docs/rack/README.md with the module's picture; 1x front and back pictures before the merge.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-a52fb42288f570797, based on integ-rack 8a9decf.

Round 1 (proposals, uncommitted in the worktree): A analog modular (brushed aluminum, black fluted knobs, red lamps), B laboratory instrument (hammered blue-gray enamel, green scope displays), C boutique (burnt orange, cream print and knobs). Code: masterrack/lfo_skin.rs (Skin, one const per proposal; lfo_skin::current() is the TEMPORARY selector), lfo.rs lays out the unit's plate itself, KnobExtra.skin, live::ring_in. TEMPORARY: masterrack/shot_tmp.rs (and its mod line) renders the rack with egui and a software rasterizer, no window: SHOT_DIR=... cargo test -p orb-ui --lib shot_tmp. Pictures in the session scratchpad, shot/lfo_{a,b,c,all}.png. Layout kept: same allocations, the existing heights test passes; the rate LED test still expects the old disc (radius 3.5, amber) and must follow the chosen skin.

Round 1 check (cargo test -p orb-ui --lib lfo, skin A): 9 pass, 1 fails: column::tests::the_second_lfos_rings_are_on_their_own_plates counts live dots in the teal live::RING, while the skins draw them in their own color. With the rate LED test this must be settled for the chosen skin. No other tests, clippy or fmt run in this round.

2026-12-25, the user chose A, analog modular ("creo que es dificil pero el diseño A fue el que mas me gusta"). B, C, the selector and the temporary shot code are removed.

Built: the brushed aluminum and the knob are orb-ui-art parts (parts/lfo.rs: rack_face_lfo, rack_knob_lfo_body/_pointer/_cap), rasterized once per size as the machine plates are; the rest is painted by masterrack/lfo_skin.rs at the layout's places (no layout, engine or rack_file change). Polish on A: knob centers snapped to a pixel's middle, the small labels drawn once (the doubled draw blurred them), title and CONTROL VOLTAGE moved further inside the printed frame, one accent (the display's dot is the lamps' red, gray with the LFO off, instead of cyan), the live ring a darker teal (0x005f6b, 3:1 or more on the aluminum). The back has a mark of aluminum and red by the name (machine::swatch, shared with the machines).

Changed old tests (none weakened): column::tests::the_second_lfos_rings_are_on_their_own_plates now wants ORB-LFO2000's ring color on its plates, teal on the EQs', and none of the other color on either; the rate LED test finds the rate lamp by a radius of its own (4.1, a switch lamp is 3.9), so a switch lamp cannot satisfy it any more; column::tests::every_kind_has_its_name_and_its_front_in_the_skin wants 11 grain pictures instead of 12 under SKIN 2 and exactly one ORB-LFO2000 aluminum at both skins.
New tests (masterrack/lfo_skin_test.rs): the four copies draw the same shapes under the three SKIN choices and share one texture per part; the title row is clear on #1 to #4; contrast of the print, values, ring, lamps and trace.

Pictures: drawn from the app's own shapes and textures by a temporary software rasterizer, no window opened (removed again). Scratchpad shot/: lfo_final_front, lfo_final_back, lfo_final_states (SKIN 1 and 2, a second copy with both LFOs off, rings, zoom 0.75x and 1.5x), lfo_final_hover (a knob dragged, a switch and the display hovered). docs/rack/lfo.webp is the new plate. assets/readme/rack.webp had the plate's visible part replaced by the new render and rack-back.webp got the mark by the name drawn in: the rest of both pictures is as before.

Acceptance evidence:
- AC 1: three proposals shown as 1x pictures; the user chose A (quote above).
- AC 2: lfo_skin::tests::every_copy_has_the_look_at_every_skin (four copies, SKIN 1 to 3, same shapes); the heights test the_lfo_unit_draws_in_every_texture_and_zoom_and_the_back_matches and the rack file tests pass unchanged; the diff touches no orb-engine or rack_file code.
- AC 3: docs/master_rack.md, docs/rack/README.md, docs/rack/lfo.webp and assets/ui/README.md updated. The 1x front and back pictures are in the session scratchpad (shot/lfo_final_front.png, lfo_final_back.png): the supervisor gives them to the user before the merge.

Also checked in pictures: both LFOs off, a dragged knob, a hovered switch and display, rings, zoom 0.75x, 1x, 1.5x. Not looked at: the real window on the GPU.

Third changed test: masterrack::tests::the_parts_are_rasterized_at_their_size_on_the_screen_at_every_zoom: ORB-LFO2000's knobs are no longer the SKIN's, so its knob shadow is added to the knob parts (the counts 134 and 262 stay), the SKIN plate count is 26 sides instead of 28 and the aluminum face is checked at its size too (2 sides on the front).

Final run on this tree (cargo test -p orb-ui -p orb-ui-art): 611 passed, 0 failed, 6 ignored; cargo clippy --all-targets -- -D warnings clean; cargo +nightly fmt --all --check clean.

Rebased onto integ-rack with task-279 (automation marks on the machine plates) and task-280 (a new task): no conflict. Rerun on the rebased tree: cargo test -p orb-ui -p orb-ui-art 613 passed, 0 failed, 6 ignored; clippy and nightly fmt clean.

Supervisor, 2026-12-25: review MERGE. Joined on integ-rack; orb-ui and orb-ui-art with 278, 279 and 280 together 614 passed, 0 failed, 5 ignored; clippy (workspace) and fmt clean; no engine, player or CLI change. Not pushed: the user's OK is pending. The user approved the final pictures on 2026-12-25 ("Sí, me gusta así").
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
ORB-LFO2000 has its own look, the analog modular style the user chose: brushed aluminum, black fluted knobs, thin printed lines, red lamps, the same under the three SKIN choices and on every copy, with a mark by its name on the back. Only the look changed: no engine, layout, control or .rbr change. New art parts in orb-ui-art (parts/lfo.rs), painting in masterrack/lfo_skin.rs. cargo test -p orb-ui -p orb-ui-art: all pass; clippy --all-targets -D warnings and nightly fmt clean. Branch worktree-agent-a52fb42288f570797, one commit; not merged. The supervisor gives the user the front and back pictures before merging.
<!-- SECTION:FINAL_SUMMARY:END -->
