---
id: TASK-224
title: 'Tracker UI: the loop start and length displays editable, as on the panel'
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-17T23:54:11Z'
updated_date: '2026-12-18T23:29:13Z'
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
- [ ] #1 The tracker shows the panel's loop start and loop length displays with their up/down arrows, reusing the panel's widget and behavior (repeat, limits), with the Loop LED kept
- [ ] #2 A change from the tracker shows on the panel and reaches the player on the same frame, and a change from the panel shows in the tracker; the song is marked modified as from the panel (tests through the app)
- [ ] #3 In pattern mode the tracker's loop displays behave as the panel's do (test)
- [ ] #4 The displays scale with the tracker's zoom (task-223) and docs describe them
- [ ] #5 The tracker has no LED and no LOOP START LEN caption over its loop displays; a Loop lever with its LED like the panel's sits at their right, and toggling it from either window shows in the other, reaches the player and marks the song modified (tests through the app)
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Added by the supervisor from the user's request of 2026-12-18: the green LED and the "LOOP START  LEN" caption above the tracker's loop display look wrong. Replace them: no LED and no caption over the displays. Instead, at the right of the two displays, a Loop lever like the panel's original transport.loop switch (the small toggle with its LED, the control id transport.loop, Slash key), drawn with the panel's own art and behavior. Clicking it turns Loop on and off exactly like the panel's switch: the panel's lever follows on the same frame, the player gets it, and the song is marked modified. Each display keeps a small label like the panel's (Start, Length) only if the panel has one.
<!-- SECTION:NOTES:END -->
