---
id: TASK-242
title: 'RE: trace sub_429E5B''s loop-end clamp at the top bar'
status: To Do
assignee:
  - '@agent-complex'
created_date: '2026-12-21T01:44:22Z'
labels:
  - re
  - ui
milestone: m-5
dependencies:
  - TASK-237
references:
  - docs/ui_spec.md
  - crates/orb-ui/src/model.rs
priority: low
type: spike
ordinal: 249000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Why: task-237 stopped the loop start arrow from panicking at the top bar, but the original's behavior there was not traced. docs/ui_spec.md section 3 (Transport, lines 257-262) says the loop end is capped at 766464 when the start moves ([C], sub_429E5B) but at 767232 for the length arrow (sub_429F18). So a loop of start 1, length 999 loses bars when the start goes up, and at the top bar (start 766464) the clamp's minimum start+768 exceeds its maximum 766464. orb currently lets the one-bar minimum win (end 767232), tagged [G] (Transport::loop_start_step, crates/orb-ui/src/model.rs). Task: read the compare/branch order of sub_429E5B in the disassembly (idalib MCP, read-only, doc-001), confirm or correct both caps and the min>max result with addresses, then align loop_start_step and add a tracker-level test for the arrow at bar 998.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 The clamp order and both caps of sub_429E5B are documented in docs/ui_spec.md with addresses
- [ ] #2 model.rs loop_start_step matches it, with a test
- [ ] #3 A tracker-level test covers the loop start arrow at the top bar
<!-- AC:END -->
