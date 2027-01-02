## Goal
Revise rig's workflow and rules to capture intent, criteria, decisions and evidence, give invariants scope, provenance and an owner, and enforce spec validation in CI.

## Architecture
Layered Rust workspace: `contracts`, `agent`, tools and providers, `protocol`, `queue`, `session`, composed by `apps/server`, `apps/tui` and `apps/cli`; the binding rules are in `spec/ARCHITECTURE.md` and the repository's `AGENTS.md` and `ARCHITECTURE.md`.

## Tasks
- RIG-1 | Paste images from clipboard | Done
- RIG-2 | Make tests independent of ambient RIG_* settings | Done
- RIG-3 | Convert WSLg BMP clipboard pictures to PNG | Done
- RIG-4 | Single mode, bash network parameter and extended Exa tools | Done
- RIG-5 | Revise the harness rules, workflow and architecture design | Done
- RIG-6 | Strict loop and stage gates | Done
- RIG-7 | Remove Chinese README and compact LAYOUT.md | Done
- RIG-8 | Release 0.3.0 | Done
- RIG-9 | State context and bash guards | Done
- RIG-10 | Cloud prompt-cache hit rate | Done
- RIG-11 | Avoid the bash guard panic on assignment-only commands | Done
- RIG-12 | Review capture, invariants and evidence | Done

## Decisions
- DECISION-1 | Image paste behavior follows pi's inline placeholder and attachment model
- DECISION-2 | Single allow-all mode, bash network parameter and extended Exa tools
- DECISION-3 | Harness rules from the empty-loop design
- DECISION-4 | Strict loop and stage gates
- DECISION-5 | Compact LAYOUT.md into a package and module map
- DECISION-6 | State context and bash guards
- DECISION-7 | Preserve the marked prefix on the compaction summary request
- DECISION-8 | Review capture, invariants and evidence

## Current task
- id: RIG-12
- goal: Revise rig's workflow and rules to capture intent, criteria, decisions and evidence, give invariants scope, provenance and an owner, and enforce spec validation in CI.

## Next check
`RIG_MODEL=hy4-flash RIG_REASONING_EFFORT=max scripts/check --all` (workspace-wide, so a clean tree still proves the work), `cargo test -p server --lib spec::validate::tests`, `cargo test -p server --lib context::tests`, `sh scripts/checks/check_test.sh` and `cargo run --quiet --locked --offline --bin rig -- spec validate`.

## Stop conditions
- Every rule in `spec/ARCHITECTURE.md` carries Scope, Provenance and Owner enforced by `rig spec validate`, the `<spec_data>` pointer carries the whole `## Rules` section, and CI runs `scripts/check --only spec`.
- Each task carries `## Decisions` with outcomes and sources, and each acceptance criterion pairs with its evidence; validation rejects a missing section.
- `apps/server/src/context/workflow.md` captures corrections and decisions during the run, makes stage 5 adversarial with recorded disagreements, and keeps human skim/settle/reopen without adding a gate.
- No new tool, mode, approval prompt, exit code or `--json` event; `scripts/check` and `rig spec validate` are green.
