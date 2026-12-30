---
id: TASK-285
title: 'Decide: keep a .rbr copy when parts of it were ignored on reading'
status: To Do
assignee:
  - '@pingw33n'
created_date: '2026-12-26T22:51:09Z'
labels:
  - decision
  - ui
milestone: m-9
dependencies: []
references:
  - docs/master_rack.md
priority: medium
type: spike
ordinal: 290000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Context (task-284): a NAME.rbr that the app cannot read is copied to NAME.rbr.bak before a save writes over it. A NAME.rbr read WITH warnings (unknown keys, invalid or clamped values, dropped cables, modules or CV trims: orb_cli::rack_file::CableReport, the status bar note) is still rewritten without a copy, so what was ignored is lost at the next save. Only missing third-party modules and their unknown controls are written back.

Options:
A. Leave it: the status bar note on opening is the only warning.
B. Recommended: also keep NAME.rbr.bak when the report holds anything that the rewrite loses (all but missing and unknown_controls); the same code (crates/orb-ui/src/rbr_keep.rs, Unread::failed at load) does it, and an identical copy is reused.
C. Preserve unknown keys and tables through a rewrite (much more work in orb_cli::rack_file).
<!-- SECTION:DESCRIPTION:END -->
