---
id: TASK-283
title: 'ORB-ClassComp: a KEY IN jack, the sidechain from any cable'
status: To Do
assignee:
  - '@agent-complex'
created_date: '2026-12-26T18:42:08Z'
updated_date: '2026-12-27T00:42:36Z'
labels:
  - engine
  - ui
milestone: m-9
dependencies:
  - TASK-252
references:
  - docs/modular_rack.md
  - docs/master_rack.md
priority: medium
type: feature
ordinal: 288000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The user, 2026-12-26: "ahora que tenemos cables de salidas independientes a lo mejor el class comp pueda tener una entrada para keys por audio y mantener las 808 y 909 por si las dudas". Before that they had asked whether MASTER IN's 808 KEY OUT and 909 KEY OUT are still needed; the answer is that they stay, and so do the 808 and 909 of the SIDECHAIN selector. Nothing is removed.

ORB-ClassComp gets a second audio input on its back, KEY IN (stereo), whose signal feeds only the detector and is never heard except with SOLO. Any output can go there: a machine's AUDIO OUT (the 303s too), 808/909 KEY OUT, a SPLITTER, another module. docs/modular_rack.md 2.3 left this out as an idea for later; update it.

Proposed by the supervisor, to show the user in pictures before the join:
- The selector gets a fourth position, IN. Plugging a cable into KEY IN selects it, pulling it goes back to the position from before; the user can still turn it by hand. IN without a cable hears nothing, so it does not compress, and the plate says so.
- A machine whose AUDIO OUT leads ONLY to KEY inputs stays in ReBirth's mix (light MASTER): the cable only listens. Today any cable takes the machine out of MIX OUT (task-275), which would make the kick that drives the pumping silent. Once its signal also reaches an ordinary audio input (through a SPLITTER, say) it leaves the mix as today.
- Inserting a module by dropping it and the automatic cabling (task-259) never use KEY IN.

It changes the .rbr (a value of classcomp.key and cables to a second input), so it comes after task-252.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 KEY IN takes one stereo cable from any output; its signal drives the detector, is delayed to stay in time with the audio input, and is heard only with SOLO (tests)
- [x] #2 MIX, 808 and 909 of the selector and both KEY OUT jacks sound bit for bit as before without a cable in KEY IN (test)
- [x] #3 A machine cabled only to KEY inputs stays in the mix, one that also reaches an audio input leaves it, and changing between both has no click (tests)
- [x] #4 A feedback loop through KEY IN is refused as through any input (test)
- [x] #5 Racks of every earlier .rbr version open unchanged, and one that uses KEY IN survives save and load (tests)
- [x] #6 Every copy of ORB-ClassComp has its own KEY IN; the audio thread allocates nothing
- [ ] #7 The user has seen pictures of the plate and the back; docs/master_rack.md, docs/modular_rack.md and docs/rack/README.md describe it, with the example of a 303 or 808 driving the mix
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. Patch (patch.rs): ORB-ClassComp gets input 1, KEY IN (`CLASSCOMP_KEY_IN`, `PortRef::is_key`). One rule, `RackPatch::only_listens(m)`: following the cables from m through modules and splitters, every end is a KEY IN. A cabled machine that only listens stays in the mix; any other cabled machine is out (as task-275, a dead end included). `RackPatch::routes` gives Mix, Tap or Direct per machine for the plan, the rack, the export, the light and the tooltip.
2. Engine (frame/direct.rs): `Route::Tap` = in the mix and also on a clean copy of its own (the tap), which fades in and out over DIRECT_FADE; the existing fade between mix and output is unchanged. The plan reads the tap for whatever only listens (a KEY IN fed through splitters reads it straight from the machine), so the key goes on while the audio crosses.
3. ORB-ClassComp (classcomp.rs, modules.rs): the IN position, a stereo key with its own filters, compensation lines for the audio and KEY IN (`A` = the later of the two).
4. Settings: `classcomp.key` keeps its three positions and `classcomp.key_in` (bool) is the fourth one, IN. So KEY's CV range is what it was (old racks bit for bit), and "the position from before" is `key` itself, also after a save. Not a CV target.
5. .rbr: stays version 4 / 5; `key_in = true` only when IN is on, and the port `classcomp.key_in`. Older apps keep the rack, drop the cable and the key, and say both.
6. Auto-route: never opens a KEY IN cable, passes over a module that only listens; moving ORB-ClassComp keeps its KEY IN cable.
7. UI: jack KEY IN on the back, IN on the selector with the text of IN without a cable, plug selects and unplug goes back, light and tooltip of the machines.
8. Tests with each piece, docs (master_rack, modular_rack, rack/README, third_party_modules), pictures.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-a10b8df6de7ed77b9 (on 263c9e8 of integ-rack)

