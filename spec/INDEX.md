## Goal
Add specific workflow instructions and the context of each state, and harden `bash` with a complex-script guard and a first-use destructive-delete confirmation.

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

## Decisions
- DECISION-1 | Image paste behavior follows pi's inline placeholder and attachment model
- DECISION-2 | Single allow-all mode, bash network parameter and extended Exa tools
- DECISION-3 | Harness rules from the empty-loop design
- DECISION-4 | Strict loop and stage gates
- DECISION-5 | Compact LAYOUT.md into a package and module map
- DECISION-6 | State context and bash guards

## Current task
- id: RIG-9
- goal: Add specific workflow instructions and the context of each state, and harden `bash` with a complex-script guard and a first-use destructive-delete confirmation.

## Next check
`RIG_MODEL=hy4-flash RIG_REASONING_EFFORT=max scripts/check --all` (workspace-wide, so a clean tree still proves the work) and `cargo test -p server --lib context::tests` and `cargo test -p tools --lib shell::bash` prove the state context and bash guards.

## Stop conditions
- `apps/server/src/context/workflow.md` names the context and artifact of each stage, kept in `lasting` and out of lean runs.
- Complex inline bash and first-use destructive deletes are refused with the specified remedies; the exact same delete command runs on the second call.
- No new tool, mode, approval prompt, exit code or `--json` event; `scripts/check` and `rig spec validate` are green.
