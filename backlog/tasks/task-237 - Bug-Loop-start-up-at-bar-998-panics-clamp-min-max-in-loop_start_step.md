---
id: TASK-237
title: 'Bug: Loop start up at bar 998 panics (clamp min > max in loop_start_step)'
status: Done
assignee:
  - '@agent-worker'
created_date: '2026-12-19T18:10:33Z'
updated_date: '2026-12-21T02:10:37Z'
labels:
  - ui
milestone: m-5
dependencies: []
references:
  - crates/orb-ui/src/model.rs
priority: low
type: bug
ordinal: 245000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Transport::loop_start_step (crates/orb-ui/src/model.rs:110) computes (len + start).clamp(start + BAR, MAX_POS). Numbering: the panel displays bar = start / 768 + 1, and MAX_POS is 998 * 768 (model.rs:12). With the loop start displayed as bar 998 (internal start 997 * 768), one up step makes start = 998 * BAR = MAX_POS, so start + BAR > MAX_POS and clamp panics (min > max). Found by task-224 while testing the limits; the panel has the same path (Panel::arrow transport.loop_start_up), and so does the tracker's arrow. Fix: keep start + BAR <= MAX_POS, checking what sub_429E5B does at the top bar (docs/ui_spec.md section 11), and add a test. ui only: no engine code is involved.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 The panel and the tracker's loop start arrows both hold the limit
- [x] #2 Up from the loop start displayed as bar 998 (internal 997 * 768) does not panic and stops at the original's limit (test in model.rs)
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. loop_start_step: end = min(len+start, MAX_POS) then max(start+BAR) (no clamp, so no panic); start may reach bar 999 (documented start clamp), the one-bar loop there ends at 767232 = the length rule's limit. Doc settles start clamp only, not the original's min>max behavior: tag [G] in ui_spec.md. 2. Tests in model.rs: step up from bar 998 and bar 999, the length arrow there, via Panel::arrow and the tracker path (both call Transport::loop_start_step, model.rs:908).
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-a28723b9dc6d35c3e

Evidence: the panel arrow (Panel::arrow, model.rs:908) and the tracker's loop arrows both call Transport::loop_start_step, so one fix covers both; the length arrow (hi = MAX_END - start >= BAR) cannot overflow. ui_spec.md section 11 gives only the start clamp 0..766464; the original's result when min>max is not documented, tagged [G]: the one-bar minimum wins (end = 767232). First test run: my panel test failed because arrow() is inert in pattern mode (song_mode must be set); fixed the test. Final: cargo test --no-fail-fast exit 0, 72 programs, 1113 passed 0 failed 11 ignored; clippy and nightly fmt clean.

Review round 1: correction: the clamp and the [G] note are in docs/ui_spec.md section 3 (Transport), lines 257-262, not section 11 (earlier notes and the commit message said 11). Follow-up task-242 traces sub_429E5B's end clamp (start-arrow cap 766464 vs length-arrow cap 767232). Rebased onto main 2a5fb3c.

Merged by @supervisor on 2026-12-21 after review (MERGE, round 2). Supervisor checks on 1ae4231 (rebased on ba05542): cargo test --no-fail-fast exit 0, 80 programs, 1120 passed, 0 failed, 11 ignored; clippy -D warnings clean; nightly fmt clean. No engine change.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
loop_start_step no longer uses clamp for the end: (len+start).min(MAX_POS).max(start+BAR). Up from bar 998 reaches bar 999 and stops; end = 767232 (one bar, the length rule's limit). Documented as [G] in docs/ui_spec.md section 3 (Transport, lines 257-262). Tests: model.rs loop_start_up_at_the_top_bars_does_not_panic and the_panel_loop_start_arrow_holds_the_top_bar. cargo test 1113 pass, clippy and fmt clean. Follow-up: task-242.
<!-- SECTION:FINAL_SUMMARY:END -->
