# AGENTS

Read [docs/knowledge.md](docs/knowledge.md) and [harness/contract.md](harness/contract.md) before work. `docs/knowledge.md` owns the layout, configuration variables, stores, CLI reference, and workflow phases. `harness/contract.md` holds the working rules injected into model sessions.

## Entry links

- Build and test commands live in [README.md](README.md).
- Task work follows [harness/playbooks/workflow.md](harness/playbooks/workflow.md); [docs/knowledge.md](docs/knowledge.md#cli-commands) lists the `rig mark`, `rig next`, `rig graph`, `rig check-plan`, and `rig ledger check` commands.
- Harness assets live in `harness/`; [harness/HARNESS.md](harness/HARNESS.md) lists sensitive paths and open gaps, and [docs/knowledge.md](docs/knowledge.md#harness-asset-layout-and-version-rule) states the asset version rule.
- Design, sources, and change history: [docs/design.md](docs/design.md), [docs/harness-engineering.md](docs/harness-engineering.md), [CHANGELOG.md](CHANGELOG.md).

## Decisions

Accepted decisions live in `backlog/decisions/` as `decision-1` through `decision-10`: native Rust harness, local-shell trust boundary, storage layout and versioning, at-rest data handling, native context compaction, native subagent tools, one-command install plus interactive mode, reasoning effort plus prompt cache support, reasoning-content replay, and TASK-17 scope locks plus focused rig budgets. Use the `backlog` CLI for task and decision files; the documented decision-body exception in [harness/playbooks/docs.md](harness/playbooks/docs.md) allows filling a created decision's Context, Decision, and Consequences sections by editing that file.
