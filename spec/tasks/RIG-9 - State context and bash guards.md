---
id: RIG-9
title: State context and bash guards
status: In Progress
created_date: 2027-01-01T00:00:00Z
updated_date: 2027-01-01T00:00:00Z
---

## Description
Give the agent specific workflow instructions and the exact context needed by each state, rather
than nudges, and harden `bash` with two pre-execution guards: refuse complex inline scripts and
direct the model to write a script file, and require one exact repeat to confirm a destructive
delete. Keep the stable prefix cacheable, the tool set unchanged and the single allow-all mode.

The repository's `ARCHITECTURE.md` carries the matching binding rules for bash guards and state context design; its core and gate rules hold as before.

## Acceptance Criteria
- [x] #1 `apps/server/src/context/workflow.md` states the context and artifact of each stage; the block stays in `lasting` and out of lean runs. Check: `cargo test -p server --lib context::tests`
- [x] #2 Complex inline bash is refused before execution with the write-a-script-and-run-the-file remedy. Check: `cargo test -p tools --lib shell::bash::guard::tests` and `cargo test -p tools --lib shell::bash::tests`
- [x] #3 A destructive delete is refused once with a necessity/backup note, then the exact same command in the same directory runs; a different command needs its own confirmation. Check: `cargo test -p tools --lib shell::bash::guard::tests` and `cargo test -p tools --lib shell::bash::tests`
- [x] #4 The `bash` description and spec tests describe both guards, and no mode, approval prompt or new tool is introduced. Check: `cargo test -p tools --lib shell::bash::spec_tests` and `RIG_MODEL=hy4-flash RIG_REASONING_EFFORT=max scripts/check`

## Touched rules
- L5-TEST
- L3-CONTEXT
- H1-LOOP
- H8-CTX
- H9-GUARD

## Evidence
- `CARGO_TARGET_DIR="$TMPDIR/rig-check" cargo test -p tools --lib shell::bash`: 42 passed; covers complex-script refusal, first-use destructive-delete confirmation, exact repeat in the same directory, embedded interpreter scripts and heredocs, prefixed delete commands, comments/quotes/dry-run false positives.
- `CARGO_TARGET_DIR="$TMPDIR/rig-check" cargo test -p server --lib context::`: 36 passed; covers the state-by-state context instructions in lasting context, lean exclusion, and whole `<spec_data>` sections including stop conditions.
- `cargo run --quiet --bin rig -- spec validate`: reported only missing evidence and final summary for this task; no rule or criteria defects.
- `RIG_MODEL=hy4-flash RIG_REASONING_EFFORT=max scripts/check`: 8 passed in 135s (fmt, clippy, test, windows, mcp, site, mdlinks, secrets).

## Final Summary
The strict workflow in `apps/server/src/context/workflow.md` now names the context each stage receives and the artifact it hands on, kept in lasting context and out of lean runs. `<spec_data>` carries stop conditions without truncating any section. `packages/tools/src/shell/bash/guard.rs` and `guard/parse.rs` refuse script-like inline commands with a write-a-script-file remedy and ask once before a destructive delete, confirming on the exact repeat in the same directory; shared `Confirmations` persist across turns in a lane and stay isolated between agents. No mode, approval prompt, tool or `--json` event was added.
