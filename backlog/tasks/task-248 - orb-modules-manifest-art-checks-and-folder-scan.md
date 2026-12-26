---
id: TASK-248
title: 'orb-modules: manifest, art checks and folder scan'
status: Done
assignee:
  - '@agent-worker'
created_date: '2026-12-22T00:50:09Z'
updated_date: '2026-12-26T17:18:40Z'
labels:
  - engine
  - tests
milestone: m-10
dependencies:
  - TASK-246
references:
  - docs/third_party_modules.md
priority: high
type: feature
ordinal: 255000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The new crate crates/orb-modules, its part without WebAssembly: what a module folder contains and
whether it is valid. Read docs/third_party_modules.md, sections 4, 6 and 7.2; they fix every key, limit and rule. task-246
decides the folder.

- Types for the manifest (module, ports, controls, meters, panel parts, presets) and one validator
  that collects every problem, in the style of `orb song check` (crates/orb-cli/src/ai_song).
- The SVG checks with an XML reader already in Cargo.lock (roxmltree, through usvg), before resvg.
- The scan of the folder, its order (mods::byte_order in crates/orb-cli/src/mods.rs) and the
  registry. The folder comes from --modules-dir, then ORB_MODULES_DIR, then the default.

No runtime dependency here: the wasmtime host is another task, behind a Cargo feature, so that the
web version can use the manifest without it. No UI.

The test module is acme.tapedelay: its manifest is in section 4.4 of the document and its three
drawings in 7.3. Commit it as a fixture with a placeholder dsp.wasm (this task does not run it).
Until now the drawings were only read against the rules.

