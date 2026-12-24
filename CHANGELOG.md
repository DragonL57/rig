# Changelog

## [Unreleased]

### TASK-1 feat: build the native Rust rig harness

- Native Rust `rig` CLI with `run`, `role`, `mark`, `next`, `graph`, `check-plan`, `ledger check`, `observe new|list|brief|check|resolve`, and `info`.
- Agent loop on the mini-swe-agent design: linear message list, one `bash` tool, independent `/bin/sh -c` subprocess actions, exception-driven exit flow, trajectory saved every step.
- OpenAI-compatible synchronous HTTP adapter (`ureq` with rustls) with timeout clamping, bounded retries, `Retry-After` handling, response body cap (`RIG_MAX_RESPONSE_BYTES`), format-error cap of 3, and secret redaction.
- Limits for steps, wall time, cost (with per-MTok prices), command timeout, and request timeout, owned by `Config::load`.
- Role runner with `version: 1` role front matter, contract plus role body, `<run-dir>/result.json`, and optional `--out` copy.
- Run-graph workflow with nine linear phases plus `stop`, skip rules, owning fail returns, two-round caps, plan-graph lint (unit fields, disjoint files, waits, cycles, Fan-out order, `Done when`, placeholders), and an exclusive-`flock` per-project ledger with `schema: 1`.
- Observation store with TOML `version = 1` headers, target validation, untracked local store, due threshold, archive moves, and git tracked-local checks.
- Harness asset home (`harness/`) with `version: 1` front matter: contract, `HARNESS.md`, task template, 18 playbooks, 7 role definitions, and 5 skills; `RIG_HOME` override.
- Documentation: `docs/harness-engineering.md`, `docs/design.md`, `docs/knowledge.md`, `README.md`, `AGENTS.md`, and Backlog decisions `decision-1` through `decision-4`.
