---
id: TASK-198
title: 'Tracker: the song position display is off in pattern mode'
status: Done
assignee:
  - '@agent-worker'
created_date: '2026-12-11T01:59:37Z'
updated_date: '2026-12-12T00:31:12Z'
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
- [x] #1 In pattern mode the tracker's song position and time displays and the SONG POS box show only unlit segments; in song mode they show the position as before (a headless test of both modes)
- [x] #2 Switching mode while playing or stopped updates the displays on the next frame, and the strip's layout does not move
- [x] #3 TEMPO and the other readouts are unchanged in both modes
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. Readout gets song_mode; Readout::shown() gives position/time text and a dim flag: pattern mode = digits blanked (separators kept) and dim, so only unlit segments are drawn, same widths so the layout does not move. 2. position_strip passes a lit flag to the SONG POS closure; App::transport_bar_control_lit draws blank digit frames when off (transport_bar_control stays for the other callers). 3. Headless egui test runs position_strip in both modes and a mode switch, counting LCD_LIT/LCD_UNLIT dots in the painted shapes and comparing the strip's rect; TEMPO text unchanged. 4. cargo test, clippy, fmt, corpus_golden.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-a4b05b3cada4eab6b

Worktree was behind main; fast-forwarded to 803e43d first. Changes: tracker.rs Readout.song_mode + Readout::shown() (pattern mode: digits blanked, separators kept, dim=true, same widths); lcd_box_pair takes dim; position_strip's song_pos closure gets a lit flag; app.rs transport_bar_control_lit draws blank digit frames (transport_bar_control unchanged for other callers). Test the_song_position_displays_are_off_in_pattern_mode: headless egui run_ui of position_strip, song mode = 9 LCD_LIT dots / 0 unlit, pattern = 0 / 9, same strip rect, switch back updates next frame, TEMPO text equal. Runs: cargo test 433 pass 0 fail, clippy -D warnings clean, nightly fmt --check clean.

corpus_golden: 4 pass (release); no engine change.

Review round 1 (send back; rebased onto main 7a651ec). 1) New test the_song_position_displays_draw_off_in_pattern_mode_and_follow_the_switch builds an App and paints position_strip with the real transport_bar_control_lit, collecting the painted image parts (texture, tint, rect) and dots; 2) TEMPO (3 cells), loop (7) and arrow images are compared painted-vs-painted between modes (the tautological tempo() assert is dropped); 3) digit cells counted by texture: pattern mode = all 3+7+8 cells are seg_blank (the part's unlit face, art parts.rs digits(): unlit segments #4a0f0c) and 0 lit / 9 unlit dots, song mode has digit cells and 9 lit dots; 4) both stopped and playing, switch to pattern and back on the next frame, strip rect and cells identical; 6) seg_blank is already the unlit face, and the tracker drew it at tint 0.35 while SONG POS drew it at full tint: lcd_line now draws blanks at full tint (dim only changes the dots), the test asserts the same tint for SONG POS, position and time. 5) Runs from the repo root, each separate: cargo test = 870 pass, 0 fail (sum of all test results); cargo clippy --all-targets -- -D warnings clean; cargo +nightly fmt --all --check clean; cargo test --release -p orb-engine --test corpus_golden 4 pass.
<!-- SECTION:NOTES:END -->

## Comments

<!-- COMMENTS:BEGIN -->
author: @supervisor
created: 2026-12-12T00:31:12Z

---

Merged by @supervisor on 2026-12-11 after review round 1 (send back: weak test evidence, unrecorded test scope, uneven off tint; all fixed) and the reviewer's merge verdict on 43e3cf1. Rebased on main b657fce (backlog-only commits). Supervisor run: cargo test 870 passed, 0 failed; corpus_golden 4 passed; clippy and nightly fmt clean.

---
<!-- COMMENTS:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
In pattern mode the tracker's position and time displays and the SONG POS digits are drawn off (blank cells at full tint, unlit dots; boxes and arrows stay, layout unchanged); song mode as before; TEMPO and loop unchanged; a switch shows on the next frame, stopped or playing (headless test through the app). Tests: cargo test 870 pass 0 fail, clippy -D warnings clean, nightly fmt clean, corpus_golden 4 pass.
<!-- SECTION:FINAL_SUMMARY:END -->
