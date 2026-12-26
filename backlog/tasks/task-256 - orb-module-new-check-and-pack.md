---
id: TASK-256
title: orb module new, check and pack
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-22T00:53:10Z'
updated_date: '2026-12-26T16:20:22Z'
labels:
  - cli
  - tools
  - tests
milestone: m-10
dependencies:
  - TASK-255
references:
  - docs/third_party_modules.md
priority: medium
type: feature
ordinal: 263000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The three commands for module developers: docs/third_party_modules.md, sections 9.2 and 9.3, which list every check, its
signals and its limits.

- check uses the scan, the validator and the host of orb-modules, the same code as the app.
- The template is embedded in orb, with the license of task-245.
- pack refuses a module with errors. A warning does not stop it.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 orb module new acme.test writes a crate that builds and passes orb module check unchanged
- [ ] #2 Each check of section 9.3 has a module that fails it and one that passes
- [ ] #3 --json has the same results, and the exit codes are 0 and 1
- [ ] #4 orb module pack gives the same bytes twice, and its zip unpacked in the modules folder loads
- [ ] #5 The commands need no network once the crates are fetched, and say clearly when cargo or the wasm target is missing
- [ ] #6 orb module --help and the README describe them
- [ ] #7 The section Make your own module of docs/rack/README.md has the working commands (new, check, pack, where to install)
- [ ] #8 orb module check gives an error for a module.license that is not free and compatible with GPL-3.0-only, or without the LICENSE text, and pack packs no such module (tests)
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Section 9.3: growing the memory or a table after orb_init is a warning, not an error. ABI 3.1 allows the call, which returns -1.

2026-12-26, from task-245 (docs/third_party_modules.md 9.3, 9.4): the template is GPL-3.0-only with the GPL's text in LICENSE.
<!-- SECTION:NOTES:END -->
