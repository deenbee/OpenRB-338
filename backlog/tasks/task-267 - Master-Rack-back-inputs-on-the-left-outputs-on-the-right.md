---
id: TASK-267
title: 'Master Rack back: inputs on the left, outputs on the right'
status: Done
assignee:
  - '@agent-worker'
created_date: '2026-12-23T01:30:30Z'
updated_date: '2026-12-23T22:38:48Z'
labels:
  - ui
milestone: m-9
dependencies:
  - TASK-263
references:
  - crates/orb-ui/src/masterrack/back.rs
  - crates/orb-ui/src/masterrack/patch.rs
  - docs/master_rack.md
priority: medium
type: enhancement
ordinal: 274000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The user, 2026-12-22: "otro detalle los inputs me gustan hacia la izquierda y los outputs a la derecha" (I like the inputs to the left and the outputs to the right).

Today every rear plate has its audio outputs at the left and its inputs at the right (back.rs, groups). Swap them on every plate:
- plain modules: AUDIO IN left, AUDIO OUT right;
- SPLITTER: AUDIO IN left; OUT A, OUT B right;
- MIXER: IN 1 to IN 4 left, in that order; AUDIO OUT right;
- MASTER IN: AUDIO IN left; MIX OUT, 808 KEY OUT, 909 KEY OUT right;
- MASTER OUT: AUDIO IN left; AUDIO OUT, METER OUT right;
- ORB-METER 9700: METER INPUT left;
- ORB-LFO2000: its CV outputs toward the right as far as the name and serial plate allow; the CV INPUT strips keep the full width below.
The top plate stays: FROM REBIRTH MIXER at the left is what comes into the rack and TO AUDIO OUTPUT at the right what leaves it.

L stays left of R in each pair. The inputs' column and the outputs' column line up from plate to plate. The fans, vents, the F38-BCSH window and the ORB-Rotary window at the left end keep their size: the windows are short of OUT_X today, so the input column takes that place. Outputs stay clear of the name, BYPASS light and serial plate. This is only drawing: patches, .rbr files, cable colors and hit tests by port do not change.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 On every rear plate the audio inputs are left of the outputs, in aligned columns, with L left of R (test over all kinds)
- [x] #2 Jacks and labels are clear of fans, windows, vents, arrows, names, lights and serial plates at 0.75x, 1x, 1.5x and every skin (test); no fan or window is smaller and no plate taller than before
- [x] #3 Cabling by drag, the context menus and existing .rbr files work as before (existing tests pass, changed only where they name positions)
- [x] #4 docs/master_rack.md and the README follow; a 1x screenshot is shown to the user before the merge
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. back.rs groups: one input column IN_X=0.30 (where AUDIO OUT was, right of the fans of ORB-EQ1 and ORB-Vinyl, so windows and fans keep their size) and one output column OUT_X=0.68 (short of the longest names). Plain modules in IN_X / out OUT_X. Several outputs (SPLITTER, MASTER IN, MASTER OUT) end on OUT_X, 0.12 apart; MIXER's four inputs start on IN_X, 0.09 apart. METER INPUT on IN_X. Top plate unchanged.
2. patch.rs: ORB-LFO2000's CV outputs move right (OUT_LEFT 130 to 210), 14 pt short of the serial sticker.
3. Tests: back.rs, columns and L/R over every kind; column/tests.rs, clearances of every jack at 3 skins and 3 zooms.
4. docs/master_rack.md and docs/rack/README.md say where inputs and outputs are; README picture left to task-260.
5. Two 1x pictures with a throwaway build (front drawn first, then flipped), reverted.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-a9cba6190d1b50ef6 (base 299e67b).

Places (fractions of the plate's width, 882 pt at 1x): inputs IN_X 0.30, outputs OUT_X 0.68. SPLITTER outputs 0.56, 0.68; MASTER IN outputs 0.44, 0.56, 0.68; MASTER OUT 0.56, 0.68; MIXER inputs 0.30, 0.39, 0.48, 0.57; METER INPUT 0.30; top plate unchanged. ORB-LFO2000's first CV output 210 pt from the left (was 130).
The bitcrusher's and Rotary's windows now end short of IN_X, at the same place as before; fans unchanged.
First run of the clearance test failed only on ORB-LFO2000's own jack numbers, inside their group wells; the test now leaves them out. No existing test named an old position, so none was changed.
Pictures (throwaway hook in app.rs and masterrack.rs: front first, flipped at frame 20, taller window, scroll offset; reverted), 1x, scratch ui.toml, the user's configuration folder unchanged: scratchpad/shot/sides_1.png (top to ORB-EQ1) and sides_2.png (SPLITTER, MIXER, MASTER OUT), not committed. Looked at: the chain reads, each cable hanging in a U; cables pass over some jack labels, as before the change.
Rebased onto main 9cec382 (backlog and docs only since base 299e67b); tests, clippy and fmt run after it.

Review round 1: docs/third_party_modules.md 7.4 still said outputs left, inputs right; corrected by the supervisor. AC #4: the user saw both pictures on 2026-12-23 and approved them ("Me gusta así").

Merged by @supervisor on 2026-12-23 after review (MERGE, round 2). orb-ui tests, clippy (workspace) and nightly fmt pass; the other crates do not change.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
On every rear plate the audio inputs are now in one column at the left (30 % of the width) and the outputs in one at the right (68 %); ORB-LFO2000's CV outputs moved right. The top plate is unchanged. Drawing only: ports, cables, .rbr and hit tests as before. docs/master_rack.md and docs/rack/README.md say so; the README picture is left to task-260.
AC1: inputs_are_at_the_left_and_outputs_at_the_right (every kind). AC2: every_jack_of_the_back_is_clear_of_the_rest (3 skins, zoom 0.75, 1, 1.5, up to 4 copies of the long names; windows keep their size); fans and plate heights by the existing fan and alignment tests. AC3: existing tests pass unchanged. AC4: the docs are done; left unchecked because the 1x pictures (scratchpad/shot/sides_1.png, sides_2.png) still have to be shown to the user before the merge; the supervisor has looked at them.
Tests on main 9cec382: cargo test -p orb-ui 503 passed, 0 failed, 5 ignored; clippy --all-targets -D warnings and nightly fmt --check clean. The full workspace suite was not run. Branch worktree-agent-a9cba6190d1b50ef6.
<!-- SECTION:FINAL_SUMMARY:END -->
