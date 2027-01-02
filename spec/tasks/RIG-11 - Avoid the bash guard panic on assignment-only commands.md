---
id: RIG-11
title: Avoid the bash guard panic on assignment-only commands
status: Done
created_date: 2027-01-01T00:00:00Z
updated_date: 2027-01-01T17:45:00Z
---

## Description
`packages/tools/src/shell/bash/guard.rs` strips assignments and command wrappers in `command_words`
before `dangerous_words` judges the segment, but `dangerous_words` assumed at least one word was
left and sliced `&words[1..]`. A segment made only of assignments or wrappers (`FOO=1`, `sudo`,
`env`, `!`, or an assignment line in a heredoc fed to an interpreter) left an empty word list and
panicked the `rig-agent` thread at `guard.rs:128` before the command reached the gate or the shell.
Match on a nonempty word slice in `dangerous_words` and remove the other unchecked `words[1..]`
slice in `script_arg`, without changing what either guard refuses or confirms.

## Acceptance Criteria
- [x] #1 A failing-first test reproduces the `range start index 1 out of range for slice of length 0` panic on assignment-only and wrapper-only segments, then passes with the fix. Check: `cargo test -p tools --lib shell::bash::guard::tests`
- [x] #2 `BashTool::call` judges an assignment-only command without panicking and returns its report. Check: `cargo test -p tools --lib shell::bash::tests`
- [x] #3 The whole `tools` library passes its tests, clippy and formatting with unchanged guard behaviour and no new tool, mode, approval prompt, exit code or `--json` event. Check: `cargo test -p tools --lib` and `RIG_MODEL=hy4-flash RIG_REASONING_EFFORT=max scripts/check`

## Decisions
- Fix the guard slice pattern rather than changing refusal rules: decided | failed check

## Touched rules
- H9-GUARD
- L5-TEST

## Evidence
- #1 `cargo test -p tools --lib shell::bash::guard::tests::commands_of_only_wrappers_or_assignments_do_not_panic`: before the fix, failed with `panicked at packages/tools/src/shell/bash/guard.rs:128:22: range start index 1 out of range for slice of length 0`; after the fix, passed.
- #2 `cargo test -p tools --lib shell::bash::tests::a_command_of_only_wrappers_or_assignments_reaches_the_shell`: passed (`Exit code: 0`, `Output:`).
- #3 `cargo test -p tools --lib`: 483 passed, 0 failed.
- #3 `cargo clippy -p tools --all-targets -- -D warnings`: passed.
- #3 `rustfmt --edition 2024 --check packages/tools/src/shell/bash/guard.rs packages/tools/src/shell/bash/guard_tests.rs packages/tools/src/shell/bash_tests.rs`: passed.

## Final Summary
`dangerous_words` now uses a `[first, args @ ..]` slice pattern and returns `None` when no command
word remains after stripping assignments and wrappers; `script_arg` indexes its arguments with
`get(1..)` instead of slicing. A guard unit test reproduces the exact `guard.rs:128` panic from the
person's screenshot and a `BashTool` test proves the full call path, with all 483 `tools` tests and
clippy passing. The guard's refusal rules, confirmation state, tool set, mode and `--json` contract
are unchanged.
