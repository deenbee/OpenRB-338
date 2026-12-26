---
id: TASK-283
title: 'ORB-ClassComp: a KEY IN jack, the sidechain from any cable'
status: To Do
assignee:
  - '@agent-complex'
created_date: '2026-12-26T18:42:08Z'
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
- [ ] #1 KEY IN takes one stereo cable from any output; its signal drives the detector, is delayed to stay in time with the audio input, and is heard only with SOLO (tests)
- [ ] #2 MIX, 808 and 909 of the selector and both KEY OUT jacks sound bit for bit as before without a cable in KEY IN (test)
- [ ] #3 A machine cabled only to KEY inputs stays in the mix, one that also reaches an audio input leaves it, and changing between both has no click (tests)
- [ ] #4 A feedback loop through KEY IN is refused as through any input (test)
- [ ] #5 Racks of every earlier .rbr version open unchanged, and one that uses KEY IN survives save and load (tests)
- [ ] #6 Every copy of ORB-ClassComp has its own KEY IN; the audio thread allocates nothing
- [ ] #7 The user has seen pictures of the plate and the back; docs/master_rack.md, docs/modular_rack.md and docs/rack/README.md describe it, with the example of a 303 or 808 driving the mix
<!-- AC:END -->
