---
id: TASK-198
title: 'Tracker: the song position display is off in pattern mode'
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-11T01:59:37Z'
labels:
  - ui
milestone: m-5
dependencies: []
references:
  - crates/orb-ui/src/tracker.rs
priority: low
type: bug
ordinal: 212000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why

The user reported (2026-12-10) that the tracker's song position display stays lit in pattern mode. In pattern mode there is no song position to show, so that display should be off (dark), and light again in song mode.

## Context

- The position strip of the tracker is in crates/orb-ui/src/tracker.rs (`position_strip`, the `Readout` struct, `lcd_box_pair` with the position bar.beat.sixteenth.tick and the time, and the `SONG POS` box with its `song_pos` closure). The transport's mode is `crate::model::Transport::song_mode`.
- The displays already draw unlit segments: `lcd_line(ui, at, s, dim)` uses `LCD_UNLIT` when `dim` is true, and `lcd_box` takes `(text, dim)` per line. "Off" means the face with only unlit segments (as an LCD that is switched off), not a hidden box, so the strip does not change its layout.
- The TB-303 piano roll and the drum editor already show their `Song position:` only in song mode (crates/orb-ui/src/tb303_editor.rs:669, drum_editor.rs:213); the tracker should follow the same rule.

## Scope

- In pattern mode, the tracker's song position display (the position and the time readouts, and the SONG POS box) is drawn off. TEMPO and the other readouts stay as they are.
- Switching between song and pattern mode, playing or stopped, updates it at once.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 In pattern mode the tracker's song position and time displays and the SONG POS box show only unlit segments; in song mode they show the position as before (a headless test of both modes)
- [ ] #2 Switching mode while playing or stopped updates the displays on the next frame, and the strip's layout does not move
- [ ] #3 TEMPO and the other readouts are unchanged in both modes
<!-- AC:END -->
