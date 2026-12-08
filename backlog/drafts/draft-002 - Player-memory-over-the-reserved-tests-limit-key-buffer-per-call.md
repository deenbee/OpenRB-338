---
id: DRAFT-002
title: Player memory over the reserved test's limit; key buffer per call
status: Draft
assignee: []
created_date: '2026-12-08T01:31:31Z'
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
- [ ] #1 a_song_reserves_one_pool passes
- [ ] #2 The key no longer lives in an Engine buffer of MAX_FRAMES
- [ ] #3 corpus_golden stays byte-exact
<!-- AC:END -->
