---
id: TASK-265
title: 'Master Rack: MASTER IN as a low plate with a horizontal TRIM slider'
status: To Do
assignee:
  - '@agent-worker'
created_date: '2026-12-23T00:45:56Z'
updated_date: '2026-12-23T01:30:35Z'
labels:
  - ui
milestone: m-9
dependencies:
  - TASK-263
  - TASK-267
references:
  - crates/orb-ui/src/masterrack/plate.rs
  - crates/orb-ui/src/masterrack/patch.rs
  - crates/orb-ui/src/masterrack/back.rs
  - crates/orb-ui/src/masterrack.rs
  - docs/master_rack.md
  - docs/rack/README.md
priority: medium
type: enhancement
ordinal: 272000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The user, 2026-12-22: "en cuanto al diseño del modulo master in, hacerlo mas pequeño no tan alto, aprobechar el ancho para colocar el texto y lo que resta y que el alto sea mas pequeño ya que es un modulo de una sola funcion [...] podria ser un modulo con un deslizable pará aprobechar mas el ancho y usar el estilo del deslizable de bitcrush pero en horizontal" (make MASTER IN lower, use its width for the text and the rest; a horizontal slider in the style of the bitcrusher's).

Today the front (plate.rs, master_in_unit) has one TRIM knob under its title and the plate is about 130 pt high. MASTER IN is already unique and fixed above the patch's modules; that does not change.

Front: one row: the title MASTER IN, the label TRIM, a wide horizontal slider -12 to +12 dB with a 0 dB mark and the value at its right. The slider is the F38-BCSH LEVEL fader (masterrack.rs, fader) laid down: the same groove, cap and colors, the same drag, Shift, wheel and double click (reset to 0). Share the code with the vertical one if it stays simple. What the knob shows and does today must not be lost: the CV modulation mark, any context menu, and the tooltip.

Back: it decides the height today, since front and back keep the same height: 78 pt for the jacks (UPPER_MIN_SMALL) plus a CV strip for the single TRIM input (patch.rs, needed_height). Put the TRIM CV jack and its trim pot in the same row as the audio jacks, in a free place, and drop the strip on this plate only. Then the plate can be about as low as MASTER OUT and the splitter (78 pt); lower if the jacks and labels still fit.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 MASTER IN is at most 78 pt high, front and back alike, with title, slider and value in one row, at every skin and zoom; nothing overlaps (test)
- [ ] #2 The slider sets input_trim_db over the same range as the knob, with drag, Shift, wheel and double click, reaches the player, and shows CV modulation as the knob did (tests)
- [ ] #3 On the back the TRIM CV input keeps working (cable, trim, context menu) in its new place, clear of the audio jacks and the serial plate; existing .rbr files load unchanged; the other plates keep their layout (tests)
- [ ] #4 docs/master_rack.md and docs/rack/README.md describe it; 1x screenshots of front and back are given for the user
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-22: task-267 lands first (inputs left, outputs right); place the TRIM CV jack accordingly, on the left side with the inputs.
<!-- SECTION:NOTES:END -->
