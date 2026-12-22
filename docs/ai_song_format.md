# The AI song format (`.orb.json`), version 1

A JSON format in which an AI agent (or a person) writes a complete ReBirth song: the globals and
the song information, the two TB-303s, the TR-808 and the TR-909 with every knob and their 32
patterns, the mixer with its routing, the Delay, Distortion, PCF and Compressor, the song-mode
arrangement (which pattern each machine plays, and when it is on) and the automation of every
automatable control, with ramps. orb turns it into a normal `.rbs` song, which the original
ReBirth RB-338 2.01 opens too. It covers everything an `.rbs` holds except the Master Rack
(OpenRB-338's own equalizer rack, kept in a `.rbr` file beside the song).

This document is written for two readers: a developer who implements the import and the export
(m-11: task-228 to task-232), and an AI or a musician who writes songs. The JSON Schema
[`schema/ai_song.schema.json`](../schema/ai_song.schema.json) (JSON Schema 2020-12) is the
machine-readable form of the same rules: every field with its type, range or enum, default and
description. The default prompt (task-231) is generated from the schema and the one-line effect of
each knob given here. Two complete examples are in [`tests/ai_song/`](../tests/ai_song/), checked
against the schema by `crates/orb-cli/tests/ai_song_schema.rs`.

The choices behind the format are the user's decision task-226 (2026-12-17): JSON with a JSON
Schema; 303 steps as short strings; drum rows of one character per step; positions as
`bar.beat.16th`; ramps expanded to one event per 32nd note; pattern names `A1`..`D8`; the
extension `.orb.json`; an optional `preserve` object for a byte-for-byte round trip. The user's
decision task-238 (2026-12-20) added the 909's `X` (high hit) and `F` (high flam) and the 303's
`tie` as section 6.1 defines it.

Facts about the original come from `docs/RBS42.txt` with its errata (`docs/song_load.md`
section 10), `docs/song_load.md`, `docs/initial_investigation.md` and `docs/ui_spec.md`; the
addresses (`0x4xxxxx` the exe, `0x10xxxxxx` the DLL) are the ones those documents established
in the disassembly.

## 1. A first example

A two-machine acid loop in pattern mode. Everything left out takes the value of a new song.

```json
{
  "format": "orb-song",
  "version": 1,
  "info": { "title": "First Acid" },
  "tempo": 130,
  "tb303_1": {
    "cutoff": 40, "reso": 100, "envmod": 70, "decay": 50,
    "patterns": {
      "A1": { "steps": [
        "C2 acc", "C2", "C3 slide", "C2", "D#2", "-", "C2 acc", "G2 slide",
        "G2", "-", "C2", "C3 acc", "A#2 slide", "G2", "F2", "-" ] }
    }
  },
  "tr909": {
    "patterns": {
      "A1": { "rows": {
        "BD":  "x...x...x...x...",
        "CP":  "....x.......x...",
        "CH":  "x.x.x.x.x.x.x.x.",
        "ACC": "x...x...x...x..." } }
    }
  },
  "tb303_2": { "on": false },
  "tr808": { "on": false }
}
```

## 2. The document

A song is one JSON object. Only `format` and `version` are required; every other field is
optional, and a missing field takes the value it has in a new song of OpenRB-338 (File > New),
given in the tables below as "default". Section 13 says exactly what a missing pattern or a
missing arrangement means.

| Key | Type | Default | What it is |
|---|---|---|---|
| `$schema` | string | none | Optional, for editors; ignored. |
| `format` | `"orb-song"` | required | Identifies the format. |
| `version` | `1` | required | The format version this document follows. |
| `info` | object | empty strings | The song information (File > Info), section 5. |
| `mod` | string | `"Standard ReBirth"` | The mod (sound kit) the song uses, section 5. |
| `mode` | `"pattern"` or `"song"` | `"pattern"` | Pattern mode or song mode, section 3. |
| `tempo` | number 20..500 | 140 | Beats per minute. |
| `shuffle` | integer 0..127 | 64 | The global shuffle (swing) amount. |
| `vintage` | boolean | false | The "Vintage ReBirth Synth Sound" model. |
| `loop` | object | off, bar 1, 1 bar | The song-mode loop, section 5. |
| `tb303_1`, `tb303_2` | object | new song | The two bass synthesizers, section 6. |
| `tr808` | object | new song | The TR-808 drum machine, section 7. |
| `tr909` | object | new song | The TR-909 drum machine, section 8. |
| `mixer` | object | new song | The four channels, the master level and the routing, section 9. |
| `delay`, `dist`, `pcf`, `comp` | object | new song | The four effects, section 10. |
| `arrangement` | object | none | Song mode: which pattern each machine plays when, and when it is on, section 11. |
| `automation` | object | none | Song mode: knob and switch changes over time, with ramps, section 12. |
| `preserve` | object | none | Written by export only: the bytes the format does not model, section 15. Leave it out when writing a song. |

**Keys.** The schema allows no other key anywhere, so a typo (`"cutof"`) is caught by any JSON
Schema validator. orb's import (task-228) reports an unknown key as a warning and ignores it.

**Text.** Strings are stored in the `.rbs` as Latin-1 (ISO 8859-1, `crates/rbs` `put_z`): a
character above U+00FF is an error. A line break in `info.text` is written as `\n` in JSON and
stored as the byte 0x0D.

**The file.** The extension is `.orb.json`. UTF-8, no comments, no trailing commas.

## 3. Pattern mode and song mode

ReBirth has two ways to play, chosen by `mode` (GLOB byte 0; the transport's Pattern/Song switch,
`docs/ui_spec.md` section 11):

- **Pattern mode** (`"pattern"`): each machine loops its selected pattern (`pattern` of the
  machine) forever, with the knobs where they are put. Nothing in `arrangement` or `automation`
  plays. Use it for a loop or a groove. [C] The device data goes live only in pattern mode
  (`sub_1001FCB0` tested by every device's data handler, `docs/song_load.md` section 4); pattern
  mode applies no track event and never wraps or ends (`sub_1001EF20`,
  `docs/initial_investigation.md` section 5).
- **Song mode** (`"song"`): the song plays from bar 1 and follows the tracks: the arrangement
  switches patterns and machines on and off, the automation moves the controls. Use it for a
  whole track with an intro, changes and an end. The original's "Export Loop as Audio File"
  needs song mode and renders exactly the loop, from its start to its end, whether the loop is
  on or not (`sub_427988`, `docs/initial_investigation.md` section 3); `orb render` does the
  same and warns about pattern mode.

The static values (the knobs of each section, the machines' `on` and `pattern`) are what pattern
mode plays. In song mode they are the values at the start of the song: the import writes them as
the tracks' events at position 1.1.1 (section 14), because in song mode the original takes every
automatable value from the tracks, never from the device data (section 16, quirk 1).

## 4. Positions

The arrangement and the automation place things in time with a position string
`"bar.beat.16th"`, counted from 1 as the transport shows it, with an optional fourth field for the
32nd note:

| Field | Range | Meaning |
|---|---|---|
| bar | 1..999 | The bar (4/4: four beats). |
| beat | 1..4 | The quarter note in the bar. |
| 16th | 1..4 | The sixteenth in the beat. |
| 32nd | 1..2 | Optional: the first or second half of the sixteenth. |

Trailing fields may be left out and are then 1: `"9"` is `"9.1.1"`, `"9.3"` is `"9.3.1"`.
`"1.1.1"` is the very start of the song; `"17.1.1"` is the start of bar 17; `"4.4.4.2"` is the
last 32nd note of bar 4.

The `.rbs` stores a position as a count of 32nd notes from the start (32 per bar; errata in
`docs/song_load.md` section 10): `pos32 = (bar-1)*32 + (beat-1)*8 + (16th-1)*2 + (32nd-1)`. The
engine's tick is `pos32 * 24` (768 ticks per bar, 192 per quarter note; the exe's `tick = (abs *
0xC0) >> 3` at 0x436CF3). The last valid position is `"999.4.4.2"` (pos32 31967, tick 767208):
the DLL drops events above tick 767231 (`cmp 0BB4FFh` at 0x1001477B) and the song stops there
(`sub_1001EF20`, 0x1001F2AD; OB-3).

## 5. Globals and song information

| Key | Range | Default | What it does | `.rbs` |
|---|---|---|---|---|
| `mode` | `"pattern"`, `"song"` | `"pattern"` | Pattern mode loops the selected patterns; song mode plays the arrangement and automation (section 3). | GLOB[0] |
| `tempo` | 20..500, steps of 0.001 | 140 | Song speed in beats per minute (the transport's arrows clamp to 20..500, `sub_467EBB`); the import checks the step, the schema does not (its `multipleOf` is inexact for decimals: 200.003 failed it). | GLOB[2..5], BPM × 1000 |
| `shuffle` | 0..127 | 64 | Swing: delays the second 16th of every 8th note by up to 21 ticks, only in patterns whose `shuffle` is on; about 100 gives a triplet feel. | GLOB[14] |
| `vintage` | boolean | false | true selects the "Vintage ReBirth Synth Sound": the older TB-303 sound model and pan-dependent delay sends (`docs/song_load.md` section 3). | GLOB[482] |
| `mod` | text, up to 64 characters | `"Standard ReBirth"` | The mod (drum samples and panel) the song asks for; "Standard ReBirth" is the built-in kit. | GLOB[15], ZSTRING(65) |
| (none) | not in the format | `""` | The mod's ftp and www addresses: the format does not model them; the import writes empty strings, and only `preserve` keeps a file's (section 15). | GLOB[80] and GLOB[281], ZSTRING(201) each |
| `loop.on` | boolean | false | Song mode: repeat the loop instead of playing on to bar 999. | GLOB[1] |
| `loop.start` | bar 1..999 | 1 | First bar of the loop (and of the original's export). | GLOB[6..9], (start-1) × 768 |
| `loop.length` | bars 1..999 | 1 | Length of the loop in bars; `start + length - 1` must be 999 or less. | GLOB[10..13], end = (start-1+length) × 768 |
| `info.title` | text, up to 40 characters | `""` | Shown in the window title. | USRI[0], ZSTRING(41) |
| `info.text` | text, up to 400 bytes, a line break counting 2 | `""` | The song information text (File > Info). | USRI[41], ZSTRING(401) |
| `info.web_page` | text, up to 100 characters | `""` | A web address shown with the information. | USRI[442], ZSTRING(101) |
| `info.show_on_open` | boolean | false | Show the information when the song is opened. | USRI[543] |
| `info.copyright` | text, up to 128 characters | `""` | The copyright string of the file header; the original neither checks nor keeps it, orb's Save writes it (`docs/song_load.md` section 13). | HEAD[9], ZSTRING(129) |

The text limits are the exe's (`sub_434955` and `sub_465D8D`, `docs/song_load.md` section 13;
the original stores a line break as CR LF, so it counts twice: OB-21). The new song's globals are
the engine's: the globals constructor `sub_10018AC0` (loop end 768, shuffle 64) and the song
constructor's tempo 140000 (`docs/initial_investigation.md` section 5); orb-ui's panel follows
them (`Link::load_new`). For a song meant to be exported, set `loop.start` and `loop.length` to
the bars the song covers.

## 6. TB-303 (`tb303_1`, `tb303_2`)

Two identical bass synthesizers. The `.rbs` stores each in a "303 " chunk (1097 bytes) and a
track (track 1 and 2). The controller numbers (ctrl) are the chunk bytes and the track's
controllers (`docs/RBS42.txt`, `docs/song_load.md` section 5).

| Key | Ctrl | Range | Default | What it does |
|---|---|---|---|---|
| `on` | 0 | boolean | true | The section's on/off: off plays nothing, from the next bar line. In song mode set it with the arrangement. |
| `pattern` | 1 | `"A1"`..`"D8"` | `"A1"` | The selected pattern, which pattern mode loops and song mode starts with. In song mode change it with the arrangement. |
| `waveform` | 8 | `"saw"`, `"square"` | `"saw"` | Oscillator: saw is the bright, buzzy acid tone; square is hollower and darker. |
| `tune` | 2 | 0..127 | 64 | Transposes every note in semitones: 52..75 is no change, each 4 steps below or above moves one semitone, down to -12 (0..7) and up to +12 (124..127). |
| `cutoff` | 3 | 0..127 | 20 | Filter cutoff: low is dark and muffled, high is bright; the main knob of an acid sweep. |
| `reso` | 4 | 0..127 | 90 | Filter resonance: higher adds the squelchy, whistling peak at the cutoff. |
| `envmod` | 5 | 0..127 | 20 | How far each note's envelope opens the filter: higher gives a stronger "wow" on every note. |
| `decay` | 6 | 0..127 | 100 | How long the filter envelope of a normal note lasts: low gives short plucks, high long sweeps (accented notes use a fixed short decay). |
| `accent` | 7 | 0..127 | 64 | How much harder, louder and brighter the accented steps hit. |
| `patterns` | | object `"A1"`..`"D8"` | empty | The 32 patterns, section 6.1. |

The defaults are the TB-303 constructor's block `{1, 0, 64, 20, 90, 20, 100, 64, 0}`
(`sub_10018C20`, `docs/song_load.md` section 4.9). The tune table (`word_10033F90`, i16[32],
indexed by `tune >> 2`) and which knobs are read at note-on (tune, decay, accent) or every block
(cutoff, reso, envmod, waveform) are in `docs/initial_investigation.md` section 6.1. The waveform
byte is 0 saw, 1 square (RBS42.txt says "triangle": errata); the DLL plays any non-zero byte as
square (`docs/song_load.md` section 8).

### 6.1 TB-303 patterns

A pattern is an object; every key is optional.

| Key | Range | Default | What it is |
|---|---|---|---|
| `length` | 1..16 | as many as `steps` holds; 16 when there is no `steps` | How many steps the pattern plays before it repeats. |
| `shuffle` | boolean | false | The pattern's Shuffle button: on, its off-beat 16ths swing by the global `shuffle`. |
| `steps` | array of 1..16 step strings | 16 rests | The steps, from step 1. |

`steps` holds either exactly `length` strings, or 16 strings (the steps after `length` are
stored but not played, as the panel keeps them when you shorten a pattern). Without `length`,
the pattern is as long as `steps`.

**A step** is a short string of space-separated words:

| Step | Meaning |
|---|---|
| `"C2"`, `"F#2"`, `"C3"` | A note: one of the 13 keys of the 303's keyboard, `C2 C#2 D2 D#2 E2 F2 F#2 G2 G#2 A2 A#2 B2 C3` (`C3` is the high C key). Flats are accepted: `Db2 Eb2 Gb2 Ab2 Bb2`. |
| `"... acc"` | Accent: the step is louder and brighter (the `accent` knob sets how much). |
| `"... slide"` | Slide: the note is held into the next step and the pitch glides to it, with no new attack (the classic acid legato). |
| `"... up"`, `"... down"` | The transpose buttons: one octave up or down. `"G2 up"` sounds as G3. Both together cancel. |
| `"-"` | A rest: no new note. |
| `"tie"` | Holds the previous note through this step: the same pitch, transpose and accent as the step before, with no new attack. |

The words after the note can come in any order, each at most once: `"D#2 acc slide"`,
`"A#2 up slide"`, `"C2 down acc"`.

**Pitch names outside the keyboard** are accepted as a shortcut and converted to a key and a
transpose button: `C1`..`B1` become that key with `down` (`"G1"` = `"G2 down"`), `C#3`..`B3`
become the key with `up` (`"D#3"` = `"D#2 up"`) and `C4` becomes `"C3 up"`. Such a name cannot be
combined with `up` or `down`. Export always writes the key and the buttons.

The pitches: the key `C2` with no transpose plays 65.4 Hz (C2) at `tune` 64 (pitch index 3072 of
the 303's pitch table, `docs/initial_investigation.md` section 6.1: `((tuneTab[tune>>2] + note +
12*up - 12*down)*64 + 3072)`), so the 303 spans C1 to C4.

**Slide and tie, as the engine plays them** [C] (`docs/initial_investigation.md` section 6.4,
step function 0x100253A0, note-on 0x10023CD4, note-off 0x10023C74). Every step opens the gate at
its start and closes it half a step later, except that a step with `slide` skips its note-off, so
the gate stays open into the next step, whose note-on then neither restarts the envelope nor jumps
the pitch: the pitch glides (`pitchCur = (11*pitchCur + pitchTarget)/12` per block). A slide into
the same pitch is therefore a tie. `"tie"` is written that way: the import gives the tied step
the previous step's key, `up`, `down` and accent, and sets `slide` on the previous step. A tie can
itself carry `slide` (`"tie slide"`) to glide into the step after; a tie after a tie continues
the same note. A tie on step 1 or right after a rest is an error. Export writes the explicit
steps (`"C2 slide"`, `"C2"`), never `"tie"`.

**A rest** goes through the note-on too: it sets the pitch target from its stored note and its
accent, but opens no gate. Its note matters only when the step before it slides (the gate is still
open, so the pitch glides to the rest's note for half a step). So a rest may carry a key and
words: `"- G2 slide"`. Write `"-"` unless you mean that; `"-"` stores the key C2 with no flags,
like the panel's Clear (`sub_43CB97`, `docs/ui_spec.md` section 5).

**In the `.rbs`** each step is two bytes (`docs/RBS42.txt`, errata in `docs/song_load.md`
section 4.6): the note 0..12 (C2 = 0 .. C3 = 12) and the flags slide 0x01, accent 0x02, up 0x04,
down 0x08, rest 0x10 (bit 4 set means rest). Bits 5..7 are not used by the original and are kept
only by `preserve`.

## 7. TR-808 (`tr808`)

The "808 " chunk (6238 bytes) and track 3. Level knobs are the red knobs of the panel.

| Key | Ctrl | Range | Default | What it does |
|---|---|---|---|---|
| `on` | 0 | boolean | true | The section's on/off (as the 303's). |
| `pattern` | 1 | `"A1"`..`"D8"` | `"A1"` | The selected pattern. |
| `ac_level` | 2 | 0..127 | 40 | Strength of the ACC row: how much louder every instrument is on an accented step. |
| `bd_level` | 3 | 0..127 | 100 | Bass drum volume. |
| `bd_tone` | 4 | 0..127 | 64 | Bass drum tone: the brightness of the kick. |
| `bd_decay` | 5 | 0..127 | 64 | Bass drum length: high gives the long, booming 808 kick. |
| `sd_level` | 6 | 0..127 | 100 | Snare drum volume. |
| `sd_tone` | 7 | 0..127 | 64 | Snare tune (labeled TUNE): switches between five snare body samples across its range. |
| `sd_snappy` | 8 | 0..127 | 64 | Amount of the noisy snare wires. |
| `lt_level` | 9 | 0..127 | 100 | Low tom (or low conga) volume. |
| `lt_tuning` | 10 | 0..127 | 64 | Low tom pitch: 64 is the sample's pitch, a third of an octave down or up at the ends. |
| `lt_lc` | 11 | `"LT"`, `"LC"` | `"LC"` | What the LT row plays: the low tom or the low conga. |
| `mt_level` | 12 | 0..127 | 100 | Mid tom (or mid conga) volume. |
| `mt_tuning` | 13 | 0..127 | 64 | Mid tom pitch, as `lt_tuning`. |
| `mt_mc` | 14 | `"MT"`, `"MC"` | `"MC"` | What the MT row plays: the mid tom or the mid conga. |
| `ht_level` | 15 | 0..127 | 100 | High tom (or high conga) volume. |
| `ht_tuning` | 16 | 0..127 | 64 | High tom pitch, as `lt_tuning`. |
| `ht_hc` | 17 | `"HT"`, `"HC"` | `"HC"` | What the HT row plays: the high tom or the high conga. |
| `rs_level` | 18 | 0..127 | 100 | Rim shot (or claves) volume. |
| `rs_cl` | 19 | `"RS"`, `"CL"` | `"CL"` | What the RS row plays: the rim shot or the claves. |
| `cp_level` | 20 | 0..127 | 100 | Hand clap (or maracas) volume. |
| `cp_ma` | 21 | `"CP"`, `"MA"` | `"MA"` | What the CP row plays: the hand clap or the maracas. |
| `cb_level` | 22 | 0..127 | 100 | Cowbell volume. |
| `cy_level` | 23 | 0..127 | 100 | Cymbal volume. |
| `cy_tone` | 24 | 0..127 | 0 | Cymbal tone: the brightness of the cymbal. |
| `cy_decay` | 25 | 0..127 | 100 | Cymbal length. |
| `oh_level` | 26 | 0..127 | 100 | Open hi-hat volume. |
| `oh_decay` | 27 | 0..127 | 100 | Open hi-hat length. |
| `ch_level` | 28 | 0..127 | 100 | Closed hi-hat volume. |
| `patterns` | | object `"A1"`..`"D8"` | empty | The 32 patterns, section 8.1. |

**In a new song the five switches play the congas, the claves and the maracas.** The 808
constructor's block
`{1, 0, 40, 100, 64, 64, 100, 64, 64, 100, 64, 0, 100, 64, 0, 100, 64, 0, 100, 0, 100, 0, 100,
100, 0, 100, 100, 100, 100}` (`sub_10018FB0`, `docs/song_load.md` section 4.9) has the five
selectors at 0, which plays the upper label of each switch: the congas, the claves and the
maracas (`docs/ui_spec.md` section 6, "Shared slots"; `docs/initial_investigation.md` section
7.3). For a classic drum kit set `"lt_lc": "LT", "mt_mc": "MT", "ht_hc": "HT", "rs_cl": "RS",
"cp_ma": "CP"`. The import writes 1 for the tom/rim shot/clap and 0 for the other; the DLL plays
any non-zero byte as the lower label (`docs/song_load.md` section 8).

The tom pitch: `T808[tune] = trunc(256 * 2^((tune-64)/192))` (`docs/initial_investigation.md`
section 7.3). The snare: sample `SD[(tone*5)>>7]`, switched, not crossfaded.

## 8. TR-909 (`tr909`)

The "909 " chunk (6239 bytes) and track 4.

| Key | Ctrl | Range | Default | What it does |
|---|---|---|---|---|
| `on` | 0 | boolean | true | The section's on/off (as the 303's). |
| `pattern` | 1 | `"A1"`..`"D8"` | `"A1"` | The selected pattern. |
| `ac_level` | 2 | 0..127 | 32 | Strength of the ACC row: how much louder every instrument is on an accented step. |
| `bd_level` | 3 | 0..127 | 100 | Bass drum volume. |
| `bd_tune` | 4 | 0..127 | 64 | Bass drum tune: picks one of four kick samples (0..31, 32..63, 64..95, 96..127). |
| `bd_attack` | 5 | 0..127 | 64 | Bass drum attack: the click at the start of the kick. |
| `bd_decay` | 6 | 0..127 | 127 | Bass drum length. |
| `sd_level` | 7 | 0..127 | 100 | Snare drum volume. |
| `sd_tune` | 8 | 0..127 | 64 | Snare tune: switches between five snare body samples across its range. |
| `sd_tone` | 9 | 0..127 | 64 | Snare tone: how long the snare's noise rings before it fades. |
| `sd_snappy` | 10 | 0..127 | 64 | Amount of the noisy snare wires. |
| `lt_level` | 11 | 0..127 | 100 | Low tom volume. |
| `lt_tune` | 12 | 0..127 | 64 | Low tom pitch: 64 is the sample's pitch, about 5 semitones down or up at the ends. |
| `lt_decay` | 13 | 0..127 | 127 | Low tom length. |
| `mt_level` | 14 | 0..127 | 100 | Mid tom volume. |
| `mt_tune` | 15 | 0..127 | 64 | Mid tom pitch, as `lt_tune`. |
| `mt_decay` | 16 | 0..127 | 127 | Mid tom length (in pattern mode the original plays the low tom's decay here: section 16, quirk 9). |
| `ht_level` | 17 | 0..127 | 100 | High tom volume. |
| `ht_tune` | 18 | 0..127 | 64 | High tom pitch, as `lt_tune`. |
| `ht_decay` | 19 | 0..127 | 127 | High tom length. |
| `rs_level` | 20 | 0..127 | 100 | Rim shot volume. |
| `cp_level` | 21 | 0..127 | 100 | Hand clap volume. |
| `hh_level` | 22 | 0..127 | 100 | Volume of both hi-hats (closed and open). |
| `ch_decay` | 23 | 0..127 | 32 | Closed hi-hat length. |
| `oh_decay` | 24 | 0..127 | 127 | Open hi-hat length. |
| `cc_level` | 25 | 0..127 | 100 | Crash cymbal volume. |
| `cc_tune` | 26 | 0..127 | 64 | Crash cymbal pitch. |
| `rc_level` | 27 | 0..127 | 100 | Ride cymbal volume. |
| `rc_tune` | 28 | 0..127 | 64 | Ride cymbal pitch. |
| `flam` | 29 | 0..127 | 64 | Flam spacing for the `f` and `F` steps: higher puts the second hit later. |
| `patterns` | | object `"A1"`..`"D8"` | empty | The 32 patterns, section 8.1. |

The defaults are the 909 constructor's block (`sub_100195A0`, `docs/song_load.md` section 4.9).
The tom pitch: `T909[tune] = trunc(256 * 2^((tune-64)/144))`; the kick sample is `25 + (tune >>
5)`; the snare tone is a hold of `tone + 30` blocks; the flam's second hit comes `tempo*flam/700000
+ 1` ticks after the step (`docs/initial_investigation.md` sections 5 and 7.3).

### 8.1 Drum patterns (808 and 909)

| Key | Range | Default | What it is |
|---|---|---|---|
| `length` | 1..16 | the length of the rows; 16 when there are no rows | How many steps the pattern plays before it repeats. |
| `shuffle` | boolean | false | The pattern's Shuffle button. |
| `rows` | object of row strings | all rests | One string per instrument, one character per step, from step 1. |

**Rows.** The row names, in the order of the `.rbs` columns (`docs/song_load.md` sections 4.7,
4.8):

| Machine | Rows |
|---|---|
| TR-808 | `ACC` (accent), `BD` bass drum, `SD` snare, `LT` low tom/conga, `MT` mid tom/conga, `HT` high tom/conga, `RS` rim shot/claves, `CP` clap/maracas, `CB` cowbell, `CY` cymbal, `OH` open hi-hat, `CH` closed hi-hat |
| TR-909 | `ACC` (accent), `BD` bass drum, `SD` snare, `LT` low tom, `MT` mid tom, `HT` high tom, `RS` rim shot, `CP` clap, `CH` closed hi-hat, `OH` open hi-hat, `CC` crash, `RC` ride |

**Characters:**

| Character | TR-808 rows | TR-909 instrument rows | `ACC` row |
|---|---|---|---|
| `.` | rest | rest | no accent |
| `x` | hit (byte 1) | hit at the normal level (byte 1, gain × 0.8) | accent (808 byte 1, 909 byte 2) |
| `X` | error | hit at the high level (byte 2, gain × 2.0) | 909 only, the same as `x` |
| `f` | error | flam: the normal hit and a second hit (byte 3) | error |
| `F` | error | flam at the high level (byte 4) | error |

Every row of a pattern has the same number of characters: `length`, or 16 (the steps after
`length` are stored but not played). Without `length`, the pattern is as long as its rows. A
missing row is all rests. Example (909, four on the floor with an open hi-hat on the off-beats):

```json
"A1": { "rows": {
  "BD":  "x...x...x...x...",
  "SD":  "....X.......X..x",
  "OH":  "..x...x...x...x.",
  "ACC": "x.......x......." } }
```

What the bytes do [C] (`docs/initial_investigation.md` section 7.2; `docs/ui_spec.md` sections 6
and 7): the 808 plays any non-zero byte as a hit (the load keeps `raw != 0`) and its accent is
`acc*AC*0.03125 + 1`; the 909 plays 1 and 3 at `accent × 0.8`, 2 and 4 at `accent × 2.0`, and
retriggers 3 and above at `accent × 1.5` for the flam; its accent is `AC*acc*0.03125 + 1`, and the
panel stores the 909 accent as 2 (so a 909 accent weighs twice an 808 one). The 909 panel's step
cycles off, normal, high; Ctrl+Alt (or the Flam button) enters a flam. Bytes no panel writes
(808 above 1, 909 above 4, a 909 accent of 1 or 3 or more) are kept only by `preserve`.

**The hi-hats choke.** On both machines a closed hi-hat cuts an open hi-hat that is still ringing,
and on the same step the open one is cut at once (808: CH clears the hold of every simple voice,
0x10027F40; 909: CH sets the OH voice's decay to 0.996, `sub_1001E3D0`, and the 909 triggers in
descending order). Do not put `x` in `OH` and `CH` on the same step.

## 9. Mixer (`mixer`)

The "MIXR" chunk (64 bytes) and track 0. The four channels are `tb303_1`, `tb303_2`, `tr808`,
`tr909`, each an object with the keys below. The mixer track's controllers of channel c (0..3 in
that order) are `6 + 6c` level, `7 + 6c` pan, `8 + 6c` delay send, `9 + 6c` dist (errata: the 909's
are 24..27, not 0x18, 0x19, 0x20, 0x21).

| Key | Ctrl | Range | Default | What it does |
|---|---|---|---|---|
| `master` | none | 0..127 | 100 | Master volume. Not automatable. |
| `comp` | 1 | `"off"`, `"master"`, `"tb303_1"`, `"tb303_2"`, `"tr808"`, `"tr909"` | `"off"` | Where the Compressor sits: on the master (stereo) or on one channel; one place only. |
| `pcf` | 2 | `"off"`, `"tb303_1"`, `"tb303_2"`, `"tr808"`, `"tr909"` | `"off"` | Which channel goes through the PCF filter; one channel only. |
| `<channel>.on` | none | boolean | true | The channel's mute button: false silences it. Not automatable: in song mode use the machine's `on` in the arrangement. |
| `<channel>.level` | 6+6c | 0..127 | 100 | The channel's volume fader. |
| `<channel>.pan` | 7+6c | 0..127 | 64 | Stereo position: 0 hard left, 64 center, 127 hard right. |
| `<channel>.delay_send` | 8+6c | 0..127 | 0 | How much of the channel goes to the Delay. |
| `<channel>.dist` | 9+6c | boolean | false | Sends the channel through the Distortion (any number of channels can). |

The ids in the `.rbs`: compressor 0 off, 1 master, 2..5 the channels; PCF 0 off, 1..4 the
channels (errata: RBS42.txt says 2..5 for the PCF). The DLL routes a channel through the
distortion when its dist byte is non-zero, through the PCF when the PCF id is `c + 1` and the mono
compressor when the compressor id is `c + 2`; id 1 puts the stereo compressor on the master
(`sub_10012C14`, `docs/song_load.md` section 4.1). The routing only places an effect: the effect
also needs its own `on`. The defaults are the mixer constructor's (`sub_10019CC0`,
`sub_10019D50`, `docs/song_load.md` section 4.9).

## 10. Effects

Every effect is on in a new song, but a new song sends nothing to any of them (delay sends 0,
no dist, no routing): an effect is heard only once a send, a dist switch or the routing reaches
it.

**Delay** (`delay`, "DELY" chunk, track 5; a send effect):

| Key | Ctrl | Range | Default | What it does |
|---|---|---|---|---|
| `on` | 0 | boolean | true | Delay on/off. |
| `steps` | 1 | 1..32 | 3 | Delay time in steps of `mode`: 3 sixteenths is a dotted eighth. |
| `mode` | 2 | `"triplet"`, `"sixteenth"` | `"sixteenth"` | The step unit: a sixteenth (1/4 beat) or a triplet (1/3 beat). |
| `feedback` | 3 | 0..127 | 80 | How many echoes: higher repeats longer, 127 repeats forever. |
| `pan` | 4 | 0..127 | 64 | Stereo position of the echoes. |

The mode byte is 0 triplet, 1 sixteenth (errata: RBS42.txt has it backwards; the update
0x1000F754 tests it at 0x1000F7E5). Defaults `sub_10019AB0` = 1, 3, 1, 80, 64.

**Distortion** (`dist`, "DIST" chunk, track 6; an insert on every channel whose `dist` is on):

| Key | Ctrl | Range | Default | What it does |
|---|---|---|---|---|
| `on` | 0 | boolean | true | Distortion on/off. |
| `amount` | 1 | 0..127 | 70 | Drive: more is dirtier and louder. |
| `shape` | 2 | 0..127 | 0 | Character of the distortion curve; 0 is the ReBirth 1.5 style. |

Defaults `sub_10019B30` = 1, 70, 0.

**PCF** (`pcf`, "PCF " chunk, track 7; a pattern-controlled filter on the channel `mixer.pcf`
names):

| Key | Ctrl | Range | Default | What it does |
|---|---|---|---|---|
| `on` | 0 | boolean | true | PCF on/off. |
| `freq` | 1 | 0..127 | 70 | Base cutoff of the filter. |
| `q` | 2 | 0..127 | 64 | Resonance of the filter. |
| `amt` | 3 | 0..127 | 40 | How far each hit of the PCF pattern opens the filter. |
| `wave` | 4 | 0..127 (0..54 musical) | 24 | Which of the 55 built-in rhythmic trigger patterns drives the filter (the panel's Pattern display). Use 0..54 only. |
| `dec` | 5 | 0..127 | 90 | How quickly the filter closes after each hit. |
| `mode` | 6 | `"bp"`, `"lp"` | `"lp"` | Band-pass (thin, nasal) or low-pass (full) filter. |

The PCF's trigger pattern is locked to the absolute song position (`docs/initial_investigation.md`
section 8.2). `wave` 55..127 is accepted by the original's track load but reads past the 55
patterns and can fault (OB-5, OB-6); the schema allows it only so that export can write such a
song. The mode byte: 0 band-pass, 1 low-pass; the DLL plays only 1 as low-pass. Defaults
`sub_10019C10` = 1, 70, 64, 40, 24, 90, 1.

**Compressor** (`comp`, "COMP" chunk, track 8; on the master or a channel, `mixer.comp`):

| Key | Ctrl | Range | Default | What it does |
|---|---|---|---|---|
| `on` | 0 | boolean | true | Compressor on/off. |
| `ratio` | 1 | 0..127 | 70 | Amount of compression (the panel's Ratio knob): higher squashes harder. |
| `threshold` | 2 | 0..127 | 64 | Level above which compression starts: lower compresses more of the signal. |

Defaults `sub_10019B90` = 1, 70, 64. The RBS42.txt names are Amount and Threshold.

## 11. The arrangement (song mode)

`arrangement` holds, per machine (`tb303_1`, `tb303_2`, `tr808`, `tr909`), a list of entries in
time order. Each entry changes the pattern, the on/off state, or both, at the start of a bar:

| Key | Range | What it does |
|---|---|---|
| `at` | a bar start: `"N"`, `"N.1"`, `"N.1.1"` or `"N.1.1.1"`, N 1..999 | When. |
| `pattern` | `"A1"`..`"D8"` | From this bar the machine plays this pattern (track controller 1, values 0..31). |
| `on` | boolean | From this bar the machine is on or off (track controller 0). |

An entry has `pattern`, `on`, or both. `pattern` alone does not switch a machine on: a machine
that is off stays off until an entry with `"on": true` (the import warns about a pattern change
that nothing switches on). Example: the 303 starts at bar 5, changes pattern at bar 17 and stops
at bar 29.

```json
"tb303_1": { "on": false, "pattern": "A1" },
"arrangement": {
  "tb303_1": [
    { "at": "5", "on": true },
    { "at": "17", "pattern": "A2" },
    { "at": "29", "on": false }
  ]
}
```

What the machine does before its first entry is its static `on` and `pattern` (section 3). An
entry at `"1"` replaces them for song mode only (the static values stay what pattern mode plays).

**Why bar starts only.** [C] The 303, 808 and 909 latch a new pattern and the on/off state only at
an absolute bar line (`(tick/48) & 15 == 0` of the unshuffled tick, step function 0x100253A0 and
its 808/909 counterparts, `docs/initial_investigation.md` sections 5, 6.4, 7.2), and their slot 7
(0x10026C40, called by the song constructor) sets the quantization of controllers 0 and 1 of their
tracks to a bar, so a loaded enable or pattern event off a bar line is moved to the next bar line.
RBS42.txt also requires pattern selections at a multiple of 32. The import refuses an arrangement
entry off a bar start rather than moving it.

**Shorter patterns drift.** [C] A machine restarts its pattern only at a pattern change, at start
and at a locate (`patStart`, `docs/initial_investigation.md` section 5): a pattern of 12 steps
keeps cycling with its own length across bar lines. An arrangement entry with a new pattern
realigns it at that bar.

**In the `.rbs`** each entry becomes one event per key at its position: controller 1 with the
pattern number (`A1` = 0 .. `A8` = 7, `B1` = 8 .. `D8` = 31: bank × 8 + number - 1) and controller
0 with 1 or 0. Two events of one controller at one position are impossible (section 16, quirk
6), so two entries at the same bar for one machine are an error. The import writes the two
events of one entry with controller 1 before controller 0, the descending order of every
position (section 14). [G] The order does not change the playback: both latch at the bar line,
and the original itself saves either order (`docs/song_load.md` section 11, "The order of the
events of one position": shown with orb's engine, not yet read in the disassembly, task-240).
The test `the_32_bar_arrangement_plays_the_right_pattern_each_bar`
(`crates/orb-cli/tests/ai_song_import.rs`) runs the engine through the 32-bar example and reads
each machine's selected pattern in every bar.

## 12. Automation (song mode)

`automation` maps a target to a list of points in time order. A point is
`{ "at": position, "value": v }`, optionally with `"ramp": true`:

- a point without `ramp` sets the control to `value` at `at` and holds it until the next point (a
  jump);
- a point with `"ramp": true` starts a straight ramp from its value to the next point's value,
  reached at the next point's position.

```json
"automation": {
  "tb303_1.cutoff": [
    { "at": "5.1.1", "value": 30, "ramp": true },
    { "at": "13.1.1", "value": 110 },
    { "at": "17.1.1", "value": 60 }
  ],
  "mixer.pcf": [ { "at": "9", "value": "tb303_1" }, { "at": "25", "value": "off" } ]
}
```

**Targets.** `<section>.<key>` for every automatable control, with the value type of its static
field:

| Section | Targets | Value |
|---|---|---|
| `tb303_1`, `tb303_2` | `tune`, `cutoff`, `reso`, `envmod`, `decay`, `accent` | 0..127 |
| | `waveform` | `"saw"`, `"square"` |
| `tr808` | every key of section 7 from `ac_level` to `ch_level` | 0..127, or the switch's two names |
| `tr909` | every key of section 8 from `ac_level` to `flam` | 0..127 |
| `mixer` | `comp`, `pcf` | the routing names of section 9 |
| `mixer.<channel>` | `level`, `pan`, `delay_send` | 0..127 |
| | `dist` | boolean |
| `delay` | `on`, `mode` | boolean, `"triplet"`/`"sixteenth"` |
| | `steps` | 1..32 |
| | `feedback`, `pan` | 0..127 |
| `dist` | `on` | boolean |
| | `amount`, `shape` | 0..127 |
| `pcf` | `on`, `mode` | boolean, `"bp"`/`"lp"` |
| | `freq`, `q`, `amt`, `wave`, `dec` | 0..127 |
| `comp` | `on` | boolean |
| | `ratio`, `threshold` | 0..127 |

So `"mixer.tr808.level"`, `"tr909.flam"`, `"delay.feedback"`, `"pcf.wave"`. The machines' `on`
and `pattern` are not targets: they belong to the arrangement. The master level and the channels'
mute (`on`) are not automatable in the original (no controller reaches them: the mixer track
accepts 1, 2 and `6..9 + 6c` only, range table `sub_42F8F0`, `docs/song_load.md` section 5).

**Rules.** Points of one target are in strictly increasing position (two at one position are an
error, section 16, quirk 6). `ramp` is allowed on numeric targets only and not on the last point.
A target's first point at `"1.1.1"` replaces the static value for song mode (section 14).

**The ramp expansion, exactly** (decision task-226 5A). For a ramp from point A (position `a` in
32nd notes, value `va`) to the next point B (`b`, `vb`), `a < b`, the import writes:

1. A's event at `a` with `va`;
2. for each 32nd-note position `p` with `a < p < b`, the value
   `v(p) = va + R((vb - va) * (p - a), b - a)`, where `R(n, d) = sign(n) * floor((2*|n| + d) / (2*d))`
   (integer division of the exact product, rounded to the nearest integer, halves away from zero),
   written as an event only when it differs from the value of the target's previous event;
3. B's event at `b` with `vb` (a point is always written, even when it repeats the value before
   it).

A ramp of `tb303_1.cutoff` from 40 at `"1.1.1"` to 120 at `"9.1.1"` (256 32nd notes) gives 80
events in between, one each time the rounded value steps up by one: 41 at pos32 2
(`R(80*2, 256) = floor(576/512) = 1`), 42 at pos32 5, and so on, then 120 at pos32 256. The
expansion is integer arithmetic only (`ramp_value` and `expand_points` in
`crates/orb-cli/src/ai_song/import.rs`). Export writes the events back as points and folds a run
into a ramp only when expanding the ramp gives exactly the same events (section 15).

## 13. Defaults, missing patterns and a missing arrangement

- **A missing field** takes the new song's value: the tables above. A missing section object
  (`"tr808"` absent) is that section as in a new song.
- **A missing pattern** (a name of `A1`..`D8` not in `patterns`) is the new song's pattern: 16
  steps, shuffle off, every 303 step a rest (key C2, no flags, the constructor's
  `sub_10018D20`/`sub_10018D30`), every drum step off. Such a pattern plays silence. Selecting
  one (`pattern`, an arrangement entry) is allowed; the import warns that it is empty. A name
  outside `A1`..`D8` is an error.
- **A missing pattern key** (`length`, `shuffle`, `steps`, `rows`, a row) takes the defaults of
  sections 6.1 and 8.1.
- **A missing arrangement** for a machine (no `arrangement` or no list for it) means the machine
  plays its static `pattern`, on or off as its static `on`, for the whole song.
- **A missing automation** for a target means the control stays at its static value for the whole
  song.

## 14. How a song becomes an `.rbs`

The import (task-228, task-230) builds an RBS 4.2 file (HEAD version 4.2.0) as the original's
Save writes one:

- HEAD, GLOB, USRI, the nine device chunks: the static values of sections 5 to 10 at the bytes
  `docs/RBS42.txt` and its errata give. The four mixer channels' unused bytes, the reserved bytes
  and the strings' padding are zero; GLOB's mod ftp and www strings are empty.
- The nine tracks, in the order mixer, 303 #1, 303 #2, 808, 909, delay, dist, PCF, comp:
  1. at position 0, one event for every automatable controller of the track (mixer 1, 2 and
     `6..9 + 6c`; 303 0..8; 808 0..28; 909 0..29; delay 0..4; dist 0..2; PCF 0..6; comp 0..2), with
     the value of the target's point (or arrangement entry) at `"1.1.1"` if there is one, else the
     static value. Every shipped song holds exactly these 18, 9, 9, 29, 30, 5, 3, 7, 3 events at
     position 0 (`docs/song_load.md` section 11), in descending controller order, the order
     every save of the original writes at position 0: [C] `sub_10014750`, reached from slot 8
     through `sub_1001F900` at 0x1001F967, links each tick-0 insert before the tick-0 nodes
     already there, and a file's tick-0 event takes the place of the constructor's node; [G]
     slot 8 inserts in ascending order (observed: the DLL's msg-22 replies of the rbhost
     sessions equal orb's lists, tick-0 nodes included; the loops are not read, task-240);
  2. then the arrangement's and the automation's events (with the ramps expanded) in position
     order, the controllers of one position in descending order. [C] The original has no one
     order there (its save writes the DLL's list, which holds each tick's events in the
     reverse of their insertion, so a save of a reopened file reverses every tick). [G] The
     order is render-neutral: each controller of a device sets its own byte, and the events of
     one tick are applied between two blocks (shown with orb's engine, `docs/song_load.md`
     section 11, "The order of the events of one position"; task-240 checks it in the
     disassembly).
- Values: a boolean is 0 or 1; the routing names are the ids of section 9; the 303 waveform saw 0,
  square 1; the 808 switches 1 for LT, MT, HT, RS, CP and 0 for LC, MC, HC, CL, MA; the delay mode
  triplet 0, sixteenth 1; the PCF mode bp 0, lp 1; the tempo `round(BPM * 1000)`.

Nothing has to be written by hand to make the original accept the file: every event the import
writes passes the exe's track checks (tick below 768000 and a multiple of 24, `sub_42FD60`; the
controller and its range, `sub_42FCE5`/`sub_42FD00`, `docs/song_load.md` section 5).

## 15. Export and `preserve` (the round trip)

`orb song export` (task-229) writes any `.rbs` in this format: the static values from the device
chunks, the tracks' events as arrangement entries and automation points, only the values that
differ from the new song's unless `--full`.

- **Ramps on export.** One rule: export writes each event as a point, and folds a run of events
  into a ramp (a point with `"ramp": true` and the next point) only when expanding that ramp
  (section 12) gives exactly the same events, so the import gives back the same track
  (task-230, `fold_ramps` in `crates/orb-cli/src/ai_song/export.rs`):
  - only a numeric target folds, and only when every value of its points is in the target's
    range (a value outside it is written clamped, so it is not the event);
  - from each point, the export takes the longest run of points from it to a later point, with
    at least one point between them, that is exactly the ramp from the first to the last:
    every point between them has the ramp's value at its position and differs from the point
    before it, and the ramp's value one 32nd note before each point is still the previous
    point's (the ramp's value is monotone, so then nothing changes between two points). The
    first point gets `"ramp": true`, the points between go, and the last one may start the next
    ramp;
  - the folded list is expanded again with the import's rule (`expand_points` in `import.rs`)
    and must give the same events, else the points are written unfolded.

  So export, import, export gives the same text. Most recorded automation is not an exact ramp:
  in the 18 shipped songs 4151 runs fold (none in the 145 diagnostic songs), the documents
  without `preserve` go from 79667 to 73923 entries with an `"at"` and from 3646150 to 3470289
  bytes (`Calm.rbs`: 152449 to 147536 bytes). A ramp the import expanded folds back as it was
  written (the 32-bar example's).

- **What export writes for an older file.** The format describes a 4.2 file. For a file of version
  4.0.0 or 4.1.0, export writes the values the original's load makes of it (the version paths of
  `docs/song_load.md` section 2: the 4.1 mixer's channels all on, the 808 tom tunings `v/2 + 32`
  of the chunk and the track, the 4.0 mixer chunk and track converters, the vintage byte 0), so
  that the 4.2 file the import builds plays the same. The 909 mid-tom-decay copy (OB-1) is a load
  rule of every version, so export writes the chunk's byte.
- **Position 0.** A track's position-0 event equal to the static value is not written as a point;
  one that differs becomes a point at `"1.1.1"`. A controller with no position-0 event in the file
  is written as a point at `"1.1.1"` with the constructor's default, which is what song mode plays
  then (section 16, quirk 1).
- **Bytes outside the format.** Without `preserve` they are lost, and the song is rebuilt from the
  format's values. The rebuilt song renders the same as long as no byte outside the format plays
  (the ones listed in sections 6.1, 8.1 and 10 as kept only by `preserve`); export warns about
  each such byte it cannot express.

- **How export reads a song** (task-229, `crates/orb-cli/src/ai_song/export.rs`). From the engine's
  model of the song (`orb_engine::load::load` for a 4.x file, `convert_1x` for a ReBirth 1.x
  file), which already holds the version paths and only the track events the original's load
  accepts (tick below 768000 and a multiple of 24, a controller the track enables, a value in its
  range; `docs/song_load.md` section 5), and the song information and the copyright of the file.
  Static values are the chunks' bytes as the load makes them; a key is written when it differs
  from a new song's (`--full`: every key and all 32 patterns of each machine).
- **The tracks.** Each controller's events become points (section 12) in position order, one per
  position and controller (the last wins, as the DLL's list does). A machine's controllers 0 and 1
  become arrangement entries (section 11): an event off a bar line moves to the next bar start,
  where the original latches it, with a warning; an event whose position is above `"999.4.4.2"`
  (also after that move) is dropped with a warning, as the DLL drops it (0x1001477B). The
  position-0 rule above applies to every controller, the machines' on and pattern included (an
  entry at `"1"`).
- **A pattern's size.** `length` is written when it is not 16; the steps or the characters of
  the rows are as many as `length`, or 16 when a step after `length` is not an empty one. A
  pattern with the new song's values is left out.
- **What export says it cannot write** (warnings on stderr, one line each; the bytes stay in
  `preserve`): a 303 step with the unused flag bits 5..7, an 808 step byte above 1, a 909 step
  byte above 4 or an accent byte other than 0 and 2, the mod's ftp and www addresses, a value
  outside the format's range (clamped), a loop that is not a whole number of bars, a tempo outside
  20..500, an empty mod name, a track event the engine's load did not accept (it is not in the
  engine's model: invalid ticks, controllers and values are dropped by the original too). Text
  loses its line-break form: CR and CR LF become `\n`, which the import stores as CR.
- **ReBirth 1.x songs.** Export writes what the original's import makes of the file
  (`docs/song_load.md` section 12): the globals, the mixer, the effects, the 303 and 808
  patterns and knobs, the controller events of the MIDI tracks as automation, and the song
  information (title, text, web page, show on open). The 909 and the compressor are in their
  constructor state (the 909 is off, which is an entry at `"1"`), and a 1.x song has no
  copyright, mod or chunk bytes: no `preserve` (the file is a MIDI file, not an RBS file). The
  import builds a 4.2 song that plays the same (tested by render).
- **The command.** `orb song export IN.rbs [-o OUT.orb.json] [--no-preserve] [--full]` writes to
  the standard output when `-o` is left out; the document is pretty-printed with the keys in the
  order of this document and the steps of a pattern wrapped at 100 columns.

**`preserve`** is an object that export writes (`--no-preserve` leaves it out) and an AI leaves
alone or drops. Every member is optional; each holds base64 (RFC 4648, with padding). Export
writes only the members whose bytes the import of the document without `preserve` would not
write (a corpus song needs between 0 and all of them), and in a file older than 4.2 also the five
chunks whose meaning depends on the version (GLOB, MIXR, the 808 chunk, the mixer and 808
tracks), so that the import has the original bytes to compare the values with:

| Key | Holds |
|---|---|
| `head`, `glob`, `usri` | The whole HEAD (256), GLOB (512) and USRI (712) chunk bodies. |
| `mixr`, `dely`, `pcf`, `dist`, `comp` | The whole device chunk bodies (64, 8, 12, 8, 8 bytes). |
| `tb303_1`, `tb303_2`, `tr808`, `tr909` | The whole device chunk bodies (1097, 1097, 6238, 6239 bytes). |
| `tracks` | An object with a key per track (`mixer`, `tb303_1`, `tb303_2`, `tr808`, `tr909`, `delay`, `dist`, `pcf`, `comp`): the whole TRAK chunk body (event count, events, bytes after the last event). |
| `unknown` | A list of `{ "index", "tag", "body" }`: an unknown chunk directly under `RB40`, its position among the RB40 items, its 4-character tag and its body (kept by `crates/rbs` as `Unknown`). |

The import with `preserve` (task-229, `crates/orb-cli/src/ai_song/preserve.rs`):

1. Each chunk is built from its preserved bytes (like `crates/rbs`, whose model keeps each
   chunk's raw copy; a member that is absent is the chunk of the song the document's values
   build): a field of the format is written into it only when the document's value differs from
   what the preserved bytes decode to (decoding as the export does, the version paths included:
   the import exports the base song without `preserve` and imports that text). So unchanged
   values keep their exact bytes, also those outside the format (a waveform byte of 127, an 808
   step byte of 5, a rest's flags), and an edited value is written.
2. A track is written as its preserved body when the events the document gives for it equal the
   events the export decoded from that body; otherwise it is built from the document (events the
   original drops, such as an unknown controller, and the bytes after the last event are then
   lost, with a warning).
3. The preserved HEAD keeps its version only while nothing changed in the chunks and tracks whose
   meaning depends on the version (GLOB, MIXR, the 808 chunk, the mixer and 808 tracks); when one
   of them is rebuilt, the file becomes version 4.2.0 and those five are built from the document
   (also when a file older than 4.2 has not all five in `preserve`). The globals are one of the
   five: a changed tempo in a 4.1 file makes it a 4.2 file.
4. Unknown chunks are written back at their index.

With an unedited export, `.rbs` to JSON to `.rbs` is byte for byte equal for every file that
`crates/rbs` writes back byte for byte (the canonical files: every shipped and corpus song).

## 16. The original's quirks that matter

1. **Song mode ignores the device data.** [C] In song mode no device data byte that a controller
   can reach goes live; every automatable control takes the value of the last track event at or
   before the position, and when the song has none, the device constructor's default, because the
   song constructor inserts a position-0 event of every automatable controller with that default
   (slot 8, `sub_1001F900` → `sub_10014750`; the chase `sub_100151F0`; `docs/song_load.md`
   sections 4, 4.9, 6). Hence the position-0 events of section 14. Only the master level and the
   channels' mute come from the device data in song mode.
2. **The original's Save in song mode writes the pattern-mode values** (the device copies), not
   what the tracks play (`docs/song_load.md` section 4.11). The format's static values are those
   pattern-mode values.
3. **Patterns and on/off change at bar lines only** (section 11).
4. **A pattern shorter than 16 steps is not realigned at each bar** (section 11).
5. **An event exactly at the loop end never fires in a loop** (OB-4): the wrap applies events up to
   `loopEnd - 1` and restarts at the loop start. Put the song's first state at the loop start.
6. **One event per controller per position.** [C] The DLL's track list replaces the value of an
   event with the same tick and controller (`sub_10014750`), so the format allows one point per
   target and one arrangement entry per machine at a position.
7. **The song ends after bar 999** (section 4; OB-3).
8. **The master level and the mute are not automatable** (section 12).
9. **The 909's mid tom decay in pattern mode is the low tom decay.** [C] The exe's 909 parse
   copies RBS byte 13 into slot 16 (0x433558; OB-1). Song mode, which plays track controller 16,
   is not affected.
10. **The hi-hats choke** (section 8.1).
11. **Effects need a send or routing** (section 10).
12. **Pattern mode plays no arrangement or automation, and the original cannot export it**
    (section 3).
13. **Repeated values are pruned at a stop.** [C] Every stop removes an event that repeats its
    controller's previous value, except at position 0 (`sub_100149F0`, `docs/song_load.md` section
    6). It changes nothing audible.

## 17. Validation: errors and warnings

The import (task-228) checks a document against the schema and the rules of this document and
reports every problem at once, each with its JSON path (for example
`tr808.patterns.A1.rows.BD`), what it found and what it expected.

**Errors** (nothing is imported): malformed JSON; a missing or wrong `format` or `version`; a
wrong type; a value out of its range or not in its enum; a pattern name outside `A1`..`D8`; a bad
step string (unknown word, a word twice, a pitch shortcut with `up` or `down`, `tie` on step 1 or
after a rest); a drum character the row does not allow; rows or steps whose count is neither
`length` nor 16, or rows of different lengths; a bad position; an arrangement entry off a bar
start or without `pattern` and `on`; two entries or points at one position; points or entries
out of time order; `ramp` on a non-numeric target or on the last point; an unknown automation
target; a string that is not Latin-1 or too long; `loop.start + loop.length - 1` above 999; a
`preserve` member that is not valid base64 of the right size.

**What only the import checks.** The schema catches types, ranges, enums, unknown keys and the
form of every string (a pitch shortcut such as `"G1 up"` included). These errors are beyond a
JSON Schema and are the import's own: a word repeated in a step (`"C2 acc acc"`); `tie` on step
1 or after a rest; steps or rows whose count is neither `length` nor 16, and rows of one
pattern with different lengths; two arrangement entries or two automation points at one
position; entries or points out of time order; `ramp` on the last point; `loop.start +
loop.length - 1` above 999; the text's 400 bytes with a line break counting 2; a character
outside Latin-1; the size of a `preserve` member.

**Warnings** (the import goes on): an unknown key (ignored); a selected or arranged pattern that is
empty; a pattern change while the machine is off with nothing switching it on; an effect that is
on and set but reached by no send or routing; arrangement or automation in a pattern-mode song
(stored, not played); a value taken from the default where the song gives it in a form orb
normalizes (a pitch shortcut, a flat); a `pcf.wave` value or point above 54, which reads past
the PCF's 55 trigger patterns (OB-5; waves 55, 111 and 113..127 have length 0 and fault, OB-6),
written only by an export of such a file.

**How the import (task-228) applies this section.**
- `orb song check IN.json [--json]` prints every problem and exits 1 on any error;
  `orb song import IN.json -o OUT.rbs [--json]` writes the `.rbs` only when there is none. `-`
  reads the standard input.
- A problem has a severity, a JSON path (`tr808.patterns.A1.rows.BD`, `tb303_1.patterns.A1.steps[3]`
  with 0-based indexes, `arrangement.tr909[1].at`, `automation["tb303_1.cutoff"][0].value`; `$`
  is the document), what was found and what was expected.
- The answer may hold the JSON inside a fenced block (three backticks, with or without `json`)
  or between other text; what follows the first JSON value is ignored. Malformed JSON is one
  error with the line and column in the text as given (a trailing comma too).
- "An unknown knob" is an unknown automation target (an error: the control would silently not
  move). An unknown key of a section, a pattern or the rows (`"cutof"`, a row `"HH"`) is the
  warning of this section, and the key is ignored.
- A pattern is "empty" when it is not given or every step is a rest or off. The warning for a
  selected pattern is given only for a machine that is in the document and on.
- An effect is "on and set" when its object is in the document and its `on` is true; it is
  "reached" when a channel's `delay_send` or `dist` (static or automated), or `mixer.pcf` or
  `mixer.comp` (static or automated), reaches it.
- `preserve` is read and checked (valid base64, the sizes of section 15; a track body at least
  4 bytes; an unknown chunk's index, a 4-character tag and a body) and then applied as section 15
  says. Bytes that do not make a song (a HEAD whose version the exe refuses, a chunk of the wrong
  layout) are one warning at `preserve`, and the song is what the values build; a track that the
  document changed (`preserve.tracks.<name>`) and a file older than 4.2 that becomes 4.2.0
  (`preserve.head`) are warnings too.
- The events of one position are written in descending controller order, as every save of the
  original writes the tick-0 block ([G] for the slot-8 direction); at other positions the
  original saves either order, and the order does not change the render ([G], section 14,
  task-230, task-240).

## 18. Where things are

- The schema: `schema/ai_song.schema.json`.
- The examples: `tests/ai_song/acid_loop.orb.json` (pattern mode), `tests/ai_song/song_32_bars.orb.json`
  (song mode: 32 bars, arrangement changes, a cutoff ramp, a routing change, a machine switched
  off).
- The schema test: `crates/orb-cli/tests/ai_song_schema.rs` (the examples validate; broken
  documents fail; every field has a description and every number a range; the schema's defaults
  equal orb-engine's constructor defaults).
- The import: `crates/orb-cli/src/ai_song/` (`mod.rs` the problems and the commands, `import.rs`
  the reading and the building, `tables.rs` the fields and their defaults), tested by
  `crates/orb-cli/tests/ai_song_import.rs`.
- The export and `preserve` (task-229): `export.rs` (the document from the engine's model of a
  song; `orb song export`), `json.rs` (the ordered JSON writer), `iff.rs` (the chunk bodies of
  a file) and `preserve.rs` (the import with `preserve`), tested by
  `crates/orb-cli/tests/ai_song_export.rs`: the 163 songs of the reference corpus (the 145
  diagnostic songs and the 18 shipped ones, all committed) round trip byte for byte with
  `preserve`, and without it they are the same song for the engine, render sample for sample
  the same (the shipped ones in a release build) and export, import, export is stable.
- The `.rbs` model: `crates/rbs/src/lib.rs`; the names of its parameters (`TB303_PARAMS`,
  `TR808_PARAMS`, ...) follow RBS42.txt, the format's keys follow the panel (`assets/ui/layout.tsv`
  ids).

## 19. The prompts (task-231)

`crates/orb-cli/src/ai_prompt.rs` builds the prompts at run time; the AI Song window (task-232)
and `orb song prompt` call the same functions (the module lives in `orb-cli`, which `orb-ui`
already depends on for `info.rs`). Nothing in the prompt is a copy of this format: the schema and
this document are compiled in (`include_str!`) and the prompt takes from them

- every knob's range, default and enum from `schema/ai_song.schema.json`;
- every knob's order and one-line effect from the tables of sections 5 to 10 of this document (a
  parenthesis that points to a section, a quirk or an address is dropped);
- the complete example: the first example of section 1;
- the automation targets from the schema's `automation` properties.

Only the role, the musical advice, the notation of the steps and rows, the arrangement and
automation rules, the list of common mistakes and two small fragments are text, in the files of
`crates/orb-cli/src/ai_prompt_text/`.
The tests (`crates/orb-cli/tests/ai_prompt.rs`) check that every field of the schema (preserve
and `$schema` excepted) is in the prompt, that the example and the fragments validate against the
schema, that the size stays below a bound, and the markers and the correction prompt.

**The default prompt** is written in English, asks for the JSON only in one ```` ```json ````
block with `"version": 1`, and ends with the idea between the marker lines `<<<IDEA` and
`IDEA>>>` (without an idea the line `[YOUR IDEA HERE: ...]` stands there) and, for "vary this",
the current song between `<<<SONG` and `SONG>>>` (`PromptOptions::current`; `orb song prompt
--current` takes an `.orb.json`, or an `.rbs` that `ai_song::export::song_text` exports first,
without `preserve`, so that the AI sees the song and not its bytes).

**The correction prompt** (`correction_prompt`) takes the AI's JSON and a list of `Problem`
(`path`, `found`, `expected`, `severity` error or warning) and asks to fix only those problems
and return the whole corrected JSON in one block. It assumes the conversation still holds the
format; `with_format` puts the whole default prompt before it for a fresh conversation. task-228's
import problems (`ai_song::Problem`) convert into `Problem` with `From`, and `Problem::list_from_json` reads
the output of `orb song check --json` as it is (its `problems` array), so a person or the AI Song
window chains check and prompt.

**Size.** The default prompt without an idea is 19,507 characters, about 4,880 tokens at 4 characters a
token (a test prints it and fails above 12,000), and a correction prompt is that of the song plus a
line per problem. It fits every common context window with room for the answer, which is about
2,000 to 8,000 tokens for a full song.

```
orb song prompt [--idea TEXT | --idea-file FILE] [--current SONG.orb.json] [-o FILE]
orb song prompt --correction PROBLEMS.json --current SONG.orb.json [--with-format] [-o FILE]
```

The idea and the problem texts are put into a prompt with the marker lines (`<<<`, `>>>`) and
the code fences neutralized (`neutralize`: `< < <`, `> > >`, `'''`), so that no text can end its
own place or open a block. The current song is put in byte for byte (a fence or `<<<` inside a
string stays as it is); only a line that is exactly a marker, which a valid song never has,
is neutralized. The `--with-format` correction prompt carries the format part only
(`format_text`), without the idea's place.

## 20. The AI Song window (task-232)

File > AI Song... (the third item, after New and Open...) opens a window (closed by the close
box of its title bar or by Escape, keeping its text), centered at each open, that does what
`orb song prompt`, `orb song check` and `orb song import` do, for a person who does not use the
command line. The code is `crates/orb-ui/src/ai_song.rs`; the text it holds lives only while the
app runs (`ui.toml` keeps only the visual preferences, task-215), and nothing in it writes a
`.rbr`.

- **Your idea:** a multi-line box (style, tempo, machines, bars, filter sweeps, mood) and the
  check "Start from the open song", which adds the open song, as the panel shows it, exported
  without `preserve` (`export_rbs`), so that the AI varies it.
- **Generate** builds `default_prompt` with the idea (and the song) and shows its size;
  **Copy** puts it on the system clipboard and **Save...** writes it as a `.txt` (the in-app
  browser, "ai-song-prompt.txt"). Editing the idea or the check clears the prompt: Copy and
  Save... are off until the next Generate, so they never hold a stale prompt.
- **The AI's answer:** a box to paste into, and **Import**; **Open...** reads a `.json` or
  `.txt` file into the box and imports it at once. The import is `import_text`: a fenced block
  or text around the JSON is fine.
- **A valid answer** opens as a new song: Untitled, marked modified (it was never saved), on the
  default Master Rack. As File > New does, an open song with unsaved changes asks first (Save,
  Don't Save, Cancel); Cancel opens nothing ("Not opened."). Warnings are listed under the
  line "Opened as a new song." and never block.
- **An invalid answer** opens nothing and the song stays as it was. The line "Nothing opened: N
  errors." is followed by the problems, errors first and then warnings, each with its path,
  what was found and what the format expects; **Copy correction for the AI** copies
  `correction_prompt` with the answer as it is in the box and every problem, to paste into the
  same conversation. The user pastes the corrected answer over the box and imports again.
- **File > Open** also lists and takes `NAME.orb.json`: the same import, from the file (the
  song does not take the file's name: Save asks for an `.rbs`); on an error the window opens
  with the problems. `OpenRB-338 NAME.orb.json` on the command line opens it the same way
  (errors in the message box).

The tests are `crates/orb-ui/tests/ai_song.rs` (headless, with the clipboard abstracted to a list
in memory, `App::capture_clipboard`). For screenshots `OpenRB-338 --ai-song [--ai-idea TEXT]
[--ai-answer FILE] --screenshot OUT.png` starts with the window open.
