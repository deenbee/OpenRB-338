---
id: TASK-265
title: 'Master Rack: MASTER IN as a low plate with a horizontal TRIM slider'
status: Done
assignee:
  - '@agent-worker'
created_date: '2026-12-23T00:45:56Z'
updated_date: '2026-12-24T02:04:48Z'
labels:
  - ui
milestone: m-9
dependencies:
  - TASK-263
  - TASK-267
references:
  - crates/orb-ui/src/masterrack/plate.rs
  - crates/orb-ui/src/masterrack/patch.rs
  - crates/orb-ui/src/masterrack/back.rs
  - crates/orb-ui/src/masterrack.rs
  - docs/master_rack.md
  - docs/rack/README.md
priority: medium
type: enhancement
ordinal: 272000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The user, 2026-12-22: "en cuanto al diseño del modulo master in, hacerlo mas pequeño no tan alto, aprobechar el ancho para colocar el texto y lo que resta y que el alto sea mas pequeño ya que es un modulo de una sola funcion [...] podria ser un modulo con un deslizable pará aprobechar mas el ancho y usar el estilo del deslizable de bitcrush pero en horizontal" (make MASTER IN lower, use its width for the text and the rest; a horizontal slider in the style of the bitcrusher's).

Today the front (plate.rs, master_in_unit) has one TRIM knob under its title and the plate is about 130 pt high. MASTER IN is already unique and fixed above the patch's modules; that does not change.

Front: one row: the title MASTER IN, the label TRIM, a wide horizontal slider -12 to +12 dB with a 0 dB mark and the value at its right. The slider is the F38-BCSH LEVEL fader (masterrack.rs, fader) laid down: the same groove, cap and colors, the same drag, Shift, wheel and double click (reset to 0). Share the code with the vertical one if it stays simple. What the knob shows and does today must not be lost: the CV modulation mark, any context menu, and the tooltip.

Back: it decides the height today, since front and back keep the same height: 78 pt for the jacks (UPPER_MIN_SMALL) plus a CV strip for the single TRIM input (patch.rs, needed_height). Put the TRIM CV jack and its trim pot in the same row as the audio jacks, in a free place, and drop the strip on this plate only. Then the plate can be about as low as MASTER OUT and the splitter (78 pt); lower if the jacks and labels still fit.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 MASTER IN is at most 78 pt high, front and back alike, with title, slider and value in one row, at every skin and zoom; nothing overlaps (test)
- [x] #2 The slider sets input_trim_db over the same range as the knob, with drag, Shift, wheel and double click, reaches the player, and shows CV modulation as the knob did (tests)
- [x] #3 On the back the TRIM CV input keeps working (cable, trim, context menu) in its new place, clear of the audio jacks and the serial plate; existing .rbr files load unchanged; the other plates keep their layout (tests)
- [x] #4 docs/master_rack.md and docs/rack/README.md describe it; 1x screenshots of front and back are given for the user
- [x] #5 MASTER IN's TRIM is -24 to +3 dB, default 0, everywhere (registry, slider, .rbr clamp); a file's value over +3 loads as +3, every other loads and sounds bit-equal (tests)
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. masterrack.rs: split unit_with's frame into unit_frame; add unit_row (title and controls in one centered row, 60 pt of content, so the plate is 78 pt). Factor the fader's input and art into helpers with an axis, and add the horizontal slider (live CV mark under the groove, tooltip as the knob's).
2. plate.rs: MASTER IN is one row: title, TRIM, slider, value; default_height 84.
3. patch.rs/back.rs: MASTER IN has no CV strip; its TRIM jack and trim pot sit in the audio jacks' row left of AUDIO IN under a CV INPUT heading.
4. Tests with real pointer events, clearances at three skins and zooms; docs; 1x pictures.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-22: task-267 lands first (inputs left, outputs right); place the TRIM CV jack accordingly, on the left side with the inputs.

Branch: worktree-agent-a41b04810377b4d9a (base ba8fcaf, task-267).

What the TRIM knob did (knob_with): drag, Shift, wheel, double click, the teal CV ring with the effective value in the tooltip (live::find by the field's address). It had no right click menu and no test or automation id; the only count of it in the tests is the_parts_are_rasterized_... (front knob sides 128 -> 126). All kept on the slider, which also has a fixed widget id (master_rack_input_trim).
SKIN: the vertical LEVEL fader does not follow it (fixed colors); the slider does the same. The plate's surface and the back's trim pot follow SKIN as before.
Wheel: like the fader and the knobs, the slider takes the wheel only while the pointer is over its 30 pt groove and does not consume it, so the rack scrolls as before. Shift+wheel does nothing on any of them (egui turns it into a horizontal scroll), so Shift is fine drag.
Numbers: MASTER IN 136 -> 84 pt with the gap (plate 130 -> 78), front and back, at three skins and zoom 0.75/1/1.5. The fader's input and art are now shared by both orientations (FaderLay).
Pictures at 1x (SKIN 3, headless --screenshot with a scratch ORB_UI_CONFIG, the back flipped after the front had been drawn, through a temporary edit of App::screenshot that is not committed): master_in_front.png and master_in_back.png in the session scratchpad's shot folder.

Evidence, all in crates/orb-ui/src/masterrack/master_in_test.rs (real pointer events):
AC1 the_front_is_one_row_and_the_plate_is_78_points_front_and_back (3 skins x zoom 0.75/1/1.5).
AC2 the_slider_drags_wheels_and_resets_the_trim (drag, Shift, range ends, wheel, double click; each returns changed, what the app sends to the player) and a_modulated_trim_is_marked_under_the_slider.
AC3 the_back_has_the_cv_input_in_the_jacks_row, the_cv_input_takes_a_cable_a_trim_and_disconnect; no file format changed (old_rack_files tests pass); the other plates keep strip_count = all their inputs.
AC4 docs/master_rack.md, docs/rack/README.md (docs_page_test passes), the two pictures.
cargo test -p orb-ui: 508 passed, 0 failed, 5 ignored. clippy --all-targets -D warnings (workspace) and nightly fmt --check clean.

Review round (2026-12-23). The user saw the pictures: the slider must not take the whole width, only 30 %. The groove is now 30 % of the plate's width (at least 32 pt on a very narrow rack), right after TRIM, the value beside its right end, the rest of the plate plain; this replaces the description's 'wide'. A Shift drag of 20 points stays under 1 dB; a double click sets exactly 0 dB (tests). Review of the first commit (no defect): column/tests.rs now checks MASTER IN's CV recess in the audio row instead of its empty strip; a tighter recess check and a renamed variable in master_in_test.rs; docs wording and reflow. FADER_TIP and the CV tooltip read right for a slider and are unchanged. master_in_front.png taken again; the back is unchanged. cargo test -p orb-ui 508 passed, 5 ignored; clippy and fmt clean.

Range change (2026-12-23). The user, told that TRIM went to +12 dB: "de -24 a 3db creo que esta bien". MASTER IN's TRIM is now -24 to +3 dB, default 0: orb_engine::master_rack::INPUT_TRIM_MIN_DB / INPUT_TRIM_MAX_DB, used by the registry (key unchanged), the slider and the .rbr reader. The DSP is unchanged.
Places that had -12/+12 for input_trim_db: master_rack/params.rs, master_rack.rs (doc comment), master_rack/legacy/params.rs (the frozen copy's registry takes the live range so the equivalence scenarios set the same values on both; its chain is untouched), orb-ui plate.rs and rack_file.rs, docs/rack/README.md, docs/master_rack.md, docs/master_rack_dsp.md, and their tests. No CLI, JSON or ui.toml user of the range. The frozen legacy/mod.rs doc comment keeps the old text; EQ, compressor and the other +-12 dB controls are not this one.
Old files: a value over +3 loads as +3, silently (value clamping never had a report; only CV trims are counted); every other value loads with the same bits. A file cannot have had less than -12. Factory presets: all have 0 dB (asserted), none over +3.
CV: a cable into TRIM now moves over 27 dB, not 24, and from 0 dB only 3 dB upward (the user was told). A song whose .rbr has a cable on TRIM therefore sounds different; static values do not.
The slider's 0 dB mark is at 24/27 of the travel; a double click sets exactly 0.
Sound at 0 and -12 dB: equivalence.rs the_trim_sounds_as_before_at_0_and_minus_12_db, bit for bit against the frozen chain.
Release: orb-engine corpus_golden 4 passed, orb-player no_alloc 3 and reserved 1 passed. cargo test: orb-engine 362, orb-ui 510, orb-player 43 passed, 0 failed. clippy and nightly fmt clean. master_in_front.png taken again.

Third review, 2026-12-23 (0cc5bdc): SEND BACK for one text point, the frozen copy's exception (its registry's trim range) was not stated in legacy/mod.rs and docs/modular_rack.md section 9. Added by the supervisor; no code changed.

Supervisor, merge 2026-12-23: reviewer verdict MERGE. Supervisor's checks on 49f46db: 1162 passed, 0 failed, 13 ignored (80 programs); corpus_golden 4 and no_alloc 3 in release; clippy and nightly fmt clean. Rebased after that on backlog-only commits.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
MASTER IN is a 78 pt plate (was 130) front and back: the front is one row (title, TRIM, a horizontal slider 30 % of the plate's width, drawn and driven like F38-BCSH LEVEL, with the 0 dB mark, and the value beside it), with a teal mark under the groove when a CV cable drives it; the back's TRIM jack and trim pot are in the audio jacks' row left of AUDIO IN under CV INPUT, with no strip. TRIM's range is -24 to +3 dB (was +-12), default 0; older files over +3 load as +3, other values unchanged; CV into TRIM moves over the new range. Branch worktree-agent-a41b04810377b4d9a, one commit. cargo test: orb-engine 362, orb-ui 510, orb-player 43 passed; corpus_golden and no_alloc pass in release; clippy and fmt clean.
<!-- SECTION:FINAL_SUMMARY:END -->
