# Changelog

## [Unreleased]

### TASK-2 feat: add native context compaction and subagent tools

- Automatic threshold compaction in `src/compact.rs` with structured `compaction-1` summaries, split-turn handling, summary projection, and `Model::summarize` in `src/model.rs`; settings `RIG_CONTEXT_WINDOW_TOKENS`, `RIG_COMPACT_RESERVE_TOKENS`, `RIG_COMPACT_KEEP_TOKENS`, and `RIG_COMPACT_MODEL`; a summarization failure ends the run with `ModelError` and content `compaction failed: ...`.
- Native in-process subagents in `src/subagent.rs`: `Agent`, `get_subagent_result`, and `steer_subagent` tools alongside `bash`; foreground and background execution on a fixed worker pool of `RIG_MAX_SUBAGENTS` threads with a FIFO queue cap; role front matter `allowed_subagents`; depth cap `RIG_SUBAGENT_DEPTH`; steering, resume, inherited context, background notifications, submit gate with skipped observations, cancellation, and per-launch accounting.
- Trajectory format `rig-1.1` with additive top-level `compactions` records and `info.stats` counters (`compactions`, `compaction_cost_usd`, `subagent_calls`, `subagent_steps`, `subagent_cost_usd`); subagent files under `<run-dir>/subagents/<agent-id>/`.
- Harness contract, playbooks, and role bodies updated to the native tools; decisions `decision-5` and `decision-6`; docs updated with compaction and subagent architecture, settings, stores, and limits.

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
