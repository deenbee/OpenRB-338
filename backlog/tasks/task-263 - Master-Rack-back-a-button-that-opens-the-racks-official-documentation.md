---
id: TASK-263
title: 'Master Rack back: a button that opens the rack''s official documentation'
status: Done
assignee:
  - '@agent-worker'
created_date: '2026-12-23T00:34:10Z'
updated_date: '2026-12-23T02:10:50Z'
labels:
  - ui
  - docs
milestone: m-9
dependencies:
  - TASK-262
  - TASK-264
references:
  - crates/orb-ui/src/masterrack/back.rs
  - README.md
  - docs/third_party_modules.md
  - docs/master_rack.md
priority: medium
type: feature
ordinal: 270000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The user, 2026-12-22: "hacer un boton en el rack la parte superior panel fijo en la parte trasera, colocar un boton con un enlace al readme para quienes esten interesado en desarrollar nuevos racks con las instrucciones" (on the back of the rack, on the fixed panel at the top, a button with a link to the README, for those who want to develop new rack modules, with the instructions).

The button goes on the back of the fixed MASTERING RACK plate, which has FLIP TO FRONT in its center (back.rs), in the same style, clear of the jacks and their cables' ends. Text: MAKE A MODULE. A click opens, in the browser, https://github.com/deenbee/OpenRB-338#make-your-own-rack-module; its tooltip says so and shows the address. Nothing is opened without a click. Use the way the app opens links today.

README.md gets the section "Make your own rack module" after The Master Rack. It must be true on the day it lands: modules by other developers cannot be loaded yet (m-10 is a design; task-244 to task-257). So it says that this is in preparation, what a module will be (a folder with module.toml, a WebAssembly dsp.wasm, a license, and its own panel and knobs only if the author wants them, else the rack's), where it will be installed, and links docs/third_party_modules.md (the interface, the manifest with a complete example, the panel) and the issues page for those who want to take part. The step by step instructions (orb module new, check and pack) go into this section when the SDK lands: add that as a criterion to task-256.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 The button is on the back of the fixed top plate at every skin and zoom, clear of jacks and FLIP TO FRONT, and a click asks for that one address, once (test); a cable over it does not stop the click
- [x] #2 docs/master_rack.md describes the button; a 1x screenshot is given for the user
- [x] #3 The address is that of docs/rack/README.md, and a test fails if the file is not in the repository
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. about.rs: constant RACK_DOCS_URL beside FORK_URL.
2. back.rs: the FLIP TO FRONT drawing becomes a shared plate button; a second one, DOCUMENTATION, at its right on the fixed MASTERING RACK back (the right side is clear of the TO AUDIO OUTPUT label and of the name). On a click only: ctx.open_url(OpenUrl::new_tab(..)); hand cursor; tooltip with what it opens and the address. Cables are painter shapes, so they cannot take the click.
3. Tests in back.rs with real pointer events: one click gives one open-url, hover none, a cable painted over it does not stop it, geometry at the 3 textures x zoom 0.75/1/1.5, docs/rack/README.md exists and the constant ends with that path.
4. docs/master_rack.md and docs/rack/README.md: one sentence each. Rebase onto main, then 1x screenshot with a scratch ORB_UI_CONFIG.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-22, the user added: "o tener un enlace fijo en github con la documentacion oficial de nuestros racks actuales". This replaces the README section of the description and AC #2 and #3: the button's text is DOCUMENTATION and it opens the fixed page of task-264, https://github.com/deenbee/OpenRB-338/blob/main/docs/rack/README.md, which has the present modules and the section for developers. README.md needs no new section here.

Branch: worktree-agent-ac2c0c2cc17892281, on be0348c (task-262, in review).

DOCUMENTATION button: masterrack/back.rs (docs_button beside flip_button on the header's rear plate, 100x22, 6 pt right of FLIP TO FRONT), about::RACK_DOCS_URL, opened with ctx.open_url(OpenUrl::new_tab) on a click only. Cables are painted shapes with no interaction, so they cannot take the click; the test paints one over the button.
Rebased (git rebase --onto main be0348c, main 171134d) without conflicts; then cargo test -p orb-ui: 498 passed, 0 failed, 5 ignored (lib 293 passed, 3 ignored); cargo clippy --all-targets -- -D warnings clean; cargo +nightly fmt --all --check clean.
1x screenshot (--rack-back --ppp 1 --size 1100x900, scratch ORB_UI_CONFIG and APPDATA): scratchpad/shot/docs_button.png; the button and both labels looked clear.
Not verified: the click in the running app opening a real browser (no mouse driven, no browser opened); the tests check egui's OpenUrl output.

Merged by @supervisor after review (MERGE, round 1). orb-ui tests, clippy (workspace) and nightly fmt pass; the other crates do not change.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
The back of the fixed MASTERING RACK plate has a DOCUMENTATION button beside FLIP TO FRONT that opens https://github.com/deenbee/OpenRB-338/blob/main/docs/rack/README.md in a new tab, on a click only; hand cursor and a tooltip with the address. Evidence: back.rs tests (real pointer events, 3 textures x zoom 0.75/1/1.5: clear of jacks, labels, texts and FLIP; hover opens nothing; one click, one open-url; a cable over it; docs/rack/README.md exists and the constant ends with its path); 1x screenshot; docs/master_rack.md and docs/rack/README.md. cargo test -p orb-ui 498 passed, 5 ignored; clippy and nightly fmt clean. Branch worktree-agent-ac2c0c2cc17892281, one commit, rebased on main 171134d.
<!-- SECTION:FINAL_SUMMARY:END -->
