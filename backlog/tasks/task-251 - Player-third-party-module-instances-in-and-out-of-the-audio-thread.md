---
id: TASK-251
title: 'Player: third-party module instances in and out of the audio thread'
status: To Do
assignee:
  - '@agent-complex'
created_date: '2026-12-22T00:52:39Z'
updated_date: '2026-12-22T23:42:04Z'
labels:
  - player
  - tests
milestone: m-10
dependencies:
  - TASK-249
  - TASK-250
references:
  - docs/third_party_modules.md
priority: high
type: feature
ordinal: 258000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Player::set_rack (crates/orb-player/src/lib.rs) sends the settings and the plan in a box. With
third-party modules it also sends prepared instances and gets the old ones back. Read docs/third_party_modules.md, section 2.

- A worker thread prepares instances (compile, orb_init) when the rack asks for a module that is not
  ready, and on RESTART after a fault. The UI thread never waits for it.
- The garbage queue always has room for the instances of a pending update: Audio::call takes commands
  only while there is room, so keep one more place.
- Engine::tls_eager_initialize (or what the runtime needs) once on the audio thread, before any module.
- make_current resets the rack when a song changes: check the cost of resetting 24 modules there
  against the time of one callback, and record it.

The player gives the rack its clock for the overload guard of section 2.3 of the document: a function that
neither allocates nor locks. The app's Export and orb render give none.

For the test of the guard, an endless loop will not do: it runs out of fuel in its first call, which is the
module's own fault. The module must stay under the budget and return: for example a chain of loads
that miss the cache, of about 600,000 units, in each orb_process(32). It needs tens of
milliseconds on the processor of task-218 against the 0.73 ms that the audio lasts.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 no_alloc covers a real WebAssembly module entering, playing, moving, leaving and faulting; only the faulting call allocates, at most 4 events
- [ ] #2 The textual lock check of no_alloc.rs still passes
- [ ] #3 Instances are made and freed off the audio thread, also when an update is replaced before its swap or the player closes
- [ ] #4 tests/reserved.rs has the new limit, with the reason in the notes
- [ ] #5 A module that is not ready yet passes the audio through and then comes in
- [ ] #6 With the real clock, a module that returns from every call but needs many times the duration of the audio is stopped by the guard, with that reason and not for fuel, and a light module beside it goes on
- [ ] #7 With the real clock, two modules that overrun only together: one is stopped, and the other plays on if it keeps up alone
<!-- AC:END -->
