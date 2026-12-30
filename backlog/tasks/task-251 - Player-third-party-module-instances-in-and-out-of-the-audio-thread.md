---
id: TASK-251
title: 'Player: third-party module instances in and out of the audio thread'
status: Done
assignee:
  - '@agent-complex'
created_date: '2026-12-22T00:52:39Z'
updated_date: '2026-12-30T21:28:26Z'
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
- [x] #1 no_alloc covers a real WebAssembly module entering, playing, moving, leaving and faulting; only the faulting call allocates, at most 4 events
- [x] #2 The textual lock check of no_alloc.rs still passes
- [x] #3 Instances are made and freed off the audio thread, also when an update is replaced before its swap or the player closes
- [x] #4 tests/reserved.rs has the new limit, with the reason in the notes
- [x] #5 A module that is not ready yet passes the audio through and then comes in
- [x] #6 With the real clock, a module that returns from every call but needs many times the duration of the audio is stopped by the guard, with that reason and not for fuel, and a light module beside it goes on
- [x] #7 With the real clock, two modules that overrun only together: one is stopped, and the other plays on if it keeps up alone
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. orb-engine, only what the player needs to be exact: ExtSlot::number, given back in ExtMeter::number, so that a stop of the instance before is never shown for the one that replaces it; MasterRack::power and RackUpdate::set_power, so that an instance that arrives after a song change does not switch the rack on. No sound changes.
2. orb-modules, feature host: Source (what a load needs of a checked module, owned), Host::begin_source, and the manifest-to-engine description (spec and shape_of move here from orb-cli's rack_file, which re-exports them; ext_info is new).
3. orb-player gets the host without a Cargo feature of its own (every release builds orb and the app together, and both need it in the end). New src/modules.rs, on the UI's side: per slot what is wanted and its state; one load at a time on Host::begin's thread; a result is matched by its number, so one that ends late is freed; ready instances leave in one update when the command queue has room. Interface on Player: install_module, set_rack (as today, and it starts loads), open_rack (every module anew), restart_module, poll_modules, module_state, module_host.
4. Audio: the clock (Instant, its origin in a const thread_local: no lock, no allocation), Host::prepare_audio_thread at each engine call (idempotent, so a stream on another thread is covered), Command::RackModules keeps the POWER the rack has.
5. Closing: the stream hands the Audio back to whoever drops the stream, so no instance is freed on the audio thread.
6. crash.rs: a panic on a LOAD_THREAD writes its log and returns.
7. Tests: unit tests with a made-up loader for every order of events; no_alloc with the real host; the guard with the real clock (calls that miss the cache; two modules with a floor of real time per call, so that the test does not depend on the speed of the machine); reserved.rs; the crash hook in a child process; a measurement of make_current with 24 modules.
8. Documents, sizes with the dist profile before and after, CI's steps for orb-modules.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-ad7fa8088c5ae1272 (base 263c9e8 plus the staged, uncommitted patch of tasks 249, 276, 283 and 284; no commits by the user's order)

2026-12-30. What was made, and why.

Interface (crates/orb-player/src/modules.rs, docs/third_party_modules.md 2.2), all of it on orb_player::Player and none of it waits: install_module(id, &module); set_rack(settings), as before, which also starts the loads of what is new; open_rack(settings) for a song or a file just opened (every module anew); poll_modules() -> bool at each turn of the application's loop; module_state(slot) -> Empty, Missing, Loading, Running, Refused(Problem) or Stopped { reason, ticks, text }; restart_module(slot) -> bool; module_host() for an export's own instances.

Decisions:
- No Cargo feature in orb-player: it always turns on orb-modules' `host`. scripts/build.sh builds orb and the app in one cargo call, so their features are united anyway, and both are to run modules. task-253 has nothing to turn on.
- Every instance has a number (ExtSlot::number, ExtMeter::number in orb-engine; the engine never reads it). Without it the UI would show the stop of the instance before for the one that replaces it, and could not tell which slot a late load is for.
- A slot whose module changed or left always gets a new instance, also after an undo: the UI cannot know whether the audio thread drained the change in between.
- A ready instance goes as Command::RackModules, which keeps the POWER the rack has (MasterRack::power, RackUpdate::set_power). As Command::MasterRack it would switch the rack on again after a song change (make_current switches it off).
- One load at a time in a player. A load cannot be cancelled, so one whose module left makes the next one wait (at worst the 27 s of 2.2).
- Closing: cpal (WASAPI and ALSA) drops the callback on its audio thread, so until now an Audio, and with it every instance, was freed there. Keeper gives the Audio back when it is dropped and output::Stream keeps the other end, which is dropped after the stream.
- The clock: Instant with its origin in a const thread_local without a destructor. QueryPerformanceCounter, clock_gettime: no allocation, no lock.
- Host::prepare_audio_thread runs at each engine call, not once: another output device has another thread, and after the first time it does nothing.
- shape_of and spec moved from orb-cli's rack_file/ext.rs to orb-modules (host/describe.rs), because the player needs them; rack_file re-exports them, so its callers did not change.
- The garbage queue needed no more room: instances come back inside the box of an update, which GARBAGE_PER_COMMAND = 4 counts since task-250 (test nobody_collects: 128 instances, none lost).

For task-253: call poll_modules every turn and ask for a repaint while it is true; use open_rack when a song or a .rbr opens and set_rack for every edit; after a RESCAN call install_module for every module again. crash.rs is done here. For task-257: `orb play` needs the same loop; its binary grows by about 11.5 MB then.

