---
id: TASK-224
title: 'Tracker UI: the loop start and length displays editable, as on the panel'
status: Done
assignee:
  - '@agent-worker'
created_date: '2026-12-17T23:54:11Z'
updated_date: '2026-12-19T22:50:56Z'
labels:
  - ui
milestone: m-5
dependencies:
  - TASK-223
references:
  - crates/orb-ui/src/tracker.rs
  - crates/orb-ui/src/model.rs
  - docs/ui_spec.md
priority: medium
type: feature
ordinal: 234000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why

The user (2026-12-17) wants the tracker window (ORB-TKR) to let them change the loop's bars, not only show them, in step with the main panel.

## Context

- The tracker's position strip (`position_strip` in crates/orb-ui/src/tracker.rs, about line 1236) shows the panel's song position display with its arrows, passed in as the `song_pos` closure, which reuses the panel's own widget and behavior.
- After that, the strip has read-only displays: the position, the time, the tempo, and the loop as `LOOP START  LEN` with an LED for Loop on or off (`Readout::looped`, about line 1124).
- The main panel has two loop displays, each with up and down arrows (docs/ui_spec.md, the table about lines 230-235):
  - Loop start: shows `start / 768 + 1`; its arrows move the start, keeping the length (`sub_429E5B`, `Transport::loop_start_step` in crates/orb-ui/src/model.rs about line 110).
  - Loop length: shows `(end - start) / 768`; its arrows change the length (`sub_429F18`, `loop_length_step`). Its arrows repeat while held.
  - The panel sends the change to the player as message 35, ids 12 and 16 (link.rs).
- The original's displays are start and length, not start and end. Keep the panel's semantics so both windows show and change the same thing. The user said "start y end", so state in the final summary which it is.

## What to do

- Replace the tracker's read-only loop display with the panel's two loop displays and their arrows, reused the way `song_pos` is: the same widget code, behavior, repeat and limits as the panel, not a copy.
  - Keep the LED that shows whether Loop is on.
  - In pattern mode, follow the panel: if the panel's loop displays are off or inert in pattern mode, the tracker's are too (compare task-198, where the song position display is off in pattern mode).
- A change in either window shows in the other on the same frame, reaches the player, and marks the song modified, exactly as a change on the panel does.
- Undo, if the panel's loop change is undoable, behaves the same from the tracker.
- Tests through the app: a change from the tracker's arrows changes the panel's displays, the transport and the player's loop; a change from the panel shows in the tracker; the limits hold (start 1 to the last bar, length at least 1 bar).
- Docs: the tracker's description (the module comment of tracker.rs and any doc describing the tracker).

## Constraints

- task-223 (the tracker's ZOOM) changes the same strip. This task starts after task-223 has merged, and the new displays scale with the tracker's zoom like the rest.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 The tracker shows the panel's loop start and loop length displays with their up/down arrows, reusing the panel's widget and behavior (repeat, limits), with the Loop LED kept
- [x] #2 A change from the tracker shows on the panel and reaches the player on the same frame, and a change from the panel shows in the tracker; the song is marked modified as from the panel (tests through the app)
- [x] #3 In pattern mode the tracker's loop displays behave as the panel's do (test)
- [x] #4 The displays scale with the tracker's zoom (task-223) and docs describe them
- [x] #5 The tracker has no LED and no LOOP START LEN caption over its loop displays; a Loop lever with its LED like the panel's sits at their right, and toggling it from either window shows in the other, reaches the player and marks the song modified (tests through the app)
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. app.rs: generalize the panel's bar display+arrows widget (display_with_arrows), add transport_loop_control (loop start/length, Panel::display/arrow/repeat) and transport_loop_switch (panel part, Panel::press).
2. tracker.rs: StripPart enum + strip_part; position_strip draws SongPos, LoopStart, LoopLength, LoopSwitch through one closure; remove the LED, the LOOP START LEN caption and Readout's loop fields.
3. Tests through the app at 0.75/1/1.5x; update the strip image-count tests.
4. Docs: module comment, README.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Added by the supervisor from the user's request of 2026-12-18: the green LED and the "LOOP START  LEN" caption above the tracker's loop display look wrong. Replace them: no LED and no caption over the displays. Instead, at the right of the two displays, a Loop lever like the panel's original transport.loop switch (the small toggle with its LED, the control id transport.loop, Slash key), drawn with the panel's own art and behavior. Clicking it turns Loop on and off exactly like the panel's switch: the panel's lever follows on the same frame, the player gets it, and the song is marked modified. Each display keeps a small label like the panel's (Start, Length) only if the panel has one.

Branch: worktree-agent-a71b65b9c29c12673

Evidence: tracker.rs position_strip now draws StripPart::{SongPos, LoopStart, LoopLength, LoopSwitch} through the app (app.rs transport_loop_control / transport_loop_switch, sharing display_with_arrows with the bar display): the panel's Panel::display, Panel::arrow with the held-button repeat, and Panel::press, so limits, pattern-mode inertness and events are the panel's own. LED and LOOP START LEN caption removed; no labels (the panel has none). Semantics are start and length (not start and end), as the panel. Screenshots 1x and 1.5x in scratchpad: tracker_1.0.png, tracker_1.5.png (new song, pattern mode: loop displays blank). Found a panel bug: loop_start_step panics from bar 997 up (clamp min>max, model.rs:114): filed as task-237; not fixed here (keeps the panel unchanged). cargo test --no-fail-fast: 985 passed, 0 failed, 74 programs; clippy -D warnings clean; nightly fmt check clean.

Merged by @supervisor on 2026-12-19 after review (MERGE). Supervisor checks on 9bd7d00 (on 0a63864): cargo test -p orb-ui --no-fail-fast exit 0, 22 programs, 432 passed, 0 failed, 5 ignored; the workspace run reached 43 programs, 775 passed, 0 failed before an outside kill (exit 127, not a test failure); clippy -D warnings clean; nightly fmt clean. UI-only: corpus not rerun. The supervisor fixed task-237's labels (ui only) and its bar numbering.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
The tracker's strip shows the panel's Loop start and Loop length displays with their arrows (same widget code, repeat and limits, start keeps the length, length at least a bar) and the panel's Loop lever with its LED at their right; the old LED and LOOP START LEN caption are gone. Displays are start and length as on the panel. Pattern mode: loop displays blank and arrows inert, lever works as the panel's. Changes show in both windows, reach the player's events and mark the song modified. All scale with ZOOM (tests at 0.75x, 1x, 1.5x click the arrows and lever). Tests: tracker::tests::the_loop_arrows_and_lever_change_the_panels_loop_at_every_zoom and the_loop_length_stops_at_the_limit_and_the_arrows_are_inert_in_pattern_mode, plus updated strip tests. cargo test --no-fail-fast 985 pass. Docs: tracker.rs module comment, README. Follow-up: task-237 (panel panic at loop start bar 998). Branch worktree-agent-a71b65b9c29c12673.
<!-- SECTION:FINAL_SUMMARY:END -->