Order of the day: no commit, amend or stash. The work is uncommitted in the worktree; HEAD is 263c9e8.

Design as built (docs/modular_rack.md 15):
- The rule is RackPatch::routes / only_feeds_keys (patch.rs), used by the plan, the rack, the export, the plate's light and its tooltip. Mix: no cable. Tap: every way of the machine's signal through modules and splitters ends at a KEY IN; it stays in the mix and a clean copy goes to the key. Direct: any other cable, a dead end included (silent, as task-275).
- machine > EQ > KEY IN stays in the mix. ACTIVE off or KEY turned by hand to MIX, 808 or 909 does not change it: cables only. A third-party module's inputs are all audio, because its manifest marks no key.
- The position IN is a new setting, classcomp.key_in, and not a fourth value of classcomp.key. Two reasons: an older app refuses the whole file on an unknown value of key, and the CV of KEY would step over four positions instead of three, which changes old racks. key keeps the position from before, also through save and load. IN has no CV.
- Older apps: the .rbr stays version 4 or 5; the port classcomp.key_in and key_in = true are written only when used.
- Rejected: key = "in" (above); running the plan with two signals; fading the tap of shared EQ chains.

Known limits, documented in 15.3 and 15.6:
- Where a machine reaches the KEY IN and an audio input through a shared module that is no splitter (machine > EQ > SPLITTER), moving between Tap and Direct leaves a gap in the key of up to one call and a fade, about 33 ms. Paths through splitters only have none. The audio itself has no click.
- machine > SPLITTER > KEY IN opened in an older app: it keeps the first cable, so the machine is silent there. The status bar names the dropped cable.

Failed on the way:
- no_alloc's check for locks is textual and hit the word FnOnce in patch.rs; now FnMut, the check is as strict as before.
- My tests: one compared unused slots of the patch, one asked for 0.1 dB absolute after three releases (0.5 dB of more than 6), one took the module's own ACTIVE switch for the sidechain's light.

Memory: Player::new 7 837 012 B, 4 637 012 B without the event pools (was 3 550 988 B): 1 MiB of compensation lines, the rest the taps' buffers. All reserved at creation.
Cost (release, machines.rs cost): 75.5 us a call of 1024 with no machine cabled, 106.6 us with four.

Decision for the user, built as recommended: IN is hand-made only (no CV), and a machine that only feeds third-party inputs leaves the mix until a manifest can mark an input as a key.

docs/rack/compressors.webp: only the ORB-ClassComp half is new (from the app at zoom 1), the ORB-VCA200 half is the old picture.

Evidence per criterion:
1. crates/orb-engine/tests/key_in.rs (detector, SOLO, arrival on every path, copies); LatencyFull through KEY IN in master_rack/ext/tests.rs.
2. orb compare: 164 of 164 equal; equivalence.rs (default patch against the frozen chain, bit for bit); key_in.rs a_cable_that_is_not_selected_changes_nothing.
3. routing_tests.rs (rule table); machines.rs a_machine_between_the_mix_the_key_in_and_an_audio_input_does_not_click, a_splitter_from_the_key_in_to_the_audio_does_not_click_nor_change_the_level, a_tap_changes_no_sample_of_the_mix_and_is_the_clean_output; the light's tooltip in machine_test.rs.
4. routing_tests.rs (Cycle through KEY IN).
5. rack_file.rs the_key_in_goes_around_and_is_written_only_when_used, and the old_rbr tests. An actual build of 263c9e8 read the new files: opened with every module and setting, KEY on its stored position, "1 audio cable dropped, 1 unknown key ignored"; the same file with key = "in" was refused whole.
6. key_in.rs the_copies_listen_to_their_own_cables; no_alloc (debug and release) plugs, moves and pulls the KEY IN cable.
7. Open: the supervisor shows the pictures. The docs are written.

Runs: debug orb-engine 450, orb-player 44, orb-cli 229, orb-ui 575 pass, 0 fail (14 ignored by their own marks). After that run two clippy fixes touched tests only; those tests were run again and pass. Release: corpus_golden 4, machines 13, key_in 6, no_alloc 4 pass. clippy and nightly fmt clean.
Not run: the 11 mod songs of the corpus and the other tests gated on ORB_CD_ISO, which is not set here.

