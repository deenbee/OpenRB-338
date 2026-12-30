---
id: TASK-284
title: Keep a copy of a song's .rbr that could not be read before saving over it
status: Done
assignee:
  - '@agent-worker'
created_date: '2026-12-26T18:57:33Z'
updated_date: '2026-12-26T23:42:36Z'
labels:
  - ui
milestone: m-9
dependencies:
  - TASK-252
references:
  - docs/master_rack.md
priority: high
type: enhancement
ordinal: 289000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The user agreed on 2026-12-26 ("Sí, agregala") to this proposal: when the app cannot read NAME.rbr (a newer version, a typo of a hand edit, too large, not UTF-8, an I/O error), the song plays with the rack in bypass, and the next save writes the app's own rack over the file, so the user's rack is lost. Before such a save the app keeps the old file as NAME.rbr.bak. Found in task-252; docs/third_party_modules.md section 5 describes the refusal of newer versions.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Saving over a .rbr that this session could not read first keeps it, byte for byte, as NAME.rbr.bak next to it; a .bak that already exists is never overwritten (a number is added) (tests)
- [x] #2 If the copy cannot be made, the .rbr is not overwritten, and the user is told what was and was not saved (test)
- [x] #3 The message on opening says that the rack could not be read and that a copy will be kept; the one on saving names the copy
- [x] #4 The same holds for Save As onto another song's name whose .rbr this app cannot read, and for every path that writes or deletes a .rbr (test for each)
- [x] #5 A .rbr that was read well, with or without warnings about ignored parts, is saved as today, with no copy; the notes say whether an ignored part is lost and recommend what to do
- [x] #6 docs/master_rack.md describes it
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. New module crates/orb-ui/src/rbr_keep.rs, the only way the window writes a .rbr (song Save / Save As, Save .rbr). The app never deletes one.
2. At write time the file that is there is read (orb_cli::rack_file::read_rack_colored); a file that exists and cannot be read, or one this session failed to read (a transient error, or fixed by hand since), is copied to NAME.rbr.bak, .bak2 ... .bak99 first (create_new, synced; a byte-identical copy is reused). No copy: the .rbr is not written. With a copy the .rbr is written through a temporary file and a rename, so a full disk leaves it.
3. Messages in menu.rs; tests with temporary folders; docs/master_rack.md. orb-cli is not changed.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-afd4f8a63dbabcc1d (base 263c9e8 of integ-rack).

Writers of a .rbr in the app: App::save_rack_beside (Save, Save As) and App::save_rack_file (Save .rbr), both now through rbr_keep::Unread::write. No path deletes a .rbr (grep of remove_file/rename in orb-ui and orb-cli). orb render only reads it.

At save: the file there is read again (at most 4 MiB, one TOML parse). Copied if it cannot be read, or if this session failed to read it and has not read or written it since. Not found: nothing to keep. A folder at the path: the write fails by itself, as before.

Ignored parts (criterion 5): a .rbr read with warnings is rewritten without a copy, and what was ignored IS lost (unknown keys, invalid or clamped values, dropped cables, modules, CV trims); missing third-party modules and their unknown controls are written back. Recommendation: keep a .bak for those too; asked in TASK-285.

Not done or not verified: the app was not launched; the unreadable-but-writable test is Windows only (share mode), there is none for a full disk or a read-only folder (the failed copy is tested by taking all 99 names; a failed create or copy takes the same path); when a .rbr that was copied is a symbolic link, the rename replaces the link with a file.

Commit message Testing line: cargo test -p orb-cli -p orb-ui, clippy, nightly fmt.

Evidence. #1: rbr_keep::tests::a_file_that_cannot_be_read_is_copied_byte_for_byte (newer version, typo, over 4 MiB, not UTF-8), a_copy_is_never_overwritten, racing_copies_take_different_names. #2: without_a_free_name_the_file_is_not_written, a_file_that_cannot_be_copied_is_not_written (I/O error, Windows), and the end of menu::rack_tests::a_rbr_that_was_not_read_is_kept_before_it_is_written_over. #3 and #4 (Save, Save As onto another song, Save .rbr; no delete path exists): the same menu test. #5: only_what_was_not_read_is_copied and the warned case of the menu test. #6: docs/master_rack.md section 2 and the version 5 paragraph.
Messages: opening, 'Master Rack preset not loaded (saving will first keep a .bak copy of it): <path>: <reason>'; saving, '... ; the old rack preset is kept as <path>.rbr.bak'; no copy, '<path>: not overwritten, a copy of it could not be made: <reason>'.
Tests: cargo test -p orb-cli -p orb-ui 807 passed, 0 failed, 8 ignored (42 suites); clippy --workspace --all-targets -D warnings clean; cargo +nightly fmt --all --check clean. By the user's order (2026-12-26) nothing is committed: the work is left uncommitted in the worktree.

After the review (supervisor): every .rbr is now written with session::write_file (temporary file, rename), read well or not (test a_failed_write_leaves_the_old_file). Symbolic link: session::write_file renames over the path for songs too, so a linked .rbr, like a linked song, is replaced by a file; left so and noted (before this change a readable .rbr followed its link). The copy comparison reads sizes, then 8 KiB chunks. The racing test now races 8 sources with different bytes for one file's copies and checks distinct names and bytes (keep takes the source and the file apart; equal bytes may share a copy). Re-run: cargo test -p orb-ui --lib -- rbr rack_tests rack_file sav 31 passed; clippy -p orb-ui --all-targets -D warnings and nightly fmt --check clean.

Supervisor, 2026-12-26: every .rbr is written through a temporary file and a rename on purpose, as the song is (review round 2 asked). Known change: if another program holds the .rbr open without sharing deletion, the save of the rack now fails with a message and the old file stays, where writing in place could have worked. Criterion 5 speaks of the copy only.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Before the app writes over a NAME.rbr it could not read, it now keeps it as NAME.rbr.bak (.bak2 to .bak99, never overwritten); without the copy the .rbr is not written and the song is still saved. Every .rbr is written through a temporary file and a rename, as songs are (a symbolic link is replaced by a file, as for songs). New crates/orb-ui/src/rbr_keep.rs covers Save, Save As and Save .rbr; orb-cli is unchanged. A .rbr read with warnings is still rewritten without a copy (ignored parts are lost): TASK-285 asks whether to keep a copy then too. Branch worktree-agent-afd4f8a63dbabcc1d on 263c9e8, uncommitted by the user's order. Tests: orb-cli and orb-ui 807 passed before the review changes; after them the orb-ui saving tests 31 passed, clippy and fmt clean.
<!-- SECTION:FINAL_SUMMARY:END -->
