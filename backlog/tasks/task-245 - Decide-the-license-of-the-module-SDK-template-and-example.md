---
id: TASK-245
title: 'Decide: the license of the module SDK, template and example'
status: Done
assignee:
  - '@pingw33n'
created_date: '2026-12-22T00:48:43Z'
updated_date: '2026-12-26T16:20:19Z'
labels:
  - decision
  - docs
milestone: m-10
dependencies:
  - TASK-218
references:
  - docs/third_party_modules.md
priority: medium
type: spike
ordinal: 252000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Developers will build modules with a kit of ours: a small library (the SDK), a template that
`orb module new` copies, and an example module. OpenRB-338 is under GPL-3.0-only. The SDK's code
ends up inside every module built with it, so its license limits the licenses modules can have.

**Options**

- **A. MIT or Apache-2.0, at the developer's choice**, for these three pieces only. This is the usual
  choice for Rust libraries. Anyone can make a module under any license, closed or paid
  included. The rest of the program stays GPL.
- **B. GPL-3.0-only, like the rest.** Modules made with the SDK would have to be GPL too. A developer
  who does not want that can still write a module without the SDK, from the document.

In both cases somebody else's module is a separate file that the user installs. This is a
description, not legal advice: whether the GPL reaches a module through the way it is loaded is a
legal question. With A you can also state in the README that you do not consider modules part of
the program.

**Recommendation: A**, with that sentence in the README, because the aim is that others make
modules. Only you can decide it, as the owner of the code. Details: docs/third_party_modules.md, section 9.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 The license is chosen, and the outcome and its date are in the final summary
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-22, the user: "licencia de kit eso puede usarse gratuito y de codigo abierto". Both options meet that. Still open: whether a module made with the kit may be closed (A, MIT OR Apache-2.0) or must be open (B, GPL).
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Decided by the user on 2026-12-26: asked whether modules made with the kit may be closed or paid, or have to be free, the user answered "No, tienen que ser libres". Option B: the SDK, its C header, the template and the example are GPL-3.0-only, so modules made with them are under the GPL, with source. docs/third_party_modules.md 9.4 has the consequences: the template's license, the license check of orb module check, what the app cannot enforce.
<!-- SECTION:FINAL_SUMMARY:END -->
