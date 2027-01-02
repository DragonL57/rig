---
id: RIG-10
title: Cloud prompt-cache hit rate
status: Done
created_date: 2027-01-01T00:00:00Z
updated_date: 2027-01-01T17:00:00Z
---

## Description
The compaction summary request appends the assistant reply, its tool results and its question after
the preceding request, and the provider adapters recomputed their four `cache_control` breakpoints
over all of it, moving marks onto newer messages and forcing a cold re-read of the shared prefix.
Add an internal `preserve_prefix: Option<usize>` on `contracts::chat::Request` carrying the preceding
request's message count, set by `Teller::tell` and `Forks::question`, and have the Anthropic and
OpenRouter adapters mark only that prefix and append the new messages unmarked. Separately, charge a
cache miss only for the incremental uncached input cost rather than the whole request's cost, and
document cloud cache tuning in the README and changelog. No new tool, mode, approval prompt, exit
code or `--json` event; the `--json` schema stays at 9.

## Acceptance Criteria
- [x] #1 A red test in `packages/providers/anthropic/src/request_tests.rs` and one in `packages/providers/openrouter/src/chat_tests.rs` prove that with `preserve_prefix` all four `cache_control` marks, including the one before the last assistant (`before`) and the fourth on the prior last turn, stay at their prior positions so the shared prefix is byte-identical; the appended question is unmarked. Check: `cargo test -p anthropic --lib request::tests` and `cargo test -p openrouter --lib chat::tests`
- [x] #2 `apps/cli/tests/suite/autocompact.rs` uses a host and a catalog-known `anthropic/` id as in `apps/cli/tests/suite/exec.rs` and asserts full-request equality of `model`, `tools` and the marked prefix between the request before the summary ask and the summary ask itself. Check: `cargo test -p rig-cli --test all suite::autocompact`
- [x] #3 `apps/server/src/spend/miss.rs`, `apps/server/src/spend.rs`, `apps/server/src/output.rs` and `apps/server/src/spend_tests.rs` report the incremental uncached-input cost of a miss, priced from the app's catalog via `Model::price` when known and prorated otherwise; the hit percentage remains in `rig spend`, and `--json` `SCHEMA` stays 9. Check: `cargo test -p server --lib spend::tests`
- [x] #4 `README.md` and `CHANGELOG.md` under `## Unreleased` describe steady model/effort/tools, `--autocompact` ceiling tuning and reading the hit rate from `rig spend`, with no mode or approval text. Check: `RIG_MODEL=hy4-flash RIG_REASONING_EFFORT=max scripts/check --all` and `cargo run --quiet --bin rig -- spec validate`

## Decisions
- Price a cache miss incrementally from the catalog while keeping the hit percentage: decided | user

## Touched rules
- H2-CONTEXT
- H3-GUARD
- H5-VERIFY
- H8-CTX
- L5-TEST

## Evidence
- #1 Red first: `cargo test -p anthropic --lib an_appended_question_keeps_every_mark_of_the_preceding_request_on_the_same_blocks` and `cargo test -p openrouter --lib an_appended_question_keeps_every_mark_of_the_preceding_request_on_the_same_messages` failed before the adapters preserved the prefix; `cargo check --workspace --all-targets` failed on missing `preserve_prefix` initializers.
- #1 `cargo test -p anthropic --lib request::tests`: 10 passed; `cargo test -p openrouter --lib chat::tests`: 36 passed.
- #2 `cargo test -p rig-cli --test all suite::autocompact`: 7 passed, including full-request prefix equality of `model`, `tools` and the marked prefix.
- #3 `cargo test -p server --lib spend::tests`: 9 passed, including a catalog-priced miss with nonzero `written_tokens`.
- #4 `RIG_MODEL=hy4-flash RIG_REASONING_EFFORT=max scripts/check --all`: 15 passed; release binary under the 10 MiB cap. `cargo run --quiet --bin rig -- spec validate`: `spec ok`.

## Final Summary
Done: `preserve_prefix: Option<usize>` on `contracts::chat::Request` keeps every mark of the preceding request byte-identical on compaction summary asks and fork questions; `rig spend` reports the incremental uncached-input cost of each miss while keeping the hit percentage; README and CHANGELOG document cloud cache tuning. All named checks and the full `scripts/check --all` are green, and `rig spec validate` reports `spec ok`.
