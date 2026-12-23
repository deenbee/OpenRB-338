---
id: TASK-264
title: >-
  Official documentation of the Master Rack's modules, at a fixed address on
  GitHub
status: Done
assignee:
  - '@agent-worker'
created_date: '2026-12-23T00:35:01Z'
updated_date: '2026-12-23T01:24:39Z'
labels:
  - docs
milestone: m-9
dependencies: []
references:
  - docs/master_rack.md
  - docs/modular_rack.md
  - docs/third_party_modules.md
  - README.md
priority: medium
type: docs
ordinal: 271000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The user, 2026-12-22, on the button of task-263: "o tener un enlace fijo en github con la documentacion oficial de nuestros racks actuales" (or have a fixed link on GitHub with the official documentation of our present racks).

A new page, docs/rack/README.md, whose address stays fixed: https://github.com/deenbee/OpenRB-338/blob/main/docs/rack/README.md. The app's button (task-263) opens it, so it must never move. For users first, in English as the README; docs/master_rack.md (Spanish, technical) stays the reference for the code.

Contents:
1. How the rack works, short: bypass, presets and .rbr, adding, moving and removing modules, the back, audio and CV cables, trims, zoom and skins.
2. Every present module (the 12 movable kinds, and MASTER IN, the meters and MASTER OUT): what it does, a table of its controls (name on the plate, range and unit, default, what it does in one line), its audio inputs and outputs, what CV can move, its presets if it has any, and one or two practical uses. Names, ranges and defaults come from the code (crates/orb-engine/src/master_rack/params.rs and the fronts in orb-ui), not from memory.
3. For developers, "Make your own module": what exists and what does not. Modules by others cannot be loaded yet (m-10 is a design). What one will be (a folder with module.toml, dsp.wasm, a license, and its own panel or knobs only if the author wants them, else the rack's), where it will be installed, with links to docs/third_party_modules.md. The working commands are added by task-256.
README.md links the page from The Master Rack.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 docs/rack/README.md documents every module of the rack with all its controls; names, ranges, units and defaults are compared with the code's parameter table by a script or test, with the result in the notes
- [x] #2 The section for developers is true of main and says plainly that modules cannot be loaded yet
- [x] #3 A picture of the front of the modules where it helps (WebP, small, looked at), alt text, links that resolve; README.md links the page
- [x] #4 task-256 has a criterion to complete the section with the working commands
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. Write docs/rack/README.md: how the rack works (one screen), one section per module with a table (Control on the plate, Jack on the back, Range, Default, what it does), audio/CV, presets, uses; developers' section (nothing loadable yet).
2. A test in orb-ui (crates/orb-ui/src/masterrack/docs_page_test.rs, one mod line in masterrack.rs) that reads the page: every registry control in its module's table exactly once, Range and Default formatted from params.rs and the settings' defaults, control names found in the front sources, preset and module names.
3. Pictures with the release build of the main checkout (--screenshot --rack, ORB_UI_CONFIG scratch), cwebp into docs/rack; check %APPDATA% ui.toml hash before and after.
4. Link from README.md; criterion on task-256; cargo test, clippy, nightly fmt; rebase; one commit.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Branch: worktree-agent-a517511f17ef90a6d (based on main 80d585c).

Written: docs/rack/README.md; README.md links it from The Master Rack. task-256 has a new criterion (#7) for the working commands.

How the tables are checked: crates/orb-ui/src/masterrack/docs_page_test.rs (committed, in orb-ui). For each of the 12 units with a table, every control of the registry (params.rs) must be in its module's table exactly once, matched by the label of its jack on the back; the Range and Default cells must equal the text formatted from the registry's min/max and MasterRackSettings::default() (the default of a newly added module); each control name must be a string literal of a front source; every module has a section; every factory, EQ and vinyl preset is named. Checked that it fails: WIDTH default changed to 90 % gave 'STEREO WIDTH: default 90 %, code 100 %'. Not checked by the test: the prose, the audio port names, the CV outputs, the pictures.
Only code change besides the test: lfo.rs wave_name is pub(super).

Pictures: docs/rack/{eq,stereo-vinyl,rotary,compressors,limiter-splitter,lfo}.webp (880 px wide, 19 to 35 KB), from the main checkout's target/release/OpenRB-F38.exe --screenshot --rack --size 1000x800 --ppp 1.3334, rack_zoom 0.75 in a scratch ui.toml (ORB_UI_CONFIG), a scratch demo.rbr per picture, cropped to the module plates. All looked at: no path or personal data. SHA-256 of the user's ui.toml the same before and after (d3cbbc89...f1267f2). Not pictured: F38-BCSH, SATURATION, MIXER (did not fit whole in the window), the back, MASTER IN.

Tests: cargo test -p orb-ui all pass (lib 282 + 3 ignored, main 8, integration tests); after the last page edits the two page tests rerun, 2 pass. cargo clippy -p orb-ui --all-targets -D warnings clean; nightly fmt --check clean. Page links, anchors and image paths checked by a script.

Found in the code, not changed:
- masterrack.rs band_panel: double-click on a band's FREQ or Q knob gives 1000 Hz or Q 1.0, not the band's default (80..11000 Hz, shelves Q 0.71). The page says so.
- VCA compressor: the knob SC HPF has the jack label SC FREQ, while the jack label SC HPF belongs to the switch SIDECHAIN HPF.
- The plates read TAPE / TRANSFORMER SATURATION and VCA BUS COMPRESSOR; the module column says SATURATION and COMPRESSOR.
- ORB-LIMAX plate: the text 'Adds 1.5 ms of latency' sits beside TRUE PEAK; the latency is the limiter's with TRUE PEAK on or off.
- Stale doc comments in master_rack.rs: compressor ratio 1.5-10, attack 0.1-30, release 50-800; limiter ceiling -1.0 to -0.1; bass mono 60-150 Hz. The knobs go 1-10, 0.1-100, 20-1500, -3 to -0.1, 60-200.
- docs/master_rack.md: no wrong label or default found in the parts read; it was not audited line by line.
Unverified: the page as GitHub renders it (not pushed); the audible descriptions of the controls come from the code's comments and docs/master_rack.md, not from listening.

Review round 1 (2026-12-22), applied by amending the commit. Base of the branch: main fce5ff1 (rebased before the first report).
1. LFOs: the reviewer read LfoSettings::default (lfo.rs:136, on = true). The fact stands: the app starts with reset_rack (app.rs:381, menu.rs:860-861), which applies rack_file::default_rack with lfo_off (rack_file.rs:301-304, 576-582). The page now says the one in the rack at start has both off and an added one has them on. (masterrack.rs:564 is the factory presets' lfo_off.)
2. The sound changes of the starting settings: now 'Once POWER is on'.
3. ORB-METER: its cable is fixed (back.rs:77 METER INPUT, back.rs:196-207 fixed wires). MASTER OUT: AUDIO IN is patched, AUDIO OUT and METER OUT are fixed (back.rs:84-87). Silence with no cable verified: master_rack.rs, the plan's missing input is SILENCE and the MasterOut step writes it to the output; the page says it for POWER on.
4. PEAK / VU: true, meter_vu only feeds meter_step's meter_db and output_meter (masterrack.rs, not in the rack settings); kept. MIC DIST: rotary.rs:284-307 sets the mics' spread (180 to 90 degrees) and the volume swing (horn_am 0.75 to 0.30, drum_am 0.35 to 0.15); the Doppler delay does not depend on it. Reworded to 'level swells more, stereo wider' against 'gentler and narrower'.
5. Developers' section: a module without its own skin follows SKIN (third_party_modules.md 7.1); the kit will be free and open source, exact license undecided (task-245 note).
6. docs_page_test.rs: the panic names the missing heading and the page.

Merged by @supervisor on 2026-12-22 after review (MERGE, round 2). Rebased on task-258; the supervisor added the sentence on the back's arrows. orb-ui: 495 tests pass, 0 fail, 5 ignored; clippy (workspace) and nightly fmt clean. The other crates do not change.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
docs/rack/README.md documents the Master Rack: how it works, every module with its controls, audio and CV, presets and uses, and a developers' section that says modules by others cannot be loaded yet. Six pictures of module fronts. A test in orb-ui keeps the tables equal to the parameter registry and the defaults. README.md links the page; task-256 has a criterion for the commands. cargo test -p orb-ui passes, clippy and nightly fmt clean.
<!-- SECTION:FINAL_SUMMARY:END -->
