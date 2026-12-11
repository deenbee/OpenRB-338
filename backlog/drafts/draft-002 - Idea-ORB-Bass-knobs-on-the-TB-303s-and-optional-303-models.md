---
id: DRAFT-002
title: 'Idea: ORB Bass knobs on the TB-303s and optional 303 models'
status: Draft
assignee:
  - '@pingw33n'
created_date: '2026-12-11T01:34:48Z'
labels:
  - engine
  - ui
dependencies: []
references:
  - docs/RBS42.txt
priority: low
type: feature
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
## Idea (reminder from @pingw33n, 2026-12-10)

Add new knobs to the two TB-303s: the same knobs that were designed for the user's "ORB Bass" module for VCV Rack. Later, decide which additional models (voicings or variants) to offer as an option for the TB-303s.

## Open points before this becomes a task

- The list of ORB Bass knobs (names, ranges, what each does): ask the user, or take it from the ORB Bass sources if the user points to them. Not in this repository.
- The TB-303 is part of the original's engine and must match ReBirth sample for sample (AGENTS.md). Extra knobs must leave the original sound bit for bit when they sit at their neutral setting, and the corpus must not change. The `.rbs` format (docs/RBS42.txt) has no place for them, so they would be saved in a side file (like the Master Rack's `.rbr`) or as orb-only data.
- Which additional 303 models to offer, and how a model is chosen per 303: a `Decide:` task once the knob list is known.
- Where the knobs go on the panel (the 303 panel art is the mod's bitmap) or in a separate expansion panel.
<!-- SECTION:DESCRIPTION:END -->