Review round 1 (send back, one defect; still uncommitted):

Defect: a module dropped under a SPLITTER with OUT A in a KEY IN and OUT B in a module that is not the one below got no input, was cabled to the module below, and nothing was said. Now (patch.rs, docs/modular_rack.md 15.5):
- Insert and move: a cable that only listens (into a KEY IN, or into modules that only feed one) is never opened. If it has the main output of the module above, the module takes another free output with that sound (free_output), also the other output of a splitter further on. Without one it gets no cable, the neighbors are untouched, and the status bar says so (Routed::no_output).
- Removing or moving that splitter: before, its source healed into the KEY IN and the audio on OUT B was cut, which silenced the rack. Now the audio is healed and the KEY IN loses its cable (healed).
- Removing a mixer of machines: the mix takes its place also past a splitter whose other output only listens (mix_end); before, the first machine did and the others were lost.
- The UI says every input that a move or a removal leaves without its cable, and a machine that is no longer heard (MasterRack::say_lost). This also speaks for racks without KEY IN, such as a removed splitter's OUT B.
Left as it is: with the mix cabled only to a KEY IN and no free output, removing a mixer silences the machines of its other inputs. The mix has no way out there; it is said.
Tests: the_auto_route_goes_around_the_key_cables, the_auto_route_says_every_cable_that_is_missing (60 random racks, every place and every module), a_removed_mixer_gives_its_place_to_the_mix_past_a_key_cable, the_notices_say_what_the_key_cables_leave_unconnected.

Cost, 263c9e8 against this work, release, us per call of 1024 frames (23 220 us of audio), three alternating runs within 1 us:
- default rack: 277.8 before, 290.8 now (+13.0)
- with ORB-ClassComp on, KEY MIX: 314.1 before, 339.2 now (+25.1)
- with ORB-ClassComp on, KEY 909: 328.6 before, 336.1 now (+7.5)
- engine and mixer rack, no machine cabled: 74.7 before, 75.7 now (+1.0)
- the same, four machines cabled: 95.6 before, 108.0 now (+12.4)
The largest increase, 25 us, is 0.11 % of the call. This replaces the 75.5 and 106.6 us above. Not measured apart: how much of it is the lines, which take every sample also with ORB-ClassComp off.

The 1 MiB stays reserved at creation. Taking it only with a KEY IN cable is not simple with RackUpdate: RackUpdate::new sees only the settings and is made for every knob movement, so it does not know whether the running rack already has the lines and would allocate 256 KiB per copy each time, or need an owner in the UI as the third-party instances have. The rack would also have to keep the lines while the plan before runs out in the duck, and a line that comes with the cable has no past samples, so the audio would drop out for the delay.

Runs: debug orb-engine 453, orb-player 44, orb-cli 229, orb-ui 576 pass, 0 fail; release corpus_golden 4, machines 13, key_in 6, no_alloc 4 pass; corpus 164 of 164 equal (without the 11 mod songs); clippy --workspace --all-targets and nightly fmt clean.
Status back to To Do: criterion 7 waits for the user.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
ORB-ClassComp has a stereo KEY IN jack: a cable from any output drives the detector, in time with the audio, and is heard only with SOLO. SIDECHAIN has a fourth position, IN; plugging selects it, pulling goes back, and IN without a cable says NO CABLE and does not compress. MIX, 808, 909 and both KEY OUTs sound as they did.

A machine whose signal reaches only KEY INs stays in the mix (RackPatch::routes, one rule for engine, export, light and tooltip) and crosses to an audio input without a click. The automatic cabling goes around key cables, and what it cannot connect or leaves without a cable is said in the status bar.

The .rbr version does not change. An app of before opens the rack, drops the cable, puts KEY on its stored position and says so.

Corpus 164 of 164 equal (the 11 mod songs were not run: no CD image). Tests: orb-engine 453, orb-player 44, orb-cli 229, orb-ui 576 pass; clippy and fmt clean. Default rack +13 us per call of 1024 frames; +1 MiB per player, reserved at creation.

Branch worktree-agent-a10b8df6de7ed77b9, uncommitted on 263c9e8 by the user's order. Open: criterion 7, the user seeing the pictures.
<!-- SECTION:FINAL_SUMMARY:END -->
