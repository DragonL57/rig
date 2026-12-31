---
id: DECISION-5
title: Compact LAYOUT.md into a package and module map
date: 2026-12-31
---

## Context
`LAYOUT.md` was 108 KB in 123 lines, with 109 bullets packing every internal type, function, enum
variant, flag and rule id into long prose sentences. Wrapping those lines kept all 108 KB and made
the file longer; condensing them while preserving every path still left dense lists of hundreds of
paths. The owner asked why there is so much in the file.

## Decision
Make `LAYOUT.md` a short map of packages, apps and modules (under 8 KB), with one bullet per module
group naming its role and layer rule. Update the rule wording in `AGENTS.md`, `ARCHITECTURE.md`,
`CLAUDE.md` and `CONTRIBUTING.md` from "map of every file" to "map of packages and modules", and
change its line when a module is added, moved, removed or given another job. Detailed symbol
inventories belong in the code and in `ARCHITECTURE.md`, not in the layout map.

## Alternatives
- Keep a per-file line for every path with a short purpose: rejected because 109+ bullets and hundreds of
  paths still make the map bulky, and the per-file inventory is what the owner objected to.
- Delete `LAYOUT.md` entirely: rejected because an agent still needs a starting map of where a
  package's code lives before opening files (AGENTS.md, CLAUDE.md).

## Consequences
`LAYOUT.md` drops from 108 KB to about 5.6 KB, enforced under 8 KB by H7-MAP, and is read in one
screen. The map stays true at module
granularity; a new or moved module gets its line in the same change. No tool, exit code or `--json`
event changes.

## Touched rules
- H7-MAP
- H5-VERIFY
