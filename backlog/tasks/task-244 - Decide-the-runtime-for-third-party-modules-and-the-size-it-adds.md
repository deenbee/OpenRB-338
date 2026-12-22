---
id: TASK-244
title: 'Decide: the runtime for third-party modules, and the size it adds'
status: Done
assignee:
  - '@pingw33n'
created_date: '2026-12-22T00:46:47Z'
updated_date: '2026-12-22T23:56:45Z'
labels:
  - decision
  - engine
milestone: m-10
dependencies:
  - TASK-218
references:
  - docs/third_party_modules.md
priority: high
type: spike
ordinal: 251000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Modules made by others will be WebAssembly in a sandbox (your decision in task-217). Something in
the program has to run that WebAssembly, and there are two ways. The difference is speed against
size.

**Measured on this PC** (Windows, Ryzen 5 5600X) with a test equalizer of the same kind as ORB-EQ1.
"Share" is how much of the available time one such effect uses, on one core.

| | The same test code, no sandbox | A: wasmtime | B: wasmi |
|---|---|---|---|
| How it works | | turns the module into machine code when it loads | reads the module step by step |
| Share of the time, one equalizer | 0.2 % | 0.2 to 0.35 % | about 3.6 % |
| Added to each program (`orb` and the app) | | about 11.9 MB | about 1.2 MB |
| Added to the download, for both programs | | about 7.7 MB | about 0.9 MB |
| Loading a small module | | about 0.1 s, once | under 1 ms |

Today, from docs/building.md ("Sizes on this Mac"): a Windows build made on a Mac on 2026-10-28, not built
again for this task, has an app of 20.1 MB, an `orb` of 6.1 MB, and a zip with both of 13.4 MB. The
download figures above are each program compressed alone, so the real zip can differ a little.

**Options**

- **A. wasmtime.** A module takes from a little more to about twice the time of the same code without
  the sandbox, which is still very little. The download grows by more than half.
- **B. wasmi.** Small, but a module takes 13 to 22 times the time of the same code without the
  sandbox. A few simple effects are fine. A heavy one such as a reverb, or a rack full of modules,
  could make the sound break up, above all on a slow computer.
- **C. A in the app, B in `orb`.** Saves about 3.4 MB of the download, but there are two runtimes
  to maintain and to test against each other.

**Good to know**

- Only this PC could be measured. task-247 measures all six kinds of computer before anything is
  built on the choice.
- The weak point of A is Windows for ARM: wasmtime's authors do not test it there themselves. If
  it fails in task-247, only that version would use B, or go without these modules.
- If the Mac app is one day notarized by Apple, it will need one more permission in its signature.
  Today's app does not.
- The other well-known runtime, wasmer, does not build for Windows in the form we would need.
- **Changing later.** The module format is the same with A and B. Going from B to A later would be
  easy. Going from A to B would not: modules already published could become too slow to use, and
  the limits that stop a runaway module would have to be measured again.

**Recommendation: A.** The extra megabytes are paid once; slow modules would be paid every time.
Details: docs/third_party_modules.md, section 1.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 The runtime is chosen, and the outcome and its date are in the final summary
<!-- AC:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Decided by the user on 2026-12-22: option A, wasmtime. The user's words: "motor rapido y mas pesado". The added size (about 11.9 MB per program, 7.7 MB more download) is accepted. docs/third_party_modules.md 1.4.
<!-- SECTION:FINAL_SUMMARY:END -->
