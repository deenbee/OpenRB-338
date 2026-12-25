---
id: TASK-273
title: 'File browser: search by name and date, sortable columns, easier to find a song'
status: Done
assignee:
  - '@agent-worker'
created_date: '2026-12-24T19:26:33Z'
updated_date: '2026-12-25T15:10:32Z'
labels:
  - ui
milestone: m-5
dependencies: []
references:
  - crates/orb-ui/src/browser.rs
  - crates/orb-ui/src/settings.rs
  - docs/ui_spec.md
priority: medium
type: enhancement
ordinal: 280000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The user, 2026-12-24: "dejar pendiente, mejora de gestion de archivos al abrir y guardar, una interface un poco mas completa, es decir poder buscar pistas por fecha, o nombre, mejorarla un poco que se mas facil de buscar un archivo" (a somewhat fuller window to open and save, where songs can be searched by date or name and a file is easier to find). Left pending on purpose: start it when the user says so.

Today (task-046, crates/orb-ui/src/browser.rs, drawn in the app, no native dialog): one list of names, folders first, always in alphabetical order; places and up to 8 recent folders at the left; typing a letter jumps to a name; no date, no size, no search box, no order to choose, no recent files. One component serves Open song, Save song, Export and Choose mod.

What to build:
- A search box: filters the list while typing, any part of the name, without regard to case or accents, several words in any order. Ctrl+F goes to it, Esc empties it first and closes the window only when it is empty.
- 'Include subfolders': the search also covers the folders below, with the folder shown beside each result. It must not freeze the window or the sound in a large collection: read in the background, show results as they come, stop when the folder changes, with a limit and a note when it is reached; do not follow links in circles.
- Columns Name, Date modified and Size; a click on a heading sorts by it, a second click reverses it; folders stay first. The order chosen is kept in the settings.
- A date filter: Any date, Today, Last 7 days, Last 30 days, This year.
- Recent files, not only recent folders, in the open window's left column; a file that is gone is shown as such or left out.
- For a selected song, a line with what File > Info already reads (title, tempo, mod), read only for the selection.
- The window remembers its size; the same look as now, and all of it works by keyboard as well.
- Save and Export get the columns and the order too; the search there must not write in the name field.

