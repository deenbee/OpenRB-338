---
id: TASK-240
title: 'RE: read the slot-8 tick-0 insert loops in the disassembly'
status: To Do
assignee:
  - '@agent-complex'
created_date: '2026-12-20T21:34:58Z'
updated_date: '2026-12-20T21:53:15Z'
labels:
  - re
  - docs
milestone: m-11
dependencies:
  - TASK-230
references:
  - docs/song_load.md
  - crates/orb-player/tests/live_messages.rs
priority: low
type: task
ordinal: 247000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Why
task-230 needed the order in which each device's slot 8 (called by the song constructor sub_10011350 at 0x10011985 with tick 0, through sub_1001F900 -> sub_10014750 at 0x1001F967) inserts its tick-0 events: it decides the order of the position-0 events in every saved song (docs/song_load.md section 11). The idalib MCP tools were not available in task-230's session. The ascending insert order is therefore [G]: it is observed at run time only. crates/orb-player/tests/live_messages.rs shows that in the two recorded rbhost sessions (--live-replies, 2026-10-27) the DLL's msg-22 replies of all nine tracks equal orb's lists byte for byte, tick-0 nodes included, and orb's init_track inserts ascending. It does not show the loops' direction as code.

task-230 also argued, from orb's engine and not from the disassembly, that the order of the events at one position is render-neutral. That argument is [G] in docs/song_load.md section 11 and docs/ai_song_format.md sections 11, 14 and 17. Its parts:
- The clock's apply loop applies the events of one tick between two blocks. The addresses 0x1001F2C6, 0x1001F032 and 0x1001FADB are taken from orb's seq.rs comments.
- Every slot 11 (set-param) stores one byte per controller and nothing audible: mixer 0x10015C00, 303 0x10026180, 808 0x10029050, 909 0x1002C6D0 (20..22 permuted), delay 0x1000FDC0, distortion 0x10010FB0, PCF 0x10016EF0, compressor 0x1000F220.
- The 'changed' flags they set are read by the panel only.
- Pattern and enable latch at the bar line in the step functions (303 0x100253A0, 808 0x10027690, 909 0x1002AAC0).
- The stop prune sub_100149F0 works per controller.

## What to do
Open a copy of ReBirth.dll.i64 through the idalib MCP tools (doc-001; never save it).
1. Read the controller loop of each slot 8: the mixer 0x100160F0 (1, 2, then 6..9 + 6c), the 303 0x10025650 (0..8), the 808 0x10029DA0 (0..28), the 909 0x1002D480 (0..29, sub_10019620 RBS order), the delay 0x10010020, the distortion 0x10010FE0, the PCF 0x10017200 and the compressor 0x1000F420. Write the loop direction and the instruction addresses of each into docs/song_load.md section 11.
2. Read each part of the render-neutral argument listed above, and write its addresses into the same section.
3. Retag what you confirm [C], also in docs/ai_song_format.md sections 11, 14 and 17.
4. If a slot-8 loop runs descending, the position-0 order of a saved song is ascending for that device. Then fix the import's finish() in crates/orb-cli/src/ai_song/import.rs and docs/ai_song_format.md section 14 in the same commit, and explain how the msg-22 comparison passed. If a slot 11 has a side effect across controllers, say whether the order of one position can change the render, and fix finish() to the original's order if it can.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Each of the nine slot-8 loops has its direction and addresses in docs/song_load.md section 11, checked in the disassembly
- [ ] #2 The import's position-0 order matches it (unchanged if ascending inserts are confirmed)
- [ ] #3 The render-neutral argument of docs/song_load.md section 11 ('The order of the events of one position') is read in the disassembly and each part tagged [C] with its addresses, or corrected
<!-- AC:END -->
