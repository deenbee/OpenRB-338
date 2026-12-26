---
id: TASK-281
title: 'CI: clippy fails on Linux and macOS (unused mut in the tests'' command helper)'
status: To Do
assignee:
  - '@supervisor'
created_date: '2026-12-26T18:38:03Z'
updated_date: '2026-12-26T18:43:32Z'
labels:
  - tests
milestone: m-9
dependencies: []
priority: high
type: bug
ordinal: 286000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
GitHub's ci.yml has been red since 2026-12-12 at the latest: 'cargo clippy --workspace --all-targets --locked -- -D warnings' stops on ubuntu-latest, so no test has run there since. tests/common/command.rs declares 'let mut c', which only the Windows branch changes, so -D unused-mut fails on every other platform. Reproduced with clippy for x86_64-unknown-linux-gnu. The macOS job is a separate matter: GitHub reports 'The job was not acquired by Runner of type hosted', its own lack of machines.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 clippy for a Linux target accepts tests/common/command.rs in every crate that can be checked from Windows
- [ ] #2 The ubuntu-latest job of ci.yml is green, or each remaining failure has its own task
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Fix in tests/common/command.rs: the mut is allowed off Windows. clippy for x86_64-unknown-linux-gnu on rbs, rbm, orb-modules and orb-engine (all targets) was run from Windows; orb-cli, orb-player and orb-ui need a Linux C compiler and the audio headers, so only GitHub can check them. The task stays open until ci.yml has run.

Correction: from Windows only rbs (which failed before) and orb-modules could be checked, for x86_64-unknown-linux-gnu and aarch64-apple-darwin; both pass. rbm and orb-engine stop at C libraries (alsa-sys, ogg_next_sys) too.
<!-- SECTION:NOTES:END -->
