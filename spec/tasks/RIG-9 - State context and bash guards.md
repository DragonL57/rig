---
id: RIG-9
title: State context and bash guards
status: Done
created_date: 2027-01-01T00:00:00Z
updated_date: 2027-01-01T16:00:00Z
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
- [x] #4 The `bash` description and spec tests describe both guards, and no mode, approval prompt or new tool is introduced. Check: `cargo test -p tools --lib shell::bash::spec_tests` and `RIG_MODEL=hy4-flash RIG_REASONING_EFFORT=max scripts/check --all`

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
- `RIG_MODEL=hy4-flash RIG_REASONING_EFFORT=max scripts/check --all`: 15 passed in 141s, workspace-wide, where plain `scripts/check` reports "nothing to check" for 0 changed paths; the release rig was 7,537,904 B (under the 10 MiB cap).
- `RIG_MODEL=hy4-flash RIG_REASONING_EFFORT=max scripts/check`: 9 passed in 121s on these changes (fmt, clippy, test, windows, mcp, check-test, shellcheck, mdlinks, secrets).
- `CARGO_TARGET_DIR="$TMPDIR/rig-check" sh scripts/checks/check_test.sh`: all passed in the Linux sandbox, including "tree: the stamp follows CARGO_TARGET_DIR"; `sh scripts/checks/check_test.sh` passed outside it.
- `cargo run --quiet --bin rig -- spec validate`: `spec ok`.

## Final Summary
The strict workflow in `apps/server/src/context/workflow.md` now names the context each stage receives and the artifact it hands on, kept in lasting context and out of lean runs. `<spec_data>` carries stop conditions without truncating any section. `packages/tools/src/shell/bash/guard.rs` and `guard/parse.rs` refuse script-like inline commands with a write-a-script-file remedy and ask once before a destructive delete, confirming on the exact repeat in the same directory; shared `Confirmations` persist across turns in a lane and stay isolated between agents. No mode, approval prompt, tool or `--json` event was added.

The named check now uses `scripts/check --all` so it still proves this task on a clean tree, and `scripts/check` puts its stamp and logs beside `CARGO_TARGET_DIR` (with `check_test.sh` samples and absolute paths in `mdlinks.sh` following it), so the checks run inside the Linux sandbox instead of failing to write `target/rig-check/stamp`.
