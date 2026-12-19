---
id: TASK-236
title: 'Decide: an old .rbr SUB CLEAN that needs a fifth ORB-EQ1'
status: Done
assignee:
  - '@pingw33n'
created_date: '2026-12-19T00:11:43Z'
updated_date: '2026-12-19T23:41:58Z'
labels:
  - decision
  - ui
milestone: m-9
dependencies: []
references:
  - crates/orb-ui/src/rack_file/migrate.rs
  - docs/modular_rack.md
priority: low
type: spike
ordinal: 245000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Context
task-235 (decided in task-234) folds SUB CLEAN into ORB-EQ1 and removes the SUB CLEAN module. A version 3 .rbr file is migrated when it is read (crates/orb-ui/src/rack_file/migrate.rs): a SUB CLEAN whose output goes straight into an EQ folds into that EQ; any other SUB CLEAN is replaced, at its place, by a new copy of ORB-EQ1 with the EQ off (exactly transparent: an EQ that is off gives out its input bit for bit) holding the SUB CLEAN. Both keep the sound bit for bit.

The one case with no bit-exact answer: the file already has the four copies of ORB-EQ1 (MAX_COPIES = 4), and a SUB CLEAN does not feed one of them directly, so it would need a fifth EQ. Such a file can only have been made by hand or by a v3 user with four EQs and an extra SUB CLEAN somewhere else in the chain. It is rare.

## Options
A. Drop that SUB CLEAN, join its input and output cables around it, and count it in the load report (the status bar says "1 module dropped"), as the reader does for any module it cannot place. The sound changes (no infrasonic high-pass there). This is what task-235 does for now.
B. Refuse to open the file with an error naming the SUB CLEAN.
C. Fold it into the nearest EQ downstream even with other modules in between (the sound changes slightly, because the high-pass moves past those modules; not bit-exact).

## Recommendation
A: the file opens, the status bar says what was dropped, and the case is rare enough that a hard error (B) costs more than it saves; C changes the sound silently.
<!-- SECTION:DESCRIPTION:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Decided by @pingw33n on 2026-12-19. Asked what to do with the extra SUB CLEAN of an old .rbr that would need a fifth ORB-EQ1, the user first answered "dejar ese filtro en valor predeterminado deberia ser 0.0"; asked whether SUB CLEAN's default then becomes off everywhere or only in new copies, they answered "entonces dejarlo a 25hz" (SUB CLEAN's default stays on at 25 Hz in the default rack's EQ and in every newly inserted EQ copy); asked to confirm the rare case, they chose "Sí, quitarlo y avisar": option A, the extra SUB CLEAN is dropped and the load report says so. Applied by task-235.
<!-- SECTION:FINAL_SUMMARY:END -->
