<p align="center">
  <img src="assets/readme/logo.webp" alt="OpenRB-F38" width="378">
</p>

<div align="center">

# OpenRB-F38

</div>

<p align="center">
  <a href="https://github.com/deenbee/OpenRB-338/releases"><b>Download</b></a> ·
  <a href="https://www.youtube.com/watch?v=Ulv0xu2LyiE"><b>Video</b></a> ·
  <a href="https://raw.githubusercontent.com/deenbee/OpenRB-338/main/assets/readme/screenshot.png"><b>Screenshot</b></a> ·
  <a href="https://github.com/pingw33n/rb-songs"><b>Song collection</b></a> ·
  <a href="https://github.com/pingw33n/rb-mods"><b>Mod collection</b></a>
</p>

OpenRB-F38 is a reimplementation of [ReBirth RB-338](https://en.wikipedia.org/wiki/ReBirth_RB-338),
the 1997 software synth of two TB-303 bass lines, a TR-808 and a TR-909, for today's macOS, Linux
and Windows.

<p align="center">
  <a href="https://www.youtube.com/watch?v=Ulv0xu2LyiE">
    <img src="https://img.youtube.com/vi/Ulv0xu2LyiE/maxresdefault.jpg"
      alt="OpenRB-F38 video on YouTube" width="640">
  </a>
  <br>
  <sub>▶ Watch the video on YouTube</sub>
</p>

<p align="center">
  <img src="assets/readme/panel.webp" width="720"
    alt="The OpenRB-F38 panel: two TB-303s, the TR-808, the TR-909, the mixer and the effects">
</p>

## Features

- **Sounds exactly like the original.** The audio engine was rebuilt from ReBirth 2.01 to the
  bit. A song's exported loop equals the original's "Export Loop as Audio File" byte for byte. This
  is tested on 1,268 songs of the song collection, 531 of them on 43 third-party mods, and on a
  175-render reference corpus.
- **The whole machine on screen:** the two 303s, the 808 and the 909, the mixer, the delay,
  distortion, PCF and compressor, with pattern and song mode, the loop, shuffle and recording.
- **A scalable vector-graphics panel** in the original's layout and look, drawn from scratch,
  that stays sharp at any window size and pixel density.
- **Songs:** opens ReBirth 2.x songs (`.rbs`, RBS 4.0 to 4.2) and ReBirth 1.x songs, and saves
  RBS 4.2 files that the original opens. File > Info shows and edits the song's title, text, web
  page and copyright.
- **Mods:** plays the drum samples of ReBirth mods (`.rbm`), chosen per song, with the mod's
  startup sound. The standard kit is built in, so no file of the original is needed.
- **Editors** for every part of a song, beyond the original's panel (see [Editors](#editors)):
  a piano roll for the 303s, step grids for the 808 and 909, a pattern arrangement timeline, an
  automation curve editor and ORB-TKR, a tracker-style view of the whole song. Whatever they
  edit is saved as a plain RBS 4.2 song.
- **The Master Rack**, an optional modular mastering rack on the stereo output: add, move, copy
  and remove modules, and patch audio and CV cables by hand on its back (see
  [The Master Rack](#the-master-rack)). In bypass, the default, the sound stays the original's to
  the bit.
- **Songs written by an AI:** give your idea to any AI and open its answer as a song (see
  [Songs written by an AI](#songs-written-by-an-ai)).
- **Copy and paste** in the Edit menu: a machine's pattern, its knobs or both, the mixer and
  effects, or all four machines' patterns, as they are now or over the whole loop.
- **Audio export** of the loop to WAV, FLAC or Ogg Vorbis: the original's 16-bit render, or
  through the Master Rack with 24-bit WAV at 44.1 or 48 kHz.
- **Finding a song:** File > Open searches by name (without regard to accents) and by date, also
  in the folders below, sorts by name, date or size, lists recent songs, marks those with a Master
  Rack and says what the selected song's rack holds.
- **Plays from the computer keyboard:** program the synths and select patterns without a mouse
  (Help > Keyboard Shortcuts).
- **Your own look:** Options > Grain Tone, Desk Texture and Wood Border change the panel's
  finish; the wood cheeks frame the editor windows too.
- **`orb`, a command-line tool,** to work with songs and mods from the terminal:
  - `orb render`: render a song's loop to WAV, FLAC or Ogg, far faster than real time (a
    five-minute song takes about a second and a half);
  - `orb play`: play a song without the UI;
  - `orb info`: print a song's facts (format, title, mod, tempo, loop), also as JSON;
  - `orb song`: turn a song written in JSON into an `.rbs` and back, check it, and print the
    prompt for an AI;
  - `orb mod`: recrypt mods, and unpack a mod to a folder or pack one from it.
- **Packages** for macOS (Apple silicon and Intel), Windows (x64 and ARM64) and Linux (x86_64 and
  ARM64).

## Not implemented

- MIDI, VST and ReWire. OpenRB-F38 is a standalone application only, with no MIDI input or sync.
- Mod themes: a mod changes the drum sounds, not the look of the panel.
- The rest of the original's Edit menu functions on patterns (clear, shift, randomize and the
  like; copy and paste are there), and undo.
- The original's preferences and its Windows menu.
- Export to AIFF (use WAV, FLAC or Ogg).

## Editors

Songs open as in the original, and these windows edit them in more detail. They show what plays
as the song plays, and none of them changes the file format: a song edited here is still a
ReBirth song.

<p align="center">
  <img src="assets/readme/tracker.webp" width="720"
    alt="ORB-TKR, the tracker view: a row per sixteenth with notes and drum hits">
</p>

- **Piano roll (TB-303 I and II):** Edit > Edit Notes, or right-click a 303's keys or step
  buttons. The 16 steps of a pattern across the 37 notes from C1 to C4, with slide, accent and
  octave up/down, in Reason-style red notes; long slides join into one bar.
- **Step editor (TR-808 and TR-909):** Edit > Edit Steps. One row per instrument and the accent
  row, 16 steps, flams on the 909.
- **Pattern arrangement (song mode):** right-click a pattern button. A timeline of colored blocks
  per bar shows which pattern plays where. Drag on it to paint a pattern over bars, resize a block
  (the blocks after it move with it), or pick another pattern for a whole run from its menu.
  While playing, the playhead crosses the visible bars and the view turns the page at the end.
  Edit > All Patterns shows the four machines together.
- **Automation (song mode):** right-click any knob, fader or switch to see and draw its recorded
  movement as a curve, and clear a range. Ctrl/Cmd+right-click, or Edit > All Automation, shows
  every automated control. Middle-click a control resets its automation in the bar
  (Ctrl/Cmd+middle-click: in the whole song).
- **ORB-TKR** (the ORB-TKR button in the menu bar): the whole song as a tracker. Rows are
  sixteenths; each 303 has a pattern and a note/accent/slide column, each drum machine a pattern
  column and one channel per instrument, and in Song view every recorded controller has its own
  track. Notes and values go in from the keyboard in the classic tracker layout.
  - Song mode and Pattern mode buttons, with their LED: they are the panel's MODE switch, so the
    view always matches the transport's mode. Each section's head has a green LED, lit while its
    pattern section is on.
  - Pages of 4, 8 or 16 bars, and Follow, which keeps the playing row in sight.
  - Compact narrows empty channels; Hide unused leaves them out.
  - VU meters per channel, on a dB scale: ten segments from -36 dB (-36, -30, -24, -18, -12,
    -9, -6, -3, -1, 0), green, yellow from -9 dB, orange from -3 dB and red at the clip. A thin
    mark holds the highest level for 1 s, then falls. PEAK (the default) rises at once and falls
    at 20 dB per second; AVG is a 300 ms average of the channel's meter (not a true RMS). The
    choice is kept in `ui.toml` as `tracker_vu_mode`. A machine that is off, or whose mixer
    channel is muted or at level 0, lights nothing, and stopping clears the meters.
  - Seven-segment displays like the panel's: the song position, the position to the tick with
    the time (h:mm:ss:ms) beside it and the tempo. The song position and the loop start and
    loop length displays have the panel's arrows (the same widgets: the loop's start keeps its
    length, the length is at least a bar, held arrows repeat; off in Pattern mode), and the
    panel's Loop lever with its LED sits at their right; a change shows in both windows and
    marks the song modified.
  - The transport buttons, and Maximize and Full screen (Esc leaves it).
  - ZOOM (`- 1.00x +` at the end of the toolbar, or Ctrl + mouse wheel over the window): the
    displays and the grid from 0.75x to 1.5x in steps of 0.25, the Master Rack's range; a click
    on the value goes back to 1x. The text is drawn at its size on the screen, so it stays sharp,
    and the zoom is kept in `ui.toml` as `tracker_zoom`.

## The Master Rack

The Master Rack (the Master Rack button in the menu bar, or right-click the master fader) is a
19" modular mastering rack after ReBirth's output. It is in bypass until you turn it on, and then
the original engine's sound is untouched: the rack processes the finished stereo mix. Each machine
also has a clean stereo output of its own there; plug a cable into it and that machine leaves the
mix.

<p align="center">
  <img src="assets/readme/rack.webp" width="640"
    alt="The Master Rack: MASTER IN, the plates of the 303 A, 303 B, 808 and 909, a MIXER">
  <br>
  <img src="assets/readme/rack-back.webp" width="480"
    alt="Back of the Master Rack: the clean outputs of the four machines cabled into a MIXER">
</p>

- **The modules:**
  - ORB-EQ1: a 6-band parametric EQ whose bands act on stereo, mid or side, with a draggable
    curve, high- and low-pass filters and Sub Clean (a 20–40 Hz high-pass);
  - stereo width with bass mono, ORB-Vinyl (wow, flutter, crackle, hiss, rumble and four
    cartridges), the F38-BCSH bitcrusher, the ORB-Rotary rotary speaker and tape saturation;
  - the ORB-VCA200 VCA bus compressor, the ORB-ClassComp compressor (its sidechain can listen to
    the mix, the 808, the 909 or any cable) and the ORB-LIMAX true-peak limiter;
  - ORB-LFO2000, two LFOs that move other controls through CV cables;
  - a splitter and a 4-channel mixer, for parallel paths.
- **Build your own chain:** MODULES opens a column to drag modules from into the rack, with up to
  4 copies of each and 24 in all. Drag a module by its title to move it; drag it back to the
  column, or right-click its title > Remove, to take it out. A new or moved module cables
  itself into the chain where you drop it, and a line and a short text show where before you
  let go.
- **The back of the rack** (Tab, or FLIP RACK): drag from jack to jack to patch audio and CV
  cables. Right-click a cable to choose its color, or a jack to disconnect it. Every CV input has a trim knob, and MASTER IN also
  has the 808 and 909 buses as audio outputs. The small arrows at the top of a module's
  plate move it up or down and leave its cables where they are.
- **ORB-METER 9700:** input and output peaks, gain reduction, short-term and momentary loudness
  (LUFS) and phase correlation.
- **Presets:** factory presets, and `.rbr` files with the whole rack. Saving a song also writes
  `SONG.rbr` beside `SONG.rbs`, which itself never changes, with the rack on or in bypass (a song
  that never used the rack gets none); opening the song loads it again. Load .rbr... and
  Save .rbr... keep presets anywhere.
- **Export:** with the rack on, File > Export Loop as Audio File renders through it, and a WAV can
  be 24-bit at 44.1 or 48 kHz.
- **Its own look:** SKIN changes the finish and ZOOM the size, from 0.75x to 1.5x.

Every module and its controls are described in [The Master Rack](docs/rack/README.md). The design
notes are in [docs/master_rack.md](docs/master_rack.md) (in Spanish).

## Songs written by an AI

A song can be written as JSON, in the `.orb.json` format: the two 303s, the drums, the mixer and
effects, the arrangement and the automation (not the Master Rack). OpenRB-F38 talks to no AI
itself; you carry the text to the one you like.

<p align="center">
  <img src="assets/readme/ai-song.webp" width="420"
    alt="The AI Song window: your idea, Generate and Copy, the AI's answer and Import">
</p>

1. File > AI Song..., write your idea and press Generate, then Copy.
2. Paste the prompt into the AI, and its answer into the window. Press Import: a valid answer
   opens as a new song.
3. If there are errors, Copy correction for the AI gives the text that asks it to fix them.

File > Open also takes a `NAME.orb.json`. In the terminal, `orb song prompt`, `check`, `import`
and `export` do the same. An unedited export of a ReBirth 2.x `.rbs` imports back byte for
byte when the file is canonical, as every shipped and corpus song is. See
[docs/ai_song_format.md](docs/ai_song_format.md) and the [examples](tests/ai_song/).

## Quick start

1. **Download** the package for your system and CPU from
   [Releases](https://github.com/deenbee/OpenRB-338/releases):

   | System | File |
   |---|---|
   | macOS, Apple silicon | `OpenRB-F38-<version>-aarch64-apple-darwin.dmg` |
   | macOS, Intel | `OpenRB-F38-<version>-x86_64-apple-darwin.dmg` |
   | Windows, x64 | `OpenRB-F38-<version>-x64-setup.exe` |
   | Windows, ARM64 | `OpenRB-F38-<version>-arm64-setup.exe` |
   | Linux, x86_64 | `OpenRB-F38-<version>-x86_64.AppImage` |
   | Linux, ARM64 | `OpenRB-F38-<version>-aarch64.AppImage` |

   Plain archives (`.tar.gz`, or `.zip` on Windows) with the two binaries are there too, and on
   Windows the bare program, `OpenRB-F38-<version>-<x64|arm64>.exe`, to run without installing.
   `SHA256SUMS.txt` lists every file's checksum.
   The Linux `.tar.gz` also holds an icon and a `.desktop` file; its `README.txt` shows how to add
   a menu entry.

2. **Install it.**
   - macOS: open the `.dmg` and drag OpenRB-F38 to Applications.
   - Windows: run the installer. It can add `orb` to the PATH.
   - Linux: make the AppImage executable (`chmod +x OpenRB-F38-*.AppImage`).
     It holds its own icon and menu entry: for a menu item, open it with an AppImage tool such
     as Gear Lever or AppImageLauncher.

3. **Optionally, get songs and mods:** download the
   [song collection](https://github.com/pingw33n/rb-songs) and the
   [mod collection](https://github.com/pingw33n/rb-mods), and unpack them anywhere.

4. **Run OpenRB-F38.** The binaries are not signed, so the first start needs your permission:
   - **macOS:** the first launch is refused. Open System Settings > Privacy & Security, click
     "Open Anyway" next to OpenRB-F38, and confirm. On macOS 14 and older, right-click the app >
     Open > Open works too. Or, in Terminal: `xattr -dr com.apple.quarantine
     /Applications/OpenRB-F38.app`.
   - **Windows:** SmartScreen says "Windows protected your PC". Click "More info", then
     "Run anyway". If v2026.1103.0917 exits silently at start on a PC with an Intel GPU (a
     crash in Intel's Vulkan driver), set the environment variable `WGPU_BACKEND=dx12` (for
     example `set WGPU_BACKEND=dx12` in `cmd`, then start `OpenRB-F38.exe`); newer releases
     use DX12 on Windows by default.
   - **Linux:** nothing more. If the AppImage does not start because FUSE is missing, install
     `libfuse2` or run it with `--appimage-extract-and-run`.

5. **Point it at your songs and mods.**
   - **Songs:** File > Open... opens the file browser. Go to the folder of your songs and click
     "Use as songs folder", so the browser starts there next time. Then open a song (`.rbs`).
   - **Mods:** Mods > Choose file... opens the browser on mods. Go to your mods folder and click
     "Use as mods folder". The Mods menu then lists every mod in it, and a song finds its mod
     there by name. Mods must be recrypted to load (see below); the mods of the mod collection
     already are.

6. **Play:** press Play, or Space.

## Making mods work in OpenRB-F38

The mods of the [mod collection](https://github.com/pingw33n/rb-mods) already work: open them
as they are.

Other mods need one step first. A ReBirth mod's samples are encrypted with a key that ReBirth
reads from `RB20FUL.DAT`, a file on the ReBirth CD. Instead of making you keep that file around,
OpenRB-F38 carries the small part of the key that mods use, and needs mods re-encrypted with that
part. `orb mod recrypt` does this:

```sh
# one mod
orb mod recrypt --rb20ful RB20FUL.DAT MyMod.rbm -o MyMod-recrypted.rbm

# every mod of a folder, into another folder
orb mod recrypt --rb20ful RB20FUL.DAT ~/Mods -o ~/Mods-recrypted

# the key read straight from the ReBirth CD image
orb mod recrypt --iso "ReBirth.iso" ~/Mods -o ~/Mods-recrypted
```

Recrypting changes nothing else in the mod: its samples, panel pictures and text stay as they
were. The recrypted file is still a complete mod, and the original ReBirth opens it as before.
`RB20FUL.DAT` must be the one of the 2001 reissue CD (its checksum is checked). A mod that is
already recrypted is only checked and copied.

## Building

See [docs/building.md](docs/building.md).

## License

OpenRB-F38 is free software under the [GNU General Public License v3.0](LICENSE) (GPL-3.0-only).
Copyright (C) 2026 the OpenRB-F38 authors.

ReBirth RB-338 is a trademark of Propellerhead Software (now Reason Studios). OpenRB-F38 is not
affiliated with or endorsed by them. The built-in standard kit (`assets/Standard.rbm`) holds
ReBirth's own drum samples and panel pictures. See [assets/README.md](assets/README.md). The
panel's labels are outlines of the Inter typeface (SIL Open Font License 1.1,
[crates/orb-ui-art/fonts/LICENSE.txt](crates/orb-ui-art/fonts/LICENSE.txt)).
