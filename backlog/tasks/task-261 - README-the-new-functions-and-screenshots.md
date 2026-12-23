---
id: TASK-261
title: 'README: the new functions and screenshots'
status: Done
assignee:
  - '@agent-worker'
created_date: '2026-12-23T00:20:17Z'
updated_date: '2026-12-23T00:28:48Z'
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
- [x] #1 Every function named in the README exists in main: each new or changed statement is checked against the code or by running it, with the evidence in the notes
- [x] #2 The Master Rack section describes the modular rack, and the AI song window, its format and the orb song commands have their place
- [x] #3 At least four new or renewed screenshots, WebP, looked at, with alt text, no personal path or data in them, and shown so that the page reads well on GitHub
- [x] #4 All links and image paths resolve; English in the style of the present text
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. README.md Features: Master Rack bullet rewritten (modular), AI Song bullet and 'orb song' in the CLI list; panel picture inline.
2. The Master Rack section: modular rack (MODULES column, copies and limits, module list, hand cables, CV/LFO2000, sidechain keys, skins/zoom), corrected .rbr saving rule.
3. New section 'Songs written by an AI' (File > AI Song, .orb.json, orb song prompt/check/import/export), details left to docs/ai_song_format.md.
4. Screenshots with the main checkout's release build (6e7b6fa), settings redirected by ORB_UI_CONFIG, a repository song (tests/ai_song) imported to a scratch copy with a hand-written .rbr; WebP in assets/readme, screenshot.png replaced with the same new panel.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-acb1bc52c4f290033 (based on main 0fe9191).

Compared README.md with git log 5d980eb..main (5d980eb is tag v2026.1208.0218) and the code.

Added: panel picture; Master Rack modular (12 movable types, MODULES column, 4 copies / 24 modules, hand-patched audio and CV cables, ORB-LFO2000, ORB-ClassComp, ORB-Rotary, splitter, mixer, 808/909 outputs, SKIN, ZOOM); "Songs written by an AI" section and feature bullet; orb song in the CLI list; pictures of rack front, rack back, ORB-TKR, AI Song window.
Corrected: the fixed chain with an input Sub Clean (now a part of ORB-EQ1); "saving with the rack on writes SONG.rbr" (also written in bypass unless the song never used the rack, menu.rs save_rack_beside); "back of the rack shows cables in signal order" (now patched by hand).
Left out: third-party modules, web, MIDI/plugins, tasks 258-260; the screws easter egg, CABLES ANIM, master meters following the rack (ea9b77b), Escape fixes, tracker changes already in README.

Evidence: MAX_COPIES 4, MAX_MODULES 24 (master_rack/patch.rs), ModuleKind has 12 movable kinds; top bar MODULES/SKIN/FLIP RACK/ZOOM (masterrack.rs top_bar), Tab (app.rs); Remove (column.rs), Disconnect (patch.rs); routing rules docs/modular_rack.md 4; AI Song window: menu.rs "AI Song...", ai_song.rs "Copy correction for the AI", .orb.json in File > Open (menu.rs). Run with the main checkout's orb.exe (built from 6e7b6fa): song prompt, check (0 errors), import, export then import gave demo.rbs byte for byte.
The Master Rack back picture and docs/master_rack.md (Spanish) are linked as they are. docs/master_rack.md section 5 still says TEXTURE and 13 types; the code's button reads SKIN and there are 12 (not changed here).

Screenshots: main checkout's OpenRB-F38.exe --screenshot, ORB_UI_CONFIG pointing at a scratch ui.toml (rack_zoom 0.75, no recents or folders). Song: tests/ai_song/song_32_bars.orb.json imported to a scratch demo.rbs with a hand-written .rbr; AI Song with acid_loop.orb.json. cwebp; rack, tracker and AI pictures cropped to their windows. The user's %APPDATA%\OpenRB-338\ui.toml has the same SHA-256 before and after (d3cbbc89...f1267f2, only file there). Sizes: panel.webp 262,736 (1162x985), rack.webp 96,468, rack-back.webp 87,520 (719x776), tracker.webp 60,482 (1119x660), ai-song.webp 22,168 (521x397), screenshot.png 462,151 (1162x985, 256 colors; was 1,105,498). All looked at: no path, user name or third-party song (the rack shots' status bar is cropped off). The panel shows the built-in kit's picture, as the old screenshot did.
Not shown: the MODULES column open (no flag opens it, no harness renders pixels, the desktop mouse was not driven). The ZOOM in the rack pictures is 0.75x so more modules fit.
Unverified: the page as GitHub renders it (not pushed); the drag gestures were not tried by hand (read from code and docs).

Review round 1 (2026-12-22): merge with small points, applied in the same amend. New rack.webp (MASTER IN, ORB-EQ1 with six moved bands and both cuts, top of ORB-Vinyl; 861x574, 79,162 bytes) and ai-song.webp (idea matches the acid_loop answer; 624x478, 24,378 bytes); new alt text, the two rack pictures stacked (640 and 480). README: when a module cables itself (docs/modular_rack.md 4) and byte-for-byte limited to canonical files (docs/ai_song_format.md 15). docs/master_rack.md section 5: TEXTURE to SKIN (1 flat, 2 grain, 3 desk; settings.rs RackTexture::label) and 13 movable types to 12; TEXTURE mentions outside section 5 (3d, 8) left. This replaces the note above that said section 5 was not changed. For task-260: the song and the .rbr files of the pictures are in the session scratchpad, shot/readme (back.rbr for the back, copy to demo.rbr beside demo.rbs; --size 1000x800 --ppp 1 --rack-back, ui.toml with rack_zoom 0.75, crop 719x776+201+116).

Merged by @supervisor on 2026-12-22 after review (MERGE, round 1; its small points and the two new pictures applied in the amend and checked by the supervisor). No code changed, cargo not run.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
README.md updated for main: modular Master Rack, songs written by an AI (window, format, orb song), five new WebP pictures and a new screenshot.png (same path). Branch worktree-agent-acb1bc52c4f290033, one commit. Docs only; no cargo test. Orb song commands run; all links and image paths resolve. The MODULES column is not pictured (no flag opens it).
<!-- SECTION:FINAL_SUMMARY:END -->
