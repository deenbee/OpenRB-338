---
id: TASK-280
title: 'orb-ui tests: the look set by one test must not change under another'
status: Done
assignee:
  - '@agent-complex'
created_date: '2026-12-25T23:50:32Z'
updated_date: '2026-12-26T01:19:06Z'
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
- [x] #1 No orb-ui test can change the look under another; how that is ensured is written where a new test would meet it
- [x] #2 The tests that failed now pass in 30 runs in a row of the affected ones, with a run before the fix shown failing
- [x] #3 The full orb-ui run takes no notable time more than before
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. Measure the base: the full orb-ui run (debug) and 30 runs of wood_tests + menu + machine tests.
2. art.rs: the look (variant, grain, desk, wood) becomes one value per thread, in every build, not only in tests: only the thread that draws reads it (the workers get the grain with their job, the other threads touch no art), the app draws on its one UI thread, and libtest gives each test its own thread. That covers the integration tests in tests/ too, which cfg(test) or a guard in the crate does not.
3. LookGuard loses its lock and only puts the look back, all four values, for runs on one thread (--test-threads=1). The guard in the machine tests' harness goes away.
4. A test that another thread's look changes nothing here; the 30 runs and the full run again.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: task-280 (on integ-rack, 2114ac2).

Every reader of the look (variant, grain, desk, wood) runs on the thread that draws: app.rs, backdrop.rs, layout.rs, masterrack.rs, column.rs, wood.rs. The threads the crate starts (raster_all and the background refinement, which get the grain with each job; the browser's scan and facts; the export; the startup) read none of it. So the look is thread-local in every build; the app makes and draws its App on the one UI thread.
Before, release, wood_tests + menu tests without the machine ones: 5 of 30 runs failed, each time every_mode_has_the_chosen_wood_at_both_sides_and_follows_a_change (30 runs, 50 s). After: 0 of 30 (50 s).
Failed try: the same 30 runs of wood_tests + menu + machine in a debug build of the base never failed (1210 s): the race needs the release build's timing.
Full cargo test -p orb-ui, debug, already built: before 988 s and 885 s (601 passed), after 647 s (602 passed); the lib tests alone 627 s and 366 s. The machine was shared and its load differed, so the gain is not measured; the guards no longer make their tests wait for each other.
LookGuard stays in the tests that have it, without its lock: it puts back all four values, which matters with --test-threads=1 only. The guard added to the machine tests' harness in task-279 is removed.

Supervisor, 2026-12-25: review MERGE. Joined on integ-rack; orb-ui and orb-ui-art with 278, 279 and 280 together 614 passed, 0 failed, 5 ignored; clippy (workspace) and fmt clean; no engine, player or CLI change. Not pushed: the user's OK is pending.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
The look of the art is one value per thread, so no test changes it under another, with nothing to remember in a new test. Branch task-280, one commit on 2114ac2.
AC 1: art.rs, thread_local LOOK, whose comment says why and what code that draws on another thread must do; App::with_settings points to it; the_look_is_the_threads_own tests it. It holds for the integration tests in tests/ too.
AC 2: 5 of 30 release runs failed before, 0 of 30 after.
AC 3: full debug run 885 to 988 s before, 647 s after (shared machine).
Tests: cargo test -p orb-ui (debug) 602 passed, 0 failed, 5 ignored; clippy and nightly fmt clean. The app was not launched.
<!-- SECTION:FINAL_SUMMARY:END -->
