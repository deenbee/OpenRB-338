---
id: TASK-284
title: Keep a copy of a song's .rbr that could not be read before saving over it
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-26T18:57:33Z'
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
- [ ] #1 Saving over a .rbr that this session could not read first keeps it, byte for byte, as NAME.rbr.bak next to it; a .bak that already exists is never overwritten (a number is added) (tests)
- [ ] #2 If the copy cannot be made, the .rbr is not overwritten, and the user is told what was and was not saved (test)
- [ ] #3 The message on opening says that the rack could not be read and that a copy will be kept; the one on saving names the copy
- [ ] #4 The same holds for Save As onto another song's name whose .rbr this app cannot read, and for every path that writes or deletes a .rbr (test for each)
- [ ] #5 A .rbr that was read well, with or without warnings about ignored parts, is saved as today, with no copy; the notes say whether an ignored part is lost and recommend what to do
- [ ] #6 docs/master_rack.md describes it
<!-- AC:END -->
