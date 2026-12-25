---
id: TASK-276
title: 'File browser: third-party modules of a song''s rack, named when missing'
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-24T23:37:06Z'
updated_date: '2026-12-25T13:58:53Z'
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
- [ ] #1 The facts of the selected song name a third-party module that is in the modules folder (test)
- [ ] #2 A third-party module that is not in the modules folder is named with a warning (test)
- [ ] #3 docs/ui_spec.md section 17 says so
<!-- AC:END -->