In the SVG checks, url(...) counts everywhere it can appear: in any attribute and inside style.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 The example manifest of section 4.4 loads, and each rule of 4.1 to 4.3 has a test that breaks it
- [x] #2 All problems of a file are reported together, each with its key, what was found and what was expected
- [x] #3 panel.svg and parts are refused for every construct section 7.2 forbids, and paths outside parts/ are refused
- [x] #4 The scan returns good and bad modules sorted by id, applies the limits of 6.4, and never panics on random bytes
- [x] #5 Presets are read by the rules of section 4.5
- [x] #6 docs/building.md lists ORB_MODULES_DIR
- [x] #7 The example's panel.svg and its two parts pass the checks; url() to anything but #id is refused in attributes and inside style
- [x] #8 panel.svg is optional: a manifest without it, with or without its parts, is valid; leaving out only some parts, or leaving out the parts with a panel.svg, is refused; a drawing named and missing is refused
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. New crate crates/orb-modules (no runtime): problem.rs (collect-all problems), manifest.rs (types and validator, sections 4.1-4.3, 7.1, 7.3), svg.rs (7.2: XML pre-scan, element allowlist, url/href only #id, expansion and depth bounds), preset.rs, license.rs (form, and the free list for task-256), files.rs (no links, size before read), scan.rs (folder choice, order, limits, registry).
2. Scan reads manifests and file sizes only (6.2); art and presets are loaded on demand, checked.
3. Fixtures: acme.tapedelay (4.4, 7.3) with a placeholder dsp.wasm; tests per rule, random-bytes tests, junction test.
4. docs/third_party_modules.md where unclear; docs/building.md ORB_MODULES_DIR.
Deps: only crates already in Cargo.lock (toml =0.9.12, roxmltree 0.21.2; dev tempfile).
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
The user, 2026-12-22: "si el modulo tiene skin propio se usa ese, en caso que el modulo no tenga skin se usan los predeterminados funcional con el boton de alternar skins" and "al igual que los knobs se usan knobs predeterminados en caso que el modulo no tenga knobs propietarios del mismo". docs/third_party_modules.md 7.1 has the rule: panel.svg and the knobs own art are optional and independent of each other.

Branch: worktree-agent-aea54b7ea604c6823 (base integ-rack 1344f6b).

Evidence (tests in crates/orb-modules, cargo test -p orb-modules: 33 pass, 2 unit + 7 art + 15 manifest + 9 scan; clippy --workspace --all-targets -D warnings and nightly-2026-10-18 fmt --check clean):
AC1: manifest.rs the_example_loads, the_example_is_the_documents (fixtures equal the document's blocks), the_top_level, the_module_table, ids_and_reserved_vendors, ports, controls, meters, keys_are_short_and_used_once.
AC2: every_problem_is_reported_together (order, key, found, expected, Display text).
AC3: art.rs every_forbidden_construct, what_a_renderer_would_do_is_bounded; manifest.rs paths_outside_parts_are_refused.
AC4: scan.rs good_and_bad_modules_sorted_by_id, file_sizes_and_named_drawings, at_most_256_modules, links_are_not_followed (junctions made with mklink /J), random_bytes_in_every_file; art.rs random_bytes_do_not_panic (3000 rounds); manifest.rs hostile_text.
AC5: scan.rs the_example_module, presets_that_are_wrong_are_left_out.
AC6: ORB_MODULES_DIR row in docs/building.md.
AC7: art.rs the_examples_drawings_pass, every_forbidden_construct (url() in attributes and in style, escapes, entities).
AC8: manifest.rs panel_svg_is_optional; scan.rs file_sizes_and_named_drawings (missing named drawing).
Readings chosen where the document was silent or two rules disagreed (document corrected in this commit): orb. vendor refused for all, so 9.1's example is acme.tapedelay as 4.4 says (task-255); machine key names reserved; SVG accepted by element list (no pattern/marker), bounds on expansion, depth 32, stops, attributes; no link followed at all; exactly one knob/switch/selector per control, value extra; overlap judged for knobs only; a bad preset does not disable the module; meter hold required; license form only at load.
Dependencies: toml =0.9.12 and roxmltree 0.21.2 (both already in Cargo.lock, MIT OR Apache-2.0); tempfile 3.27.0 dev. No new crate.
Not verified: nothing was run on Linux or macOS (the unix symlink part of the link test is not run here); a file that is a symlink was not tried on Windows (needs a privilege); resvg has not drawn any module art (task-253), so rendering cost within the bounds (long dash arrays, many masks) is not measured; hard links are not detected.

Review round 1 (send back), fixed in the amended commit:
- Reserved vendors are tested against the engine's own names (orb-ui rack_file test built_in_names_are_reserved_for_third_party_modules: Unit::ALL, ModuleKind::ALL, the four machines); master_in, master_out, sub_clean added (orb-ui gets orb-modules as a dev-dependency).
- The cut list of problems now ends with how many more there are; 4.5 says 100 (50 warnings). The other places that dropped problems silently are gone.
- Drawings are checked at the module's first need: Registry::get checks them itself, the failure is kept in the entry, get and usable then refuse it with the file's name; 6.2 and 7.1 say so.
- Event handlers and @import in any case; url followed by a comment or CSS escape refused; the opened file's metadata is checked; folder listing keeps the first names in byte order whatever the system's order; a bad step is named; 7.3 states the bounds of meter, led and value.
- task-255 says examples/modules/acme.tapedelay (backlog CLI).
- Not done: adding orb-modules to the crate list of AGENTS.md. That file is the project's instructions and an agent's message cannot authorize changing it; the user or supervisor adds it.

Round 1 testing: cargo test -p orb-modules 35 pass (3 unit, 7 art, 15 manifest, 10 scan); cargo test -p orb-ui 606 pass, 0 fail, 5 ignored; clippy --workspace --all-targets -D warnings and nightly-2026-10-18 fmt clean.

Review round 2, fixed in the amended commit: Registry and ModuleEntry have private fields; a list gets id, name, author, version, license, problems and state (NotChecked, Good, Bad), and the manifest and drawings come only from Registry::get or ModuleEntry::checked (a Module value); load_art and usable are gone, presets are read from Module; 6.2 names these. 4.5 says when warnings stop. A file is opened without following a link (FILE_FLAG_OPEN_REPARSE_POINT on Windows; O_NOFOLLOW on Unix, libc from Cargo.lock); a link swapped in for a folder above it during a read is not detected (6.2 says so). The reserved-names test covers lfo1, lfo2, sum (from CvOutput) and master-in, master-out.
Testing: cargo test -p orb-modules 35 pass; of orb-ui only the changed test (built_in_names_are_reserved_for_third_party_modules, 1 pass); clippy --workspace --all-targets -D warnings and nightly fmt clean. Not compiled here: the Unix branch of the open and its unit test (no Unix target installed).
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
New crate crates/orb-modules (no runtime): manifest types and a collect-all validator, SVG checks before resvg, presets, the modules folder choice and scan with the 6.4 limits and no link followed, a Registry whose lists show only names, problems and state and whose get is the way to a manifest and its checked drawings, and license::check_free for task-256. Fixture acme.tapedelay from the document. docs/third_party_modules.md corrected, ORB_MODULES_DIR in docs/building.md, example id fixed in task-255, a test in orb-ui that every built-in name is reserved. Branch worktree-agent-aea54b7ea604c6823, one commit on integ-rack 1344f6b, amended after two review rounds. orb-modules 35 tests pass, clippy and fmt clean; the full orb-ui run (606 pass) was in round 1. Open: AGENTS.md's crate list does not name orb-modules.
<!-- SECTION:FINAL_SUMMARY:END -->
