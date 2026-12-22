---
id: TASK-257
title: orb render and orb play with the Master Rack and its modules
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-22T00:53:16Z'
updated_date: '2026-12-22T23:45:11Z'
labels:
  - cli
  - tests
milestone: m-10
dependencies:
  - TASK-249
  - TASK-252
references:
  - docs/third_party_modules.md
priority: medium
type: feature
ordinal: 264000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The orb command does not know the Master Rack at all today: only the app's Export applies it
(crates/orb-ui/src/menu.rs, process_interleaved_*_keyed). This adds --rack FILE.rbr and
--modules-dir DIR to render and play: docs/third_party_modules.md, section 10.

- Share the app's export code instead of copying it, so that both give the same samples.
- compare checks orb against the original, which has no rack: it takes no --rack.
- The rack also works for songs without third-party modules, which is useful by itself.

orb render has no clock, so the overload guard of section 2.3 never stops a module there. orb play is live
and has the guard: a module that stops, for either reason, is one line on the terminal, and the song
goes on. A missing module stops orb play at the start unless --allow-missing-modules is given.

The app and orb render differ on purpose in one case. When a module is missing or faults during the export,
the app writes the file and tells the user, because a person can judge it; orb render fails and
writes nothing, because a script needs a clear failure. So the two are equal sample for sample when
no module is missing or faults, and also when one does and --allow-missing-modules is given.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Without --rack the output is byte for byte as before, and one line says that a .rbr beside the song was not used
- [ ] #2 corpus_golden and orb compare are unchanged
- [ ] #3 The README and --help describe the options
- [ ] #4 orb render with a missing module, or one that faults during the render, ends with exit 1, its name and no file; --allow-missing-modules goes on in both cases with a warning
- [ ] #5 orb play keeps playing when a module stops, by its own fault or by the guard, and prints one line with the reason
- [ ] #6 orb render SONG --rack FILE.rbr equals the app's Export sample for sample, with and without a third-party module, when no module is missing or faults; with --allow-missing-modules also when one does
<!-- AC:END -->
