---
id: TASK-252
title: '.rbr version 5: third-party modules, and the reader moves to orb-cli'
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-22T00:52:45Z'
labels:
  - engine
  - cli
  - ui
  - tests
milestone: m-10
dependencies:
  - TASK-248
  - TASK-250
references:
  - docs/third_party_modules.md
priority: high
type: feature
ordinal: 259000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
How a rack with third-party modules is saved. The format, with an example, is docs/third_party_modules.md, section 5; the
missing module is 5.4.

- Move crates/orb-ui/src/rack_file.rs and rack_file/migrate.rs to the library of orb-cli, which orb-ui
  already depends on (info.rs is the precedent), because `orb render` will need them. Only what
  concerns the user's folders and windows stays in orb-ui.
- The writer uses version 5 only when the rack has a third-party module. Version 4 readers would drop
  the module and lose it on the next save; they refuse a version 5 file.
- A missing module is a pass-through module with its table kept as it was read.
- The report of the reader says what is missing, which version the file wants and which is installed.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 A rack with third-party modules and its cables survives saving and opening, value by value
- [ ] #2 A rack without them is written as version 4, byte for byte as before
- [ ] #3 With the module missing, opening and saving keeps its values, unknown keys, cables and trims
- [ ] #4 Another major version is treated as missing; the same major runs, and unknown controls are kept and counted
- [ ] #5 Files of versions 1 to 4 open as before
- [ ] #6 docs/master_rack.md describes version 5
<!-- AC:END -->
