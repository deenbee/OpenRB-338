---
id: TASK-280
title: 'orb-ui tests: the look set by one test must not change under another'
status: To Do
assignee:
  - '@agent-complex'
created_date: '2026-12-25T23:50:32Z'
labels:
  - ui
  - tests
milestone: m-5
dependencies: []
references:
  - crates/orb-ui/src/art.rs
  - crates/orb-ui/src/browser/wood_tests.rs
priority: low
type: bug
ordinal: 285000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The chosen wood, desk and grain (crates/orb-ui/src/art.rs) are global to the process. Tests that make an App, or set them, without art::LookGuard change them in the middle of another test that runs at the same time: 1 of 10 runs of the wood and menu tests together failed (found in task-279, whose harness now holds the guard). The app itself has one App and is not affected.

Make it impossible or hard to forget: for example the guard taken by the test constructor of App, or the look per thread in tests, instead of a guard added by hand to each test. No change in the app's behavior.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 No orb-ui test can change the look under another; how that is ensured is written where a new test would meet it
- [ ] #2 The tests that failed now pass in 30 runs in a row of the affected ones, with a run before the fix shown failing
- [ ] #3 The full orb-ui run takes no notable time more than before
<!-- AC:END -->
