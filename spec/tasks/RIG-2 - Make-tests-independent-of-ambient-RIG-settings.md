---
id: RIG-2
title: Make tests independent of ambient RIG_* settings
status: Done
created_date: 2026-12-31T09:15:00Z
updated_date: 2026-12-31T09:50:00Z
---

## Description
Clap reads `RIG_PROVIDER`, `RIG_MODEL` and `RIG_REASONING` from the environment, and other code reads further `RIG_*` settings. A test that asserts those options are unset fails whenever the person's shell exports `RIG_MODEL` or a reasoning variable, as happened with `RIG_MODEL=hy4-flash` and `RIG_REASONING_EFFORT=max`. The immediate CLI and spec-cue tests now assert against the ambient values and write inside the project root whose name derives the spec code. The remaining work is to audit the rest of the suite for the same assumption so `scripts/check` passes in any shell.

## Acceptance Criteria
- [x] #1 Every test in `apps/server/src` and `apps/cli/tests` that parses command-line options accounts for ambient `RIG_*` environment variables; check: `RIG_PROVIDER=openai RIG_MODEL=hy4-flash RIG_REASONING=max RIG_SPEC=off RIG_DECISION_MODEL=ambient/decision RIG_REASONING_EFFORT=max scripts/check`
- [x] #2 No test fixture writes outside the project root passed to `spec::validate` or `spec::init`, and legacy `TASK-<n>` files migrate without being skipped or duplicating numbers; check: `cargo test -p server spec:: && cargo test -p server commands::run::spec`

## Decisions
- Clear ambient `RIG_*` values in tests instead of assuming an unset environment: decided | failed check

## Touched rules
- L4-ARCH
- L5-TEST

## Evidence
- #1 `rg -n 'env = "RIG_' apps/server/src/cli.rs`: clap reads `RIG_PROVIDER`, `RIG_MODEL`, `RIG_REASONING`, `RIG_DECISION_MODEL` and `RIG_SPEC` from the environment.
- #1 `env | rg '^RIG_'`: this shell exports `RIG_MODEL=hy4-flash` and `RIG_REASONING_EFFORT=max`, which made `cli::tests::a_prompt_runs_with_its_options` fail on every run.
- #1 `RIG_PROVIDER=openai RIG_MODEL=hy4-flash RIG_REASONING=max RIG_SPEC=off RIG_DECISION_MODEL=ambient/decision RIG_REASONING_EFFORT=max cargo test -p server --lib`: 701 passed, 0 failed.
- #2 `cargo test -p server --lib spec::`: 90 passed, 0 failed; includes `legacy_task_files_are_validated`, `legacy_task_files_report_their_own_problems`, `derived_and_legacy_ids_cannot_cross_match`, `next_number_counts_legacy_task_ids` and `init_does_not_duplicate_a_legacy_task_number`.

## Final Summary
The full audit found no remaining test that assumes ambient `RIG_*` variables are unset: `cli_tests.rs` compares parses against the ambient values and every binary invocation in `apps/cli/tests` clears the environment through `Home::isolate`. The remaining risk was migration from the old fixed `TASK-<n>` ids: `spec/layout.rs::file_id` now reads any alphanumeric id prefix from the filename, `frontmatter_id` and commit subjects scan id-shaped tokens generically, and `spec/validate/folder.rs` checks each file's id against its own prefix. No project code is hardcoded, so `flowdown` keeps `FLOW-<n>` while legacy `TASK-<n>` files are validated and numbered during migration.