Offer the user a picture before the merge. Optional, ask first: favorite folders, and listening to a song before opening it.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Typing in the search box filters by any part of the name, without case or accents, and with several words; Esc empties it before it closes the window (tests)
- [x] #2 Search in subfolders shows results as they arrive, never blocks a frame on a folder of 5000 files, stops on a change of folder and states its limit (tests)
- [x] #3 Name, Date modified and Size sort both ways with folders first, and the choice is kept in the settings (tests)
- [x] #4 The date filter shows the right files at the edges of each range in local time (tests)
- [x] #5 Recent files are listed in the open window, and one that no longer exists does no harm (tests)
- [x] #6 Open, Save, Export and Choose mod keep what they do today: keyboard, overwrite question, mods that need a recrypt (the present tests pass)
- [x] #7 docs/ui_spec.md section 17 describes the window; a 1x picture of Open and of Save is given to the user before the merge
- [x] #8 The list marks the songs that have a Master Rack (.rbr) and can be filtered by it, without reading each .rbr (tests)
- [x] #9 The selected song shows its number of rack modules, their names and POWER, or that it has no rack; modules the app does not have are named with a warning; a broken .rbr is reported and does no harm (tests)
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. crates/orb-ui/src/browser/: query.rs (accent/case folding, words, date ranges by local calendar day, sort, filters; pure), scan.rs (folder listing shared by the list and a cancellable search thread; no links to folders followed; NAME.rbr by the names of the folder, the app's rule in rack_file::beside), facts.rs (selected song and its .rbr read on one thread that keeps only the latest request), view.rs (filter row, sidebar with recent files, table with headings, facts lines, resize grip). browser.rs keeps modes, navigation, keys.
2. rack_file: beside() (used by menu.rs too); RackRead::unknown_modules (names, nothing read differently).
3. settings: browser_sort, browser_sort_desc, browser_width, browser_height, recent_files; noted by the app after a song is opened or saved.
4. Local time needs a crate: chrono (MIT/Apache-2.0), default features off, clock only; the time crate in the lock refuses the local offset in a multithreaded Unix process.
5. Tests, docs/ui_spec.md 17, README, follow-up task for third-party modules (task-252, m-10), pictures.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
The user, 2026-12-24: "tambien si la cancion dispone del rack master o es un fichero original sin uso del rackmaster, eso se va incluir en el nuevo navegador de ficheros, tambien cuantos modulos tiene del rack y si hay algun modulo que no exista dentro del kit que tiene el usuario".

- The list has a RACK column: a mark when the song has its NAME.rbr beside it, nothing when it is a plain ReBirth song. Only the file's presence is checked for the list, so it stays quick in a large folder. A filter: All, With rack, Without rack.
- The line of the selected song reads the .rbr: how many movable modules it has (MASTER IN, MASTER OUT and the meter do not count), which ones, and whether its POWER is on or in bypass. A song without one says that it has no rack.
- Modules this copy of the app does not have (a kind it does not know, from a newer version; and, once m-10 is in, a third-party module that is not in the user's modules folder) are named there with a warning, before the song is opened. A song may still be opened; the present reader drops what it does not know and says so. Share the reader's own report (task-221's CableReport; task-252 for third-party modules), do not write a second one.
- A broken .rbr is said to be so and does not stop the song from being listed or opened.
- The part on third-party modules cannot be built before task-252: if this task is done first, put that part in a follow-up.

Branch: worktree-agent-ada01fe2289e4a2a6 (base integ-rack c1a5c23).

Work notes (2026-12-24).
Code: crates/orb-ui/src/browser.rs (modes, navigation, keys) with browser/{query,scan,facts,view}.rs; tests crates/orb-ui/tests/browser_find.rs, unit tests in query.rs, facts.rs and menu.rs (recent_files_tests). Follow-up for third-party modules: task-276 (m-10, depends on task-252).
Choices not settled by the task:
- A first click on Date or Size puts newest or largest first, on Name A to Z.
- Include subfolders only in the reading modes: a writing mode writes into the folder shown, so a result from another folder would save to the wrong place.
- The date and rack filters narrow files only; folders stay. With Include subfolders on, a filter alone searches below too.
- A change of folder empties the search box; the filters stay.
- The subfolder search reads the files once per folder and the text narrows them in memory, so typing does not restart it. It stops on a change of folder, when nothing narrows, and on close. Links to folders (Windows junctions too) are not followed. Limits 10000 files, 20000 folders.
- Threads are told to stop and not joined, so a slow network folder cannot hang the window; each ends at its next file.
- Recent files are noted by the app after a song is opened or saved (also from the command line and Ctrl+S), not by the browser at the choice.
- The current folder is still listed on the UI thread, as before; it now takes one look per entry, not two.
Dependency: chrono 0.4 (MIT OR Apache-2.0), default features off, clock only, for local dates with daylight saving (brings iana-time-zone). The time crate in the lock refuses the local offset in a multithreaded Unix process.
App::new no longer reads the user's ui.toml; main passes Settings::load() to App::with_settings. Before, integration tests read the user's file, and with recent files noted on open a test run wrote temporary paths into it: that happened once during this work (ui.toml of the machine rewritten 20:46:14 with recent_files entries of temporary test songs and the browser_sort keys; not touched again). After the change the file is not written by the tests (modification time unchanged by the later runs).
Pictures (1x, made-up songs in a temporary public folder, removed after; --browse and --screenshot with a temporary uncommitted hook to select the song and type the search): browser_open.png, browser_search.png, browser_save.png in the session scratchpad shot folder.
Not verified: Linux and macOS (built and tested on Windows only); the resize grip and the combo lists by hand (headless tests only for the grip); a real network folder; a folder refused by permissions (tested with a folder deleted after it was listed).

Acceptance evidence (tests in crates/orb-ui/tests/browser_find.rs unless said otherwise):
#1 typing_in_the_search_box_filters_and_esc_empties_it_first, enter_in_the_search_box_selects_then_opens, query::words_match_without_case_or_accents_in_any_order.
#2 subfolders_are_searched_as_they_are_read_and_stop_at_the_limit (5000 files in one folder, debug build: all listed after 105 ms, longest frame 28 ms), a_change_of_folder_or_closing_stops_the_threads, links_to_folders_are_not_followed, a_folder_that_cannot_be_read_is_noted.
#3 a_click_on_a_heading_sorts_and_the_order_is_kept, query::every_column_sorts_both_ways_with_folders_first.
#4 query::date_ranges_start_at_local_midnight (one second each side of the first local midnight of every range), query::date_and_rack_filters_keep_folders, the_date_filter_narrows_files_of_every_mode.
#5 recent_files_are_listed_when_they_are_still_there, menu::recent_files_tests.
#6 tests/browser.rs unchanged, 22 pass; the_search_never_writes_the_name_or_saves; the_window_fits_the_smallest_size_and_long_names_push_no_column; the_grip_resizes_and_the_size_is_kept.
#7 docs/ui_spec.md section 17; browser_open.png, browser_search.png, browser_save.png made at 1x. Showing them to the user before the merge is left to the supervisor.
#8 songs_with_a_rack_are_marked_and_filtered.
#9 the_selected_song_says_what_its_rack_holds, walking_the_list_reads_the_song_it_stops_on, facts::a_newer_request_replaces_the_waiting_one.
cargo test -p orb-ui: 582 passed, 0 failed, 6 ignored; clippy --all-targets -D warnings and nightly fmt --check clean. orb-cli is not touched.

Review round 1 (send back), fixed: every date range ends today (a later file shows only under Any date; tested, in ui_spec 17); unknown modules are recorded by the reader where it drops the rack entry (CableReport::unknown_modules, so CableReport is no longer Copy) and unknown_modules()/RackRead::unknown_modules are gone; the facts take off only the unknown ones, so a repeated known module stays in the note (asserted); Ctrl+1/2/3 sort by name/date/size and reverse, in the key help and ui_spec (window size: mouse only, stated). Small: Today follows the date while the window is open; type-ahead ignores accents; ae, oe, ss in the fold; Ctrl+F in key help and the shortcuts test; settings test with missing and bad browser keys; the local() test helper skips missing times; task-276 points to CableReport.
Settings safety: App::new has no settings file (test). The tests that start the real program are cli_args.rs and crash.rs; crash.rs already set ORB_UI_CONFIG and HOME, cli_args.rs did not (its runs, --help and bad options, exit before the settings are read) and now sets a temporary one. cargo test -p orb-ui: 587 passed, 0 failed, 5 ignored; clippy -D warnings and nightly fmt clean.

Supervisor, 2026-12-25: review MERGE (2 rounds). Joined on integ-rack; orb-ui 587 passed, 0 failed, 5 ignored; clippy and fmt clean. The user saw the pictures on 2026-12-24. Not pushed: the user's OK is pending.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
File > Open and the other browser modes now have a search box (no case or accents, several words), a date filter, Name, Date modified and Size columns sortable by click or Ctrl+1/2/3, a search of the subfolders (reading modes) on its own thread, recent songs, a resizable window, and for songs a Rack column, a rack filter and the facts of the selected song with its rack's modules and POWER, unknown ones named. New code in crates/orb-ui/src/browser/; new dependency chrono. Third-party modules: task-276. One commit on branch worktree-agent-ada01fe2289e4a2a6 over integ-rack c1a5c23; cargo test -p orb-ui 587 passed, 0 failed, 5 ignored.
<!-- SECTION:FINAL_SUMMARY:END -->
