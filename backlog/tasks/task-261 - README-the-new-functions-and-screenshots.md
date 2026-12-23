---
id: TASK-261
title: 'README: the new functions and screenshots'
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-23T00:20:17Z'
labels:
  - docs
milestone: m-5
dependencies: []
references:
  - README.md
  - docs/master_rack.md
  - docs/ai_song_format.md
  - assets/readme
priority: medium
type: docs
ordinal: 268000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The user, 2026-12-22: "actualizar el readme con las nuevas funciones y algunos screenshots" (update the README with the new functions and some screenshots).

README.md is behind main. At least: the Master Rack is modular now (add, move, remove and copy modules from the MODULES column, up to 4 copies and 24 modules; audio and CV cables patched by hand on the back; splitter and mixer; ORB-LFO2000; ORB-ClassComp and ORB-Rotary; the 808 and 909 key outputs; Sub Clean is a part of ORB-EQ1; skins and zoom), and its section still describes a fixed chain with an input Sub Clean. The AI song format and the File > AI Song window are missing (docs/ai_song_format.md), and so are the orb song commands (prompt, check, import, export). Compare the README with the merged tasks since commit 5d980eb and with the code, and list in the notes what was added, corrected and left out.

Screenshots: a few that show what words do not: the main panel, the Master Rack front with the MODULES column, its back with audio and CV cables, ORB-TKR, and the AI Song window. The app takes them itself (--screenshot with --rack, --rack-back, --tracker, --ai-song; crates/orb-ui/src/app.rs). They go in assets/readme as WebP, at a readable size, and small (about 300 KB each at most).

Not to describe as existing: third-party modules (m-10 is a design), the web version, MIDI and plugins, and what tasks 258, 259 and 260 add (each updates the README when it lands; task-260 takes the back's screenshot again).
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Every function named in the README exists in main: each new or changed statement is checked against the code or by running it, with the evidence in the notes
- [ ] #2 The Master Rack section describes the modular rack, and the AI song window, its format and the orb song commands have their place
- [ ] #3 At least four new or renewed screenshots, WebP, looked at, with alt text, no personal path or data in them, and shown so that the page reads well on GitHub
- [ ] #4 All links and image paths resolve; English in the style of the present text
<!-- AC:END -->
