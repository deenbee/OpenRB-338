---
id: TASK-199
title: Tests start their programs without a console window on Windows
status: Done
assignee:
  - '@agent-worker'
created_date: '2026-12-11T23:07:00Z'
updated_date: '2026-12-12T22:33:20Z'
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
- [x] #1 Every Command a test starts (orb, the UI binary, Python) is created with CREATE_NO_WINDOW on Windows through one helper; other platforms are unchanged
- [x] #2 All tests still pass with the same totals as before the change (cargo test, clippy, nightly fmt, corpus_golden)
- [x] #3 Every spawn a test makes on Windows goes through test_command: a grep for Command::new in crates/ and tests/ (excluding target/) finds only the helper, crates/orb-ui/build.rs (build script, under cargo's console) and the #[cfg(unix)] test in crates/orb-ui/src/version.rs; whether the user's machine still flashes windows is task-200
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. tests/common/command.rs: test_command(program) returns a Command with CREATE_NO_WINDOW on Windows only.
2. python.rs builds its Commands with it; each test file that spawns orb or the UI binary uses it via a path mod.
3. build.rs and version.rs: build scripts inherit the cargo console (no window); the version.rs test is unix-only. Left alone.
4. cargo test, clippy, nightly fmt; count conhost during the run.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-a67056e8707edf36e

Change: tests/common/command.rs has test_command(program) (Command + CREATE_NO_WINDOW under cfg(windows), nothing elsewhere). python.rs uses it (and re-exports it for thirdparty.rs, which already includes python.rs; clippy duplicate_mod forbids including command.rs twice). The orb-cli tests (cd_image, compare, info, mod_pack, mods, recrypt, render, standard_mod, thirdparty) and the orb-ui tests (cli_args, crash) use it for every orb / OpenRB-338 spawn. rbm, rbs and orb-engine tests spawn only through python().
build.rs (git) and version.rs (bash, unix-only test): not changed; build scripts run under cargo's own console.
Checks: cargo test (workspace, debug): 73 suites, 883 passed, 0 failed, 9 ignored (run twice, same). cargo clippy --all-targets -- -D warnings: clean. cargo +nightly fmt --all --check: clean. No test was added or removed, so the totals are unchanged by construction; no separate pre-change run was made. corpus_golden is part of cargo test (shipped songs skipped in debug).
AC2 NOT demonstrated: on this machine a window sampler (EnumWindows, new visible top-level windows) shows the same 10 console windows (1118x615, class snx:<exe>:ConsoleWindowClass, a third-party hook on the machine) for the orb-ui cli_args+crash tests WITH the flag and with the flag temporarily disabled. Those windows also appear for test exes started from my own shell, so they come from the machine hook and not from the Command flag; conhost.exe processes are still created by CREATE_NO_WINDOW (parent orb: 78 over a run), so a conhost count is no measure. The flag is the documented Win32 fix, but this machine cannot confirm it; the user should check on their own machine. Edit-tool rule: no exception used (only cargo fmt and the backlog CLI).

Review round 1 (send back): AC #2 (no console window) reworded to what can be verified here and moved to task-200 (assigned @pingw33n). New AC #3 evidence, grep -rn "Command::new" crates tests --include=*.rs excluding target/: crates/orb-ui/build.rs:16 (git, build script under cargo's console), crates/orb-ui/src/version.rs:167 and :204 (bash, inside the #[cfg(unix)] test), tests/common/command.rs:14 (the helper). Nothing else.
corpus_golden, release: cargo test --release -p orb-engine --test corpus_golden -- --nocapture: 4 passed, 0 failed, 0 ignored (shipped_songs_out_of_the_corpus_are_mod_or_pattern_mode, app_exports_match_at_their_fitted_n, diag_songs_match_their_references, shipped_songs_match_their_references), 1.82 s. ORB_CD_ISO was not set, so the mod songs among the shipped ones may have skipped with a message. No test added or removed, no baseline run: totals unchanged by construction.
<!-- SECTION:NOTES:END -->

## Comments

<!-- COMMENTS:BEGIN -->
author: @supervisor
created: 2026-12-12T22:33:20Z

---

Merged by @supervisor on 2026-12-12 after review round 1 (send back: Done with AC #2 unchecked, corpus_golden not run in release; both fixed, window check moved to task-200) and the reviewer's merge verdict on 1301ca2. Based on main b1170b3. Supervisor run: cargo test 883 passed, 0 failed; corpus_golden (release) 4 passed; clippy and nightly fmt clean.

---
<!-- COMMENTS:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Added tests/common/command.rs (test_command: CREATE_NO_WINDOW on Windows only), used by python.rs and every orb / OpenRB-338 spawn in the orb-cli and orb-ui tests; a grep shows no other test spawn. cargo test 883 passed, 0 failed, 9 ignored (73 suites); clippy and nightly fmt clean; corpus_golden --release 4 passed. Whether the user's machine still shows console windows could not be measured here (same windows with and without the flag, a machine hook): task-200. Branch worktree-agent-a67056e8707edf36e, one commit.
<!-- SECTION:FINAL_SUMMARY:END -->
