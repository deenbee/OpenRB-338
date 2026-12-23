---
id: DRAFT-003
title: 'Idea: a harmonizer module for the Master Rack, made for ReBirth''s sound'
status: Draft
assignee: []
created_date: '2026-12-23T23:09:56Z'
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
An idea of the user, 2026-12-23: "despues de tener todo el kit completo, vamos a diseñar un modulo de armonia o armonizador, pero dejalo en nota ver que diseño hacemos y podemos incluir en un entorno perfecto para el sonido de rebirth" (once the module kit is complete, design a harmony module or harmonizer; keep it as a note, to see which design to make and what to include so that it suits ReBirth's sound perfectly).

When: after the kit (task-255, task-256). It could be the first module made with the kit, which would also prove it.

To think about when designing (the supervisor's notes, nothing decided):
1. What it listens to. A harmonizer works best on one melodic line; on the whole mix it also shifts the drums. MASTER IN gives the mix and the 808 and 909 keys today, not the TB-303s. An output for each TB-303 on MASTER IN would let the harmonizer take the acid line alone. This is an engine and rack change of its own, to settle first.
2. Notes. The program knows the 303's notes from the pattern, so it need not guess the pitch from the sound; slides, accents and the tuning knob should follow. The module interface (docs/third_party_modules.md) has no notes today: either it gains them, or this is a built-in module.
3. Controls: key and scale (minor, phrygian and others usual in acid), 2 to 4 voices with interval (diatonic or fixed semitones), level, pan, detune and delay each, dry/wet, glide that follows the 303's slide.
4. Character: old hardware pitch shifters (grain, low bits) beside a clean mode.
5. CV: interval, detune and mix from ORB-LFO2000, in steps so that it stays in the scale.
6. Alternative without shifting the audio: extra 303 voices playing the harmony from the notes. Purer, but it is a synth and not an effect.
<!-- SECTION:DESCRIPTION:END -->
