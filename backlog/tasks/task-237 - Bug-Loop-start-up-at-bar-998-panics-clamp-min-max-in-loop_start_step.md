---
id: TASK-237
title: 'Bug: Loop start up at bar 998 panics (clamp min > max in loop_start_step)'
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-19T18:10:33Z'
updated_date: '2026-12-19T22:30:50Z'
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
- [ ] #1 The panel and the tracker's loop start arrows both hold the limit
- [ ] #2 Up from the loop start displayed as bar 998 (internal 997 * 768) does not panic and stops at the original's limit (test in model.rs)
<!-- AC:END -->
