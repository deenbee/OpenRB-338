---
id: TASK-246
title: 'Decide: where third-party modules live and how the column shows them'
status: Done
assignee:
  - '@pingw33n'
created_date: '2026-12-22T00:49:53Z'
updated_date: '2026-12-22T23:56:46Z'
labels:
  - decision
  - ui
milestone: m-10
dependencies:
  - TASK-218
references:
  - docs/third_party_modules.md
priority: medium
type: spike
ordinal: 253000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
How a user installs a module made by somebody else, and how they see it in the Master Rack.

**1. The folder**

- **A. A folder `modules` beside the app's settings** (on Windows
  `%APPDATA%\OpenRB-338\modules`), with a button OPEN FOLDER in the module column. It survives
  updating the app and always can be written to.
- **B. A folder `Modules` beside the program**, as `Mods` is today. Easy to find, but it is lost if
  the user replaces the whole program folder, and on a Mac it is awkward.

**2. Installing**

- **A. By hand**: unzip the module's folder there and press RESCAN.
- **B. Dropping the .zip on the window** as well. More comfortable; it is more work and one more thing
  that opens files from strangers. It can be added later.

**3. In the module column**

- **A. Under a heading THIRD PARTY**, after the built-in modules, with the author's name.
- **B. Mixed with the built-in ones**, with a small mark.

**4. Limits**: up to 4 copies of each module, and 24 modules in all with the built-in ones, as today.

**Recommendation: A in 1, 2 and 3, and the limits of 4.** The folder is safe from updates, and it is
always clear what is ours and what is not. Details: docs/third_party_modules.md, section 6.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 The folder, the way to install and the look in the column are chosen, with the date
<!-- AC:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Decided by the user on 2026-12-22. The folder: option 1A, `modules` beside the app's settings; the user's words: "hacer una carpeta para los modulos" and, asked where, "Junto a mis ajustes". Installing by hand (2A) and the limits (4 copies, 24 in all) were part of what was put to the user. The look (3A, a THIRD PARTY heading with the author's name) was told to the user as what would be done unless they said otherwise, and they did not object; it is not a choice in their own words, so ask again if it matters. docs/third_party_modules.md 6.1, 6.3.
<!-- SECTION:FINAL_SUMMARY:END -->
