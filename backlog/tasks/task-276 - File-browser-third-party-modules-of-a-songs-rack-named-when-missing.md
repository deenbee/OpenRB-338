---
id: TASK-276
title: 'File browser: third-party modules of a song''s rack, named when missing'
status: Done
assignee:
  - '@agent-worker'
created_date: '2026-12-24T23:37:06Z'
updated_date: '2026-12-27T00:03:15Z'
labels:
  - ui
milestone: m-10
dependencies:
  - TASK-252
references:
  - crates/orb-ui/src/browser/facts.rs
  - docs/ui_spec.md
priority: medium
type: enhancement
ordinal: 281000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Follow-up of task-273, which shows the modules of the selected song's NAME.rbr (crates/orb-ui/src/browser/facts.rs) and warns of kinds the app does not have: the reader records them in CableReport::unknown_modules (crates/orb-ui/src/rack_file.rs, where it drops the rack entry). The user, 2026-12-24, wants to see before opening a song whether its rack uses a module that is not in their kit. Once task-252 (.rbr version 5, third-party modules) is done, a third-party module that is not in the user's modules folder is named there with a warning, and one that is there is listed by its name. Share the reader's own report; write no second reader. A song may still be opened.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 The facts of the selected song name a third-party module that is in the modules folder (test)
- [x] #2 A third-party module that is not in the modules folder is named with a warning (test)
- [x] #3 docs/ui_spec.md section 17 says so
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. New crates/orb-ui/src/modules.rs: the modules folder (ORB_MODULES_DIR, else modules beside the settings file; no settings file, no folder) and its scan (orb_modules::scan; a folder that is not there holds nothing). Reusable by task-253.
2. browser/facts.rs: the reader thread scans once, at the first song with a .rbr, and reads it with rack_file::read_rack_with (the reader's own report, no second reader). RackLine gets the report's missing modules with the name of each.
3. browser/view.rs: one warning line each for not installed, another version installed (which one), installed but broken; at most 3 named, then 'and N more'.
4. Tests in temporary folders, docs/ui_spec.md section 17.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch worktree-agent-a5d199bd5fc5d74b2, base 263c9e8 (integ-rack). No commit by the user's order: the work is left uncommitted in the worktree.

Work: crates/orb-ui/src/modules.rs (new: folder() and installed(), for task-253 to reuse), browser/facts.rs (reads with rack_file::read_rack_with and the reader's CableReport::missing), browser/view.rs (warnings), docs/ui_spec.md section 17.
The scan is manifest only, once per dialog, on the browser's facts thread, at the first selected song that has a .rbr; listing songs reads nothing new.
The shared reader calls Registry::get, which also checks the drawings of the modules the selected rack names (not of the rest), on that thread, as section 6.2 says for a rack asking for a module. Avoiding it would need a second reader or a change in orb-cli.
Limit until task-253: opening a song still reads every third-party module as not installed, while the browser reports what is in the folder.
Picture: drawn offscreen by a throwaway software rasterizer test, removed afterwards; it lacks the wooden sides. The app was not launched.
Not verified: the window on a real screen; macOS and Linux; a folder that exists and cannot be read (the line Warning: <error> has no test).
Not rebased onto main and not committed: the base is integ-rack 263c9e8.

Review round 1 (send back), fixed, still uncommitted.
1. The claim that an app without a settings file resolved to %APPDATA% was not confirmed: folder() passed modules_dir_from a closure that answered None for APPDATA, HOME and XDG_CONFIG_HOME, and all its lookups go through the closure. The rule is now explicit in modules.rs, with tests (an_app_without_a_settings_file_looks_nowhere, the_folder_is_the_variables_else_beside_the_settings_file), and the browser() helper of browser_find.rs pins an empty folder, so a set ORB_MODULES_DIR no longer reaches the tests.
2. A folder that cannot be read: one line 'Warning: third-party modules could not be checked: <error>', no module said missing (test with a file in the folder's place, and the view's text).
3. Ports and Latency have their own warnings; ui_spec.md section 17 corrected.
4. building.md (ORB_MODULES_DIR) and third_party_modules.md 5.1 corrected.
A panic in the scan or in a song's facts no longer ends the reader thread (SongLine::Failed, 'Reading this song failed'). In the app the crash hook of crash.rs runs before the unwind and ends the process, so the guard only counts where there is no hook.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
The browser's facts of a selected song list the installed third-party modules of its rack by name and warn, one line for each of the reader's reasons, of those not installed, in another version, broken, lacking a cabled port or with a latency that does not fit (three named, then 'and N more'). A modules folder that cannot be read is said once. Branch worktree-agent-a5d199bd5fc5d74b2, uncommitted by the user's order.
Evidence: AC1 and AC2, test the_facts_tell_which_third_party_modules_are_installed (crates/orb-ui/tests/browser_find.rs), with the tests of the warning texts in crates/orb-ui/src/browser/view.rs. AC3: docs/ui_spec.md section 17, 'Third-party modules'.
Tests after review round 1: orb-ui 581 passed, 0 failed, 5 ignored; clippy --workspace --all-targets -D warnings and cargo +nightly fmt --all --check clean. orb-cli is unchanged (228 passed before round 1).
<!-- SECTION:FINAL_SUMMARY:END -->
