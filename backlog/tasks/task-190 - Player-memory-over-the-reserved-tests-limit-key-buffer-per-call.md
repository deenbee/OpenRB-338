---
id: TASK-190
title: Player memory over the reserved test's limit; key buffer per call
status: Done
assignee: []
created_date: '2026-12-08T01:31:31Z'
updated_date: '2026-12-08T22:56:59Z'
labels:
  - player
  - tests
dependencies: []
references:
  - crates/orb-player/tests/reserved.rs
  - crates/orb-engine/src/frame/mod.rs
  - crates/orb-engine/src/master_rack.rs
priority: medium
type: enhancement
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Why: orb-player/tests/reserved.rs::a_song_reserves_one_pool fails. It requires Player::new to reserve less than 4 pools + 1,000,000 B = 4,200,000 B.

Measured (2026-12-07, uncommitted Master Rack work: ORB-ClassComp, Orb-Rotary, 808/909 sidechain):
- before the sidechain: 4,278,212 B (already ~78 KB over; task-082 measured the rest as 700,188 B, it was ~1.07 MB)
- with the sidechain: 4,410,324 B (+132,112 B)

The sidechain cost: Engine::key_out, 2 x 16384 f32 boxes = 131,072 B (sized for MAX_FRAMES, while the player renders CALL_FRAMES = 1024); key_leftover 512 B; MasterRack::key_line 256 x 2 f64 = 4,096 B. size_of: MasterRack 22,880 B, Engine 5,272 B inline.

No audio dropout was heard in the user's live test; the memory is reserved once, the callback does not allocate. Only the limit fails.

Plan:
1. Drop Engine::key_out: a render variant writes the key into a caller buffer (the player's own 2 x 1024 f32, the export's chunk buffer); keep key_leftover. Saves ~123 KB.
2. Find the pre-existing growth (700 KB -> 1.07 MB) by measuring each piece of Player::new (Engine boxes, each rack unit, snapshot), then shrink it or raise the limit with the reason in the test.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 a_song_reserves_one_pool passes
- [x] #2 The key no longer lives in an Engine buffer of MAX_FRAMES
- [x] #3 corpus_golden stays byte-exact
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-08: the pre-existing growth was the command queue: Command::MasterRack held MasterRackSettings inline (356 B), so every one of the COMMANDS = 1024 slots was 360 B (368,640 B); each rack unit added to the settings grew it x1024. Measured with size_of in a throwaway test: Command 360, MasterRackSettings 356, Snapshot 792, Tracks 192.
Fix 1: Command::MasterRack(Box<MasterRackSettings>), the box back through Garbage::MasterRack (the callback frees nothing). Player::new 4,410,324 -> 4,082,644 B.
Fix 2: Engine::key_out removed; Engine::render_keyed(buf, n, Option<[&mut [f32]; 2]>) writes the key into caller buffers (player: key [Box<[f32; CALL_FRAMES]>; 2], 8 KB; export_into: Vecs grown to the largest chunk); Engine keeps key_leftover. 4,082,644 -> 3,959,748 B (rest 759,748 B; limit 4,200,000).
Repro: cargo test -p orb-player --test reserved -- --nocapture
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Fixed 2026-12-08. Player::new: 4,410,324 B -> 3,959,748 B (limit 4,200,000; rest 759,748 B).
1. The pre-existing growth was Command::MasterRack holding MasterRackSettings inline (360 B a slot x 1024 slots). It is boxed now and goes back through Garbage::MasterRack: -327,680 B.
2. Engine::key_out (2 x 16384 f32) is gone: Engine::render_keyed writes the key into caller buffers (the player 2 x 1024 f32, the export Vecs per chunk); Engine keeps key_leftover: -122,896 B.
Tests: cargo test --release --workspace (only orb-ui crash fails in release, a backtrace frame inlined away, unrelated; passes in debug as CI runs it); cargo test -p orb-player (reserved, no_alloc pass); corpus_golden 4 pass; clippy -D warnings, nightly fmt clean.
<!-- SECTION:FINAL_SUMMARY:END -->
