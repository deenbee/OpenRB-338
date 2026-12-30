# The Master Rack

The Master Rack of OpenRB-F38 is a modular mastering rack on the stereo output, after ReBirth's
own mixer and effects. This page describes it and every module in it.

- [How the rack works](#how-the-rack-works)
- [The modules](#the-modules)
- [Make your own module](#make-your-own-module)

## How the rack works

**Open it** with the Master Rack button in the menu bar, or right-click the master fader.

**Bypass.** The rack starts in bypass (POWER BYPASS, on the top plate): you hear ReBirth's sound
untouched, bit for bit. Switch POWER on to run the finished mix through the rack. Once POWER is
on, the settings you start with already change the sound: they cut the deepest bass, make the
bass mono, and saturate, compress and limit a little.

**The signal** goes from MASTER IN at the top, through the modules, to MASTER OUT at the bottom.
The ACTIVE switch of a module takes it in or out of the sound.

**Presets and files.** PRESET holds factory racks: Default (Bypass: classic ReBirth), Console
Glue (TG style), Acid Club Punch, 90s Warehouse Rave, Wide & Loud (Club), Clean & Transparent
Master and Warm Analog Tape. Choosing one replaces the whole rack. Keep in list holds your own
rack until you close the program; Save .rbr... and Load .rbr... keep it in a file. Saving a song
also writes `SONG.rbr` beside it (not for a song that never used the rack), and opening the song
loads it again. With POWER on, File > Export Loop as Audio File renders through the rack.

**Add, move, remove.** MODULES opens a column: drag a module from it into the rack, up to 4
copies of each and 24 in all. Drag a module by its title to move it. To remove it, drag it back to
the column, or right-click its title > Remove. A new or moved module cables itself into the
chain where you drop it: into the cable that leaves the module above, or else into the cable
that feeds the module below, or else into the free ports. While you hold it, a line shows the
place, the card under the pointer says what comes before and after it (for example
`ORB-EQ1 > new > STEREO`), and on the back the cable that will be opened lights up.

**The back.** Press Tab, or FLIP RACK, to turn the rack around.

- **DOCUMENTATION**, on the top plate, opens this page in your browser.
- **Arrows:** the two small arrows at the top of each module move it one place up or down. They
  leave every cable where it is, so the sound does not change.
- **Sides:** on every module the audio inputs are at the left and the outputs at the right.
- **Audio cables:** drag from jack to jack. One cable per port; a cable that would make a loop is
  refused (the jack shows a red ring). Right-click a jack > Disconnect.
- **Cable colors:** right-click any cable (or a jack with one) and pick one of eight colors;
  Automatic goes back to the usual color. The same menu has Disconnect. The color is saved with
  the rack.
- **CV cables** (thinner) let ORB-LFO2000 turn other controls. Drag from one of its outputs to a
  jack in a module's CV INPUT strip (MASTER IN has no strip: its TRIM and PAD jacks are beside
  its AUDIO IN). Every control of a module has such a jack, under its own short label (the "Jack on
  the back" column below). Each jack has a trim knob, -100 to +100 %
  (+50 % at first): how far the signal moves the control, and in which direction. A switch flips
  while the signal is strong enough; a selector steps through its positions.

**Knobs.** Drag up or down (Shift: fine) or use the mouse wheel. Double-click resets a knob. A
knob that a CV cable moves shows a turquoise ring with its value of the moment.

**Looks.** SKIN changes the finish and the knobs (three of them), ZOOM the size (0.75x to 1.5x),
CABLES ANIM stops or starts the swinging of the cables.

## The modules

In the tables, **Default** is the setting of a module you have just added.

- Fixed: [MASTER IN](#master-in), [303 A, 303 B, 808 and 909](#303-a-303-b-808-and-909),
  [ORB-METER 9700](#orb-meter-9700), [MASTER OUT](#master-out)
- Tone and space: [ORB-EQ1](#orb-eq1), [STEREO](#stereo), [ORB-Vinyl](#orb-vinyl),
  [F38-BCSH](#f38-bcsh), [ORB-Rotary](#orb-rotary), [SATURATION](#saturation)
- Level: [ORB-VCA200](#orb-vca200), [ORB-ClassComp](#orb-classcomp), [ORB-LIMAX](#orb-limax)
- Routing and movement: [ORB-LFO2000](#orb-lfo2000), [SPLITTER](#splitter), [MIXER](#mixer)

### MASTER IN

Where ReBirth's mix enters the rack. Fixed at the top; its TRIM is a horizontal slider, and the PAD
switch is at the right end of the plate.

| Control | Jack on the back | Range | Default | What it does |
|---|---|---|---|---|
| TRIM | TRIM | -24 dB to +3 dB | 0 dB | Turns the level going into the rack down or up. |
| PAD -10 dB | PAD | off, on | off | Takes a further 10 dB off the level going into the rack, on top of TRIM. |

- **Audio:** MIX OUT (the song, after TRIM and PAD), 808 KEY OUT and 909 KEY OUT (each drum
  machine's channel alone, neither trimmed nor padded).
- **Use:** turn TRIM down, or switch PAD on, if the rest of the rack is hit too hard; PAD keeps
  TRIM where it is, so switching it off brings the level back. Patch 808 KEY OUT into a module
  to treat the 808 on its own, in parallel with the mix.

### 303 A, 303 B, 808 and 909

<p align="center">
  <img src="machines.webp" width="720"
    alt="The four machine plates, the 808 on DIRECT and the others on MASTER">
</p>

One plate for each of ReBirth's machines, always there, under MASTER IN. Each has the machine's own
stereo output on the back, without its distortion, PCF, compressor and delay. The outputs come
without a cable: until you plug one, nothing changes.

| On the plate | What it does |
|---|---|
| MASTER / DIRECT | The light says where the machine is: MASTER (green), in ReBirth's mix with its effects; DIRECT (red), out of the mix, clean on its own cable. |
| LEVEL | The machine's level fader in ReBirth's mixer, 0 to 127. |
| PAN | The machine's pan knob in ReBirth's mixer, from L 64 through C to R 63. |
| Meter | The machine's level meter in ReBirth's mixer. |

- **LEVEL and PAN are the panel's.** Move either one and the other moves with it. The song's
  automation moves both, and a move here is recorded as one on the panel is. They work with POWER
  in bypass too. They belong to the song, not to the rack: they are not in the `.rbr`, and they have
  no jack on the back.
- **Their automation** is the panel's too. With Options > Show Automated Controls on, a LEVEL or PAN
  that the song automates has the green frame. Right-click one to open its automation curve;
  Ctrl/Cmd+right-click shows all the automation of the song. In song mode, middle-click clears the
  control's automation in the current bar, and Ctrl/Cmd+middle-click in the whole song.
- **Audio:** AUDIO OUT, the machine alone, through its level, pan and mute and ReBirth's master
  level. ReBirth's master compressor and MASTER IN's TRIM and PAD act on the mix only.
- **Plug a cable** into an AUDIO OUT and that machine, only that one, leaves MASTER IN's MIX OUT with
  its effects. Pull the cable and it goes back. With all four plugged, MIX OUT is silent. With POWER
  in bypass you hear the whole classic mix, whatever is plugged. The exception: a cable that leads
  only to a KEY IN of [ORB-ClassComp](#orb-classcomp) leaves the machine in the mix.
- **A cable that does not lead to MASTER OUT** makes the machine silent; the light's tooltip says so.
- 808 KEY OUT, 909 KEY OUT and the KEY of ORB-ClassComp go on as before: they carry the drum
  machine after its effects, in the mix or out of it.
- **Example, the four machines into a [MIXER](#mixer):** drag a MIXER from MODULES to just under the
  909 plate. Turn the rack around and right-click the MIXER's IN 1 > Disconnect. Drag a cable from each
  machine's AUDIO OUT to IN 1, IN 2, IN 3 and IN 4. You now mix the clean machines with the MIXER's
  LEVEL and PAN, and the rest of the rack works on that mix. To treat one machine alone, put a module
  on its cable: machine > module > MIXER.
- Each plate looks like its machine's part of the standard panel, whatever SKIN says.

### ORB-METER 9700

The meters, under the top plate. No CV, and their cable on the back is fixed: you cannot patch
it.

It shows input and output peaks, how much the compressor (COMP) and the limiter (LIMIT) turn the
level down, the phase correlation (PHASE: left is out of phase, right is mono) and the loudness in
LUFS, momentary and short-term. VIEW shows IN, OUT or ALL.

### MASTER OUT

The end of the rack, fixed at the bottom: what you hear and what is exported. It has no controls.
You patch one input, AUDIO IN; its outputs, to your speakers and the meters, are fixed. With POWER
on and no cable into AUDIO IN, you hear silence.

### ORB-EQ1

<p align="center">
  <img src="eq.webp" width="720"
    alt="ORB-EQ1: the curve with its six points, the band buttons, Sub Clean, cuts and OUTPUT">
</p>

A 6-band parametric equalizer: a low shelf (band 1), four bells (bands 2 to 5) and a high shelf
(band 6), with a low cut, a high cut and Sub Clean, which removes the rumble below what you can
hear. Each band can work on the whole stereo signal, only the center (MID) or only the sides
(SIDE). Drag a numbered point on the graph to set a band's frequency and gain; double-click it to
set its gain to 0. Click a band's button to get its knobs, headed LOW SHELF, BELL 1 to BELL 4 or
HIGH SHELF.

| Control | Jack on the back | Range | Default | What it does |
|---|---|---|---|---|
| ACTIVE | ON | off, on | on | Switches the bands, cuts and OUTPUT. Sub Clean has its own switch. |
| SUB CLEAN | SUB ON | off, on | on | Removes the deepest bass, even with ACTIVE off. |
| CUTOFF | SUB CUTOFF | 20 Hz to 40 Hz | 25 Hz | Below this Sub Clean removes the bass. |
| LOW CUT | LC ON | off, on | off | Switches the low cut. |
| FREQ | LC FREQ | 20 Hz to 400 Hz | 20 Hz | Below this the low cut thins the sound out. |
| 12 dB / 24 dB | LC 24DB | 12 dB, 24 dB | 12 dB | How steeply the low cut falls. |
| HIGH CUT | HC ON | off, on | off | Switches the high cut. |
| FREQ | HC FREQ | 3 kHz to 20 kHz | 20 kHz | Above this the high cut darkens the sound. |
| 12 dB / 24 dB | HC 24DB | 12 dB, 24 dB | 12 dB | How steeply the high cut falls. |
| ON | B1–B6 ON | off, on | on | Switches one band. |
| FREQ | B1–B6 FREQ | 20 Hz to 20 kHz | 80 Hz / 250 Hz / 900 Hz / 3 kHz / 6.5 kHz / 11 kHz | Where the band works. |
| GAIN | B1–B6 GAIN | -12 dB to +12 dB | 0 dB | Boosts or cuts there. |
| Q | B1–B6 Q | 0.3 to 10 | 0.71 / 1 / 1 / 1 / 1 / 0.71 | Narrow (high) or broad (low). |
| WORKS ON | B1–B6 M/S | STEREO, MID, SIDE | STEREO | The whole signal, the center or the sides. |
| OUTPUT | OUTPUT | -12 dB to +12 dB | 0 dB | Level after the equalizer. |

- **Reset:** double-clicking a band's FREQ or Q knob sets that band's default, above.
- **Audio:** AUDIO IN, AUDIO OUT.
- **CV:** every control in the table.
- **Presets** (EQ PRESET, the equalizer only): Flat, Smile (Loudness), Warm Low End, Air &
  Sparkle, Acid Bite (303), 808 Sub Boom, 909 Punch, Mud Cleanup, Wide Top (Mid/Side), Dark Tape,
  Lo-Fi Radio, Telephone.
- **Uses:** a narrow cut around 300 Hz to clear mud; an LFO on a band's FREQ for a slow sweep.

### STEREO

How wide the mix is, and a mono bass.

<p align="center">
  <img src="stereo-vinyl.webp" width="720"
    alt="The STEREO module, and ORB-Vinyl with its record, cartridge buttons and knobs">
</p>

| Control | Jack on the back | Range | Default | What it does |
|---|---|---|---|---|
| ACTIVE | ON | off, on | on | Puts the module in the sound. |
| WIDTH | WIDTH | 0 % to 200 % | 100 % | 0 % is mono, 100 % is unchanged, 200 % is twice as wide. |
| BASS MONO | MONO ON | off, on | on | Keeps the low end in the center. |
| FREQ | MONO FREQ | 60 Hz to 200 Hz | 100 Hz | Everything below this is mono. |

- **Audio:** AUDIO IN, AUDIO OUT.
- **CV:** every control in the table.
- **Uses:** a solid, centered kick and bass for a club system; a touch over 100 % WIDTH to open up
  the hats.

### ORB-Vinyl

The song played from a record: pitch that drifts, crackle, hiss, rumble and the color of the
needle's cartridge. The record turns and makes noise only while the song plays.

| Control | Jack on the back | Range | Default | What it does |
|---|---|---|---|---|
| ACTIVE | ON | off, on | off | Puts the record player in the sound. |
| CARTRIDGE | CARTRIDGE | MM, MC, CERAMIC, SHELLAC 78 | MM | Warm; detailed and airy; a small portable player; an old, narrow, noisy disc. |
| RPM | 45 RPM | 33, 45 | 33 | How fast the record turns, and so how fast WOW goes. |
| CRACKLE | CRACKLE | 0 % to 100 % | 40 % | How loud the clicks are. |
| DENSITY | DENSITY | 0 % to 100 % | 40 % | How many clicks there are. |
| HISS | HISS | 0 % to 100 % | 25 % | Surface hiss. |
| RUMBLE | RUMBLE | 0 % to 100 % | 20 % | The low noise of the motor. |
| WOW | WOW | 0 % to 100 % | 35 % | Slow pitch sway, once per turn. |
| FLUTTER | FLUTTER | 0 % to 100 % | 30 % | Fast pitch shiver. |
| WEAR | WEAR | 0 % to 100 % | 20 % | An older record: more noise, duller highs, more shiver and grit. |
| MIX | MIX | 0 % to 100 % | 100 % | Original sound against record sound. |

- **Audio:** AUDIO IN, AUDIO OUT.
- **CV:** every control in the table.
- **Presets** (VINYL PRESET, this module only): Default, Clean Pressing, Dusty Crate, Lo-Fi Beats,
  Warped Record, Portable Player, Shellac 78, Worn Out, Crackle Only.
- **Uses:** a lo-fi intro that opens up when you switch it off; crackle alone under a break.

### F38-BCSH

A bitcrusher: it makes the sound grainy by lowering its sample rate and its resolution.

| Control | Jack on the back | Range | Default | What it does |
|---|---|---|---|---|
| ACTIVE | ON | off, on | off | Puts the crusher in the sound. |
| RATE | RATE | 44.1 kHz to 1 kHz | 11.7 kHz | Lower is more metallic and aliased. |
| BITS | BITS | 1 to 16 | 8 | Fewer bits, more gritty distortion. |
| Bitcrush / High Crush / Sine Crush | MODE | Bitcrush, High Crush, Sine Crush | Bitcrush | Hard crush; crush that leaves the bass clean; a softer, rounder crush. |
| MIX | MIX | 0 % to 100 % | 50 % | Clean sound against crushed sound. |
| LEVEL | LEVEL | -24 dB to +6 dB | 0 dB | Level out of the module (a fader). |

- **Audio:** AUDIO IN, AUDIO OUT.
- **CV:** every control in the table.
- **Uses:** High Crush for dirty hats over a clean kick; an LFO on RATE for a moving, broken
  sound.

### ORB-Rotary

<p align="center">
  <img src="rotary.webp" width="720"
    alt="ORB-Rotary: the rotors, the speed lever, STOP, AUTO and the two black panels">
</p>

A rotary speaker: a horn for the highs and a drum for the lows, turning in front of two
microphones, after a tube preamp. The rotors take a while to change speed.

| Control | Jack on the back | Range | Default | What it does |
|---|---|---|---|---|
| ACTIVE | ON | off, on | off | Puts the speaker in the sound. |
| SLOW TRIM | SLOW TRIM | -90 % to +41 % | 0 % | Changes the slow speed. |
| SLOW / FAST | FAST | SLOW, FAST | SLOW | The speed lever. |
| FAST TRIM | FAST TRIM | -90 % to +41 % | 0 % | Changes the fast speed. |
| STOP | STOP | off, on | off | The rotors coast to a halt. |
| AUTO | AUTO | OFF, 5 s to 30 s | OFF | Changes between SLOW and FAST by itself, about this often. |
| DRIVE | DRIVE | 0 % to 100 % | 20 % | How hard the preamp is pushed. |
| CRUNCH / SMOOTH | CRUNCH | SMOOTH, CRUNCH | SMOOTH | A round or a rougher overdrive. |
| X-OVER FREQ | X-OVER | 200 Hz to 2 kHz | 800 Hz | Where the drum ends and the horn begins. |
| ACCEL TRIM | ACCEL | 0 % to 100 % | 50 % | How quickly the rotors change speed. |
| DOPPLER | DOPPLER | 0 % to 100 % | 50 % | How much the pitch bends as they turn. |
| BLEND | BLEND | DRUM 100 % to HORN 100 % | BOTH | Balance of the lows (drum) and the highs (horn). |
| MIC DIST | MIC DIST | 0 % to 100 % | 40 % | Close: the level swells more and the stereo is wider. Far: gentler and narrower. |
| DRY / WET | DRY/WET | 0 % to 100 % | 100 % | Original sound against the speaker. |
| VOLUME | VOLUME | -24 dB to +12 dB | 0 dB | Level out of the module. |

- **Audio:** AUDIO IN, AUDIO OUT.
- **CV:** every control in the table. With AUTO on, AUTO works the lever.
- **Uses:** slow for a wide shimmer on a pad-like acid line; switch to FAST for a build-up.

### SATURATION

The plate reads SATURATION (TAPE / TRANSFORMER). It adds the harmonics of tape and transformers,
without making the song louder.

| Control | Jack on the back | Range | Default | What it does |
|---|---|---|---|---|
| ACTIVE | ON | off, on | on | Puts the saturation in the sound. |
| DRIVE | DRIVE | 0 to 10 | 2 | How much color and distortion. |
| WARMTH | WARMTH | 0 % to 100 % | 70 % | Higher is warmer, lower is brighter. |
| MIX | MIX | 0 % to 100 % | 50 % | Clean sound against saturated sound. |

- **Audio:** AUDIO IN, AUDIO OUT.
- **CV:** every control in the table.
- **Uses:** a little DRIVE to thicken the drums; MIX low with DRIVE high for dirt that stays
  clear.

### ORB-VCA200

The plate reads ORB-VCA200 (VCA BUS COMPRESSOR). It evens out the level and glues the mix
together. Beside SC FREQ, the GAIN REDUCTION row of lights shows how much it turns the level
down: 1 dB a light, from the right to the left, up to 15 dB. It is dark with ACTIVE off or the
rack in bypass.

<p align="center">
  <img src="compressors.webp" width="720"
    alt="ORB-VCA200 with its gain reduction lights and, under it, ORB-ClassComp">
</p>

| Control | Jack on the back | Range | Default | What it does |
|---|---|---|---|---|
| ACTIVE | ON | off, on | on | Puts the compressor in the sound. |
| THRESHOLD | THRESHOLD | -30 dB to 0 dB | -12 dB | Louder than this gets turned down. |
| RATIO | RATIO | 1:1 to 10:1 | 2:1 | How strongly. |
| ATTACK | ATTACK | 0.1 ms to 100 ms | 10 ms | Longer lets the punch through. |
| RELEASE | RELEASE | 20 ms to 1500 ms | 200 ms | How fast the level comes back. |
| AUTO RELEASE | AUTO REL | off, on | off | The release follows the music (RELEASE is locked). |
| KNEE | KNEE | 0 dB to 12 dB | 6 dB | 0 is a hard start, higher a gentle one. |
| MAKE-UP | MAKE-UP | 0 dB to 15 dB | 2 dB | Gives back the lost level. |
| MIX | MIX | 0 % to 100 % | 100 % | Below 100 %, parallel compression. |
| SIDECHAIN HPF | SC HPF | off, on | on | Keeps the bass from making the mix pump. |
| SC FREQ | SC FREQ | 20 Hz to 300 Hz | 90 Hz | Below this the compressor is deaf, with SIDECHAIN HPF on. |

- **Audio:** AUDIO IN, AUDIO OUT.
- **CV:** every control in the table.
- **Uses:** slow ATTACK and 2:1 for glue; MIX at 50 % with a high RATIO for weight that keeps the
  hits.

### ORB-ClassComp

A second stereo compressor that can listen to a drum machine while it compresses the mix.

| Control | Jack on the back | Range | Default | What it does |
|---|---|---|---|---|
| ACTIVE | ON | off, on | off | Puts the compressor in the sound. |
| INPUT GAIN | INPUT | -12 dB to +12 dB | 0 dB | Level into the compressor. |
| THRESHOLD | THRESHOLD | -36 dB to 0 dB | -12 dB | Louder than this gets turned down. |
| SOFT KNEE | SOFT KNEE | off, on | on | A gentle start of the compression. |
| RATIO | RATIO | 1:1 to ∞:1 | 4:1 | How strongly; at ∞:1 it is a limiter. |
| SIDECHAIN | KEY | MIX, 808, 909, IN | MIX | What it listens to: the song, the TR-808, the TR-909 or the cable in KEY IN. |
| HPF | KEY HPF | off, on | off | It does not hear the bass of what it listens to. |
| SOLO | SOLO | off, on | off | You hear what it listens to. |
| ATTACK | ATTACK | 0.1 ms to 100 ms | 10 ms | Longer lets the punch through. |
| RELEASE | RELEASE | 10 ms to 1000 ms | 200 ms | How fast the level comes back. |
| ADAPT | ADAPT | off, on | off | Quicker after a hit, slower under steady compression. |
| OUTPUT GAIN | OUTPUT | -12 dB to +24 dB | 0 dB | Level out of the module. |

- **Audio:** AUDIO IN, KEY IN, AUDIO OUT. The 808 and 909 sidechain needs no cable.
- **KEY IN** takes a cable from any AUDIO OUT, or from MASTER IN's KEY OUTs. The compressor
  listens to it and does not play it (SOLO lets you hear it). Plugging it turns SIDECHAIN to IN,
  pulling it turns SIDECHAIN back to where it was, and you can turn it by hand meanwhile. On IN
  without a cable the plate says NO CABLE: the compressor hears nothing and does not compress.
- **A machine whose cable leads only to a KEY IN stays in the mix**, its light on MASTER. That is so
  through other modules too: 909 > ORB-EQ1 > KEY IN lets the compressor hear only a part of the
  909. If the cable leads to an audio input too, by a [SPLITTER](#splitter), the machine is on
  DIRECT.
- **CV:** every control in the table. The CV of KEY moves over MIX, 808 and 909, and does nothing
  while SIDECHAIN is on IN.
- **Uses:** SIDECHAIN on 909 for the pumping of the mix under the kick.
- **Example, a 303 that drives the mix:** turn the rack around and drag a cable from 303 A's
  AUDIO OUT to ORB-ClassComp's KEY IN. Switch the compressor on, RATIO at 4:1, and turn THRESHOLD
  down until the GAIN lights move with the 303's notes. The mix, with the 303 in it, now ducks at
  each note. Do the same from the 808's AUDIO OUT to duck under the 808 as its clean output sounds:
  with its level and mute from the panel, and without its effects, unlike SIDECHAIN on 808.

### ORB-LIMAX

<p align="center">
  <img src="limiter-splitter.webp" width="720"
    alt="ORB-LIMAX with its output meter, and the SPLITTER under it">
</p>

A limiter and maximizer: it makes the song louder and keeps the peaks under a ceiling. It is
usually the last module. It delays the sound by 1.5 ms (export makes up for it).

| Control | Jack on the back | Range | Default | What it does |
|---|---|---|---|---|
| ACTIVE | ON | off, on | on | Puts the limiter in the sound. |
| BOOST | BOOST | 0 dB to 12 dB | 0 dB | Pushes the level into the ceiling: louder. |
| CEILING | CEILING | -3 dBTP to -0.1 dBTP | -0.1 dBTP | The peaks never pass this. |
| RELEASE | RELEASE | 10 ms to 200 ms | 50 ms | How fast it lets go after a peak. |
| TRUE PEAK | TRUE PEAK | off, on | on | Also catches the peaks between samples. |
| SOFT CLIP | SOFT CLIP | off, on | off | Rounds off the peaks before limiting: warmer and denser. |
| AMOUNT | CLIP AMT | 0 % to 100 % | 50 % | How much of the peaks SOFT CLIP rounds. |

The meter has a PEAK and a VU mode; they change only what you see.

- **Audio:** AUDIO IN, AUDIO OUT.
- **CV:** every control in the table.
- **Uses:** a few dB of BOOST for a loud master; SOFT CLIP to get there with less pumping.

### ORB-LFO2000

Two slow oscillators that turn other controls for you, through CV cables. It makes no sound, so
where it sits in the rack does not matter. Both LFOs are on, in the one you start with and in
one you add, but they change nothing until you plug a cable from one of their outputs. A rack
file saved with an LFO off keeps it off.

It has a look of its own, an analog modular synthesizer's: brushed aluminum, black fluted knobs
and red lamps. Every copy looks the same, whatever SKIN says. A knob that a cable moves has a
dark teal ring from its own position to the value it has now.

<p align="center">
  <img src="lfo.webp" width="720"
    alt="ORB-LFO2000: LFO 1 and LFO 2 with their waveforms, the 2>1 RATE knob between them">
</p>

| Control | Jack on the back | Range | Default | What it does |
|---|---|---|---|---|
| ON | 1 ON, 2 ON | off, on | on | Switches LFO 1 or LFO 2. |
| SYNC | 1 SYNC, 2 SYNC | off, on | off | Follow the song's tempo and position. |
| RATE | 1 RATE, 2 RATE | 0.01 Hz to 30 Hz | 1 Hz | Speed, with SYNC off. |
| RATE (with SYNC) | 1 DIV, 2 DIV | 4 BARS. to 1/32 T | 1/4 | Length of one cycle, with SYNC on. |
| Waveform | 1 WAVE, 2 WAVE | SINE, TRIANGLE, SAW UP, SAW DOWN, SQUARE, RANDOM STEP, RANDOM SMOOTH | SINE | The shape of the movement. |
| LEVEL | 1 LEVEL, 2 LEVEL | 0 % to 100 % | 100 % | How big the movement is. |
| PHASE | 1 PHASE, 2 PHASE | 0 deg to 360 deg | 0 deg | Where the cycle starts. |
| SHUFFLE | 1 SHUFFLE, 2 SHUFFLE | 0 % to 75 % | 0 % | Every other cycle longer, the next shorter. |
| LAG | 1 LAG, 2 LAG | 0 % to 100 % | 0 % | Smooths the steps and corners. |
| 2>1 RATE | 2>1 RATE | -100 % to +100 % | 0 % | LFO 2 speeds LFO 1 up and down. |

- **CV outputs:** LFO 1 OUT 1 to 4, LFO 1 INV 1 to 4 (upside down), LFO 2 OUT 1 to 4, LFO 2 INV
  1 to 4, and SUM (both added). One cable per jack. No audio.
- **CV inputs:** every control in the table, even its own.
- **Uses:** a synced SINE on an EQ band for a sweep; a RANDOM STEP on F38-BCSH's RATE; a SQUARE
  on an ACTIVE switch to turn an effect on and off in time.

### SPLITTER

Sends one signal to two places. No controls, no switch and no CV.

- **Audio:** AUDIO IN; OUT A and OUT B, two identical copies.
- **Use:** with the MIXER, to run two chains side by side.

### MIXER

Adds up to four signals into one. It has no ACTIVE switch and no master level.

| Control | Jack on the back | Range | Default | What it does |
|---|---|---|---|---|
| LEVEL | 1–4 LEVEL | -60 dB to +6 dB | 0 dB | Level of an input; at -60 dB it reads OFF and is silent. |
| PAN | 1–4 PAN | L 100 to R 100 | C | Balance of an input between left and right. |

- **Audio:** IN 1 to IN 4; AUDIO OUT.
- **CV:** every control in the table.
- **Uses:** parallel processing: split the mix, crush one copy and blend it under the other. Or
  [the four machines](#303-a-303-b-808-and-909), clean, one to an input.

## Make your own module

**Modules made by others cannot be loaded yet**: the program plays only the modules above. But the
developer kit is here, so you can already write one, test it and listen to it:
**[step by step, from an empty folder to a module that sounds](../../crates/orb-module-sdk/README.md)**.
You write it in Rust; there is a header for C too. Two whole modules to learn from are in
[examples/modules](../../examples/modules). There is no command to check or pack a module yet.

What a module is: a folder, named `vendor.name`, with

- `module.toml`: its name, version, ports and controls
  ([the manifest](../third_party_modules.md#4-the-manifest-moduletoml));
- `dsp.wasm`: its sound processing, as WebAssembly that runs in a sandbox
  ([the interface](../third_party_modules.md#3-the-abi-version-10));
- `LICENSE`: its license;
- if the author wants them, its own panel and knobs
  ([the panel](../third_party_modules.md#7-the-panel)). A module without its own skin uses the
  rack's and follows the SKIN button, and so does each knob without its own drawing;
- presets, also optional.

To install it, you will copy the folder into the `modules` folder beside the program's settings
file `ui.toml`
([where modules live](../third_party_modules.md#6-where-modules-live-and-how-they-load)).

The developer kit is free software under the GNU GPL v3.0, like OpenRB-F38, and modules made with it
have to be free software too, with their source
([the license](../third_party_modules.md#94-the-license-modules-are-free-software-u)). Their authors
may charge for them. To take part, open an issue on the
[issues page](https://github.com/deenbee/OpenRB-338/issues).