Numbers (x86_64 Windows, 12 processors):
- The heavy module of the guard's test, 595,200 dependent loads that miss the cache per slice of 32 frames (603,000 of 650,000 units): 12 to 41 ms per slice, medians of 5 runs of 300 calls, [11-75], against the 0.726 ms the slice lasts. Stopped in the first call of 1024 frames, after 0.21 to 0.22 s. The light module: 0.0002 ms.
- Two modules of 0.45 ms each: one is stopped in call 35 or 36 (1.0 s), the other goes on for all 10 calls watched.
- make_current over 24 modules, the worst of 100, four runs: the reset itself 0.02 to 0.04 ms, the call after it (24 orb_reset) 0.28 to 0.51 ms; if every orb_reset clears 1.9 MB, 2.4 to 2.6 ms. A call of 1024 frames lasts 23.2 ms, so 11 % at worst.
- set_rack with the first load, the runtime made in it: 0.13 to 0.25 ms on the UI thread. Host::new alone: 0.03 ms.
- Allocator events in the callback with a WebAssembly module: 0, except 3 in the call of a trap or of fuel that runs out (0 for a negative return and for a sample that is not finite).
- tests/reserved.rs: Player::new 4,637,012 to 4,637,396 bytes beyond the four pools (the numbers in the meters). The limit of 4,800,000 that task-283 set still holds, so it is not raised; the test's comment has the new number and the reason.
- Sizes, dist profile, both in one build: OpenRB-338 25,078,784 to 36,618,240 (+11,539,456); orb 7,015,936 to 7,139,328 (+123,392). The linker leaves the host out of orb, because no command sends a rack to the player yet.

Failed hypotheses:
- The first test of two modules that overrun together failed in all 30 runs beside 24 and 48 busy loops: the system takes the 200 ms from the survivor too, and the guard is right to stop it. Each instance now writes down what it lost, and an attempt in which the survivor lost 150 ms since the call of the stop began has no verdict and is repeated, for two minutes at most. A limit of 40 attempts was not enough beside 48 loops (2 of 10 failed). Now 20 runs idle, 20 beside 24 loops and 10 beside 48 loops: 0 failures in all four tests of the file.
- That a module at a gain of 0.25 gives a quarter of the dry samples to the unit: the units after it are not linear (643 against 650), so the test compares the levels.
- The random test of the order of events put a fifth copy of one module into the rack (KindFull): a mistake of the test.

Old tests changed: none in what they check. no_alloc.rs and tests/crash.rs got new tests, reserved.rs a comment. In CI the two steps for orb-modules now run it without the host, because the workspace's steps have it with the host.

Reproduce: cargo test --release -p orb-player --test modules -- --nocapture; the times with -- --ignored --nocapture --test-threads 1.

Evidence for the criteria:
#1 crates/orb-player/tests/no_alloc.rs, webassembly_modules_come_and_go_without_an_allocation: installed from a folder, loaded, playing, moving, a second one beside it, six ways to break off, RESTART, POWER, a song change, out. 3 events in the call of a trap or of spent fuel, 0 in every other call.
#2 the_callback_crates_hold_no_lock passes, unchanged, with the new files in its scope.
#3 crates/orb-player/src/modules/tests.rs: every instance says on which thread it was freed, over an update replaced before its swap, a load whose module left, RESTART, a song change, a full queue, nobody collecting, both orders of closing, and 60 rounds of 80 random events; one load at a time in all of them. output.rs, a_dropped_callback_hands_its_audio_back. Made: on Host's own threads (tests/modules.rs).
#4 the limit was looked at with the measured number and stays (above).
#5 tests/modules.rs, a_module_that_loads_passes_the_audio_and_then_comes_in: 40 calls equal to the rack without the module sample for sample, then in.
#6 tests/modules.rs, the_guard_stops_a_module_that_is_too_slow.
#7 tests/modules.rs, the_guard_stops_one_of_two_that_overrun_together.
The crash hook: crates/orb-ui/tests/crash.rs, a_module_load_that_panics_ends_nothing: a process with the hook survives two panics of LOAD_THREAD, with a log each, and ends with 101 at the panic of another thread.

Tests on x86_64 Windows: cargo test --workspace 1471 passed, 0 failed, 20 ignored; orb-modules without the host 35 passed; orb-player again after the last edit, 61 passed; release no_alloc, ext_no_alloc, reserved, modules and corpus_golden pass (diag, app and shipped songs equal). ORB_CD_ISO was not set, so the tests that need it skipped, the mod songs too. Clippy on the workspace and nightly fmt are clean.

Not verified: Linux, macOS and ARM; a real audio device (closing a stream, another device while modules run); the app itself was not started. The guard's tests ran on this machine only.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Third-party module instances go in and out of the audio thread while a song plays. The player compiles and prepares them on a worker, one at a time, swaps them in the callback by pointer and frees them on the UI's side, also when an update is replaced, a song changes, a module leaves during its load or the player closes. The interface for the app and orb play is seven methods of Player (docs/third_party_modules.md 2.2). The rack has a real clock, so the overload guard works live; the crash hook lets the load threads pass, with a log.

orb-player always has the WebAssembly host: OpenRB-338 25,078,784 to 36,618,240 bytes, orb 7,015,936 to 7,139,328 (it grows with task-257). Resetting 24 modules costs 0.5 ms of a call of 23.2 ms, 2.6 ms at worst. A module that needs 12 to 41 ms per slice is stopped after 0.22 s.

Branch worktree-agent-ad7fa8088c5ae1272, not committed by the user's order: the work is the unstaged diff and the untracked files over 263c9e8 with the staged base patch. Tests: workspace 1471 passed, 0 failed; release no_alloc and corpus_golden pass; the guard's tests 50 of 50 runs, 30 of them on an overloaded machine. Not verified on Linux, macOS or with an audio device.
<!-- SECTION:FINAL_SUMMARY:END -->
