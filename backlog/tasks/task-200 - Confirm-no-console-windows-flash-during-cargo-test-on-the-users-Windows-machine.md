---
id: TASK-200
title: >-
  Confirm no console windows flash during cargo test on the user's Windows
  machine
status: To Do
assignee:
  - '@pingw33n'
created_date: '2026-12-12T21:21:07Z'
updated_date: '2026-12-12T22:35:28Z'
labels:
  - tests
  - testmachine
milestone: m-5
dependencies:
  - TASK-199
references:
  - tests/common/command.rs
  - crates/orb-ui/build.rs
priority: low
type: task
ordinal: 214000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why

task-199 made every test spawn go through `test_command` (CREATE_NO_WINDOW on Windows). Whether console windows still flash up and take the focus during `cargo test` could not be confirmed on the agent machine, so the user must check on theirs.

## Evidence from task-199

- Sampler: a PowerShell script enumerating visible top-level windows (EnumWindows, new windows only) while running the orb-ui `cli_args` and `crash` test binaries. WITH the flag: 10 new visible windows of 1118x615 (8 owned by OpenRB-F38, one each by the two test exes). With the flag temporarily disabled and rebuilt: the same 10 windows, same size. The flag made no difference there.
- Their class names look like `snx:<exe>_{guid}:ConsoleWindowClass`, and `snxhk_border_mywnd_*` windows (owner conhost) appear beside them. The `snx` prefix suggests a third-party window hook (a sandbox or security product) on the agent machine that makes a window for every process; test executables started from an agent shell get one too. Hypothesis, not confirmed.
- Counting conhost.exe is no measure: CREATE_NO_WINDOW still starts an invisible conhost (78 with parent `orb` during one run; 781 new conhost pids over a full cargo test, most started by cargo itself).
- Caveat: `crates/orb-ui/build.rs` starts `git` without the flag; when cargo runs from a GUI parent with no console, that build-time spawn may flash a window. Not changed in task-199.

## To do

On the user's machine, run `cargo test` (from the usual launcher) and watch for console windows. If none: close as done. If some: find which program (sampler above, or Process Monitor on process creation) and extend the helper, or add the flag to build.rs.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 On the user's Windows machine a full cargo test opens no console window, or the remaining source is found and fixed
<!-- AC:END -->
