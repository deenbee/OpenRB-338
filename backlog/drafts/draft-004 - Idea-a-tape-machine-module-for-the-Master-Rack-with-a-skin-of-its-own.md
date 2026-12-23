---
id: DRAFT-004
title: 'Idea: a tape machine module for the Master Rack, with a skin of its own'
status: Draft
assignee: []
created_date: '2026-12-23T23:11:56Z'
labels:
  - ui
  - engine
dependencies: []
references:
  - docs/third_party_modules.md
  - docs/modular_rack.md
priority: low
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
An idea of the user, 2026-12-23, with a picture as a reference: "dejar en nota tambien un modulo similar no igual para emulacion de cinta, con todos los detalles, el skin deberia tener un estilo propio , pero eso anotado para cuando el kit este completo" (keep in a note also a similar module, not an equal one, for tape emulation, with every detail; its skin should have a style of its own; for when the kit is complete).

When: after the kit (task-255, task-256), beside the harmonizer idea (draft-003).

What the picture shows (a tape emulation's panel in brushed light metal; it is somebody else's design, so it is described here and not kept in the repository):
- a large cream VU meter with a needle, -20 to +3 VU, the zone over 0 in red, 0 to 100 % under it, in a black bezel with its adjusting screw;
- under it a row of five or so small lights, LOW, TARGET, HIGH: whether the level into the tape is right, green at the target;
- POWER, a round amber lamp;
- TAPE DRIVE, a black knob, 0 to 10;
- at the right a window on the glowing inside of the machine, amber, with rollers and the tape path.

The user wants something similar, not equal: a drawing of our own (its own panel.svg, knobs, lamp, meter and window), with no copied art, name or layout.

To think about when designing (the supervisor's notes, nothing decided):
1. How it differs from SATURATION, whose plate says TAPE / TRANSFORMER: this one is the whole machine, not only its color.
2. Sound: drive with hysteresis, compression of the peaks, head bump in the bass, loss of highs that grows with level and at low speed, wow and flutter, hiss, crosstalk between channels.
3. Controls: tape drive, speed (7.5, 15, 30 ips), tape type, bias, wow and flutter, hiss, output, mix; perhaps a stop effect, in time with the song.
4. The level lights: a target that suits ReBirth's loudness, so that anybody finds the good point by eye.
5. The panel: a needle with real VU ballistics, the lamp follows the power, the reels or rollers turn only while the song plays (as ORB-Vinyl's record) and the inside glows with the level. The module kit draws panels from an SVG and parts: check that needles, lamps and moving windows can be made with it, or extend it (docs/third_party_modules.md 7).
6. CV: drive, wow and speed from ORB-LFO2000.
<!-- SECTION:DESCRIPTION:END -->
