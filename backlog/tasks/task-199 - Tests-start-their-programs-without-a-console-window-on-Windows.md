---
id: TASK-199
title: Tests start their programs without a console window on Windows
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-11T23:07:00Z'
labels:
  - tests
milestone: m-5
dependencies: []
references:
  - tests/common/python.rs
  - crates/orb-cli/tests
  - crates/orb-ui/tests/cli_args.rs
priority: medium
type: chore
ordinal: 213000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why

The user reported (2026-12-11) that while `cargo test` runs on Windows, console windows flash up, take the keyboard focus and interrupt the user's typing. Agents run the whole suite several times per task (task run, review, supervisor run before a merge), often two at once, so it happens a lot. Moving the windows to another monitor would not help: they still take the focus.

## Context

- On Windows, a console program started by a process without a console gets a new console window of its own. The tests start console programs: the `orb` binary (crates/orb-cli/tests: cd_image.rs, compare.rs, info.rs, mod_pack.rs, mods.rs, recrypt.rs, render.rs, standard_mod.rs, thirdparty.rs), the UI binary with `--help` and bad options (crates/orb-ui/tests/cli_args.rs, crash.rs), and Python through `tests/common/python.rs` (`ORB_PYTHON`, `python3`, `python`, `py -3`).
- The fix is the Windows process creation flag `CREATE_NO_WINDOW` (0x0800_0000), set with `std::os::windows::process::CommandExt::creation_flags` on every `Command` a test starts. Output is still captured through pipes, so the tests keep reading stdout and stderr.
- Only test code changes. `crates/orb-ui/build.rs` and `crates/orb-ui/src/version.rs` also start commands (git at build time); check whether they open windows too and include them only if they do.
- The child processes the tested programs start themselves (e.g. `orb` running a tool) inherit no console either; check whether any of them opens a window.

## Scope

- One shared helper (e.g. a `test_command(program)` in a common test module, or one per crate's tests if sharing is awkward) that builds a `Command` with `CREATE_NO_WINDOW` on Windows and nothing on other platforms; every test spawn uses it.
- `tests/common/python.rs` uses it for Python.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Every Command a test starts (orb, the UI binary, Python) is created with CREATE_NO_WINDOW on Windows through one helper; other platforms are unchanged
- [ ] #2 A full cargo test on Windows opens no console window (checked by the agent and stated in the notes, e.g. by counting conhost.exe windows during the run)
- [ ] #3 All tests still pass with the same totals as before the change (cargo test, clippy, nightly fmt, corpus_golden)
<!-- AC:END -->
