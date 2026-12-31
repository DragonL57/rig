---
id: RIG-2
title: Make tests independent of ambient RIG_* settings
status: Todo
created_date: 2026-12-31T09:15:00Z
updated_date: 2026-12-31T09:15:00Z
---

## Description
Clap reads `RIG_PROVIDER`, `RIG_MODEL` and `RIG_REASONING` from the environment, and other code reads further `RIG_*` settings. A test that asserts those options are unset fails whenever the person's shell exports `RIG_MODEL` or a reasoning variable, as happened with `RIG_MODEL=hy4-flash` and `RIG_REASONING_EFFORT=max`. The immediate CLI and spec-cue tests now assert against the ambient values and write inside the project root whose name derives the spec code. The remaining work is to audit the rest of the suite for the same assumption so `scripts/check` passes in any shell.

## Acceptance Criteria
- [ ] #1 Every test in `apps/server/src` and `apps/cli/tests` that parses command-line options accounts for ambient `RIG_*` environment variables; check: `RIG_MODEL=hy4-flash RIG_REASONING_EFFORT=max scripts/check`
- [ ] #2 No test fixture writes outside the project root passed to `spec::validate` or `spec::init`; check: `cargo test -p server spec:: && cargo test -p server commands::run::spec`

## Touched rules
- L4-ARCH
- L5-TEST

## Evidence
- `rg -n 'env = "RIG_' apps/server/src/cli.rs`: clap reads `RIG_PROVIDER`, `RIG_MODEL`, `RIG_REASONING`, `RIG_DECISION_MODEL` and `RIG_SPEC` from the environment.
- `env | rg '^RIG_'`: this shell exports `RIG_MODEL=hy4-flash` and `RIG_REASONING_EFFORT=max`, which made `cli::tests::a_prompt_runs_with_its_options` fail on every run.

## Final Summary
Left as a todo for a full hermeticity pass over the test suite. The two failures seen in this session are fixed so the current change passes `scripts/check`, while the wider audit of `RIG_*` assumptions stays open here.
