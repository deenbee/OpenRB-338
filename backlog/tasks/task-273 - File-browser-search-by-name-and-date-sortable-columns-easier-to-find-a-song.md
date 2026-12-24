---
id: TASK-273
title: 'File browser: search by name and date, sortable columns, easier to find a song'
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-24T19:26:33Z'
updated_date: '2026-12-24T19:28:44Z'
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
- [ ] #1 Typing in the search box filters by any part of the name, without case or accents, and with several words; Esc empties it before it closes the window (tests)
- [ ] #2 Search in subfolders shows results as they arrive, never blocks a frame on a folder of 5000 files, stops on a change of folder and states its limit (tests)
- [ ] #3 Name, Date modified and Size sort both ways with folders first, and the choice is kept in the settings (tests)
- [ ] #4 The date filter shows the right files at the edges of each range in local time (tests)
- [ ] #5 Recent files are listed in the open window, and one that no longer exists does no harm (tests)
- [ ] #6 Open, Save, Export and Choose mod keep what they do today: keyboard, overwrite question, mods that need a recrypt (the present tests pass)
- [ ] #7 docs/ui_spec.md section 17 describes the window; a 1x picture of Open and of Save is given to the user before the merge
- [ ] #8 The list marks the songs that have a Master Rack (.rbr) and can be filtered by it, without reading each .rbr (tests)
- [ ] #9 The selected song shows its number of rack modules, their names and POWER, or that it has no rack; modules the app does not have are named with a warning; a broken .rbr is reported and does no harm (tests)
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
The user, 2026-12-24: "tambien si la cancion dispone del rack master o es un fichero original sin uso del rackmaster, eso se va incluir en el nuevo navegador de ficheros, tambien cuantos modulos tiene del rack y si hay algun modulo que no exista dentro del kit que tiene el usuario".

- The list has a RACK column: a mark when the song has its NAME.rbr beside it, nothing when it is a plain ReBirth song. Only the file's presence is checked for the list, so it stays quick in a large folder. A filter: All, With rack, Without rack.
- The line of the selected song reads the .rbr: how many movable modules it has (MASTER IN, MASTER OUT and the meter do not count), which ones, and whether its POWER is on or in bypass. A song without one says that it has no rack.
- Modules this copy of the app does not have (a kind it does not know, from a newer version; and, once m-10 is in, a third-party module that is not in the user's modules folder) are named there with a warning, before the song is opened. A song may still be opened; the present reader drops what it does not know and says so. Share the reader's own report (task-221's CableReport; task-252 for third-party modules), do not write a second one.
- A broken .rbr is said to be so and does not stop the song from being listed or opened.
- The part on third-party modules cannot be built before task-252: if this task is done first, put that part in a follow-up.
<!-- SECTION:NOTES:END -->
