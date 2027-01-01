## Goal
Keep `bash` guards safe on every command shape, including segments of only assignments or wrappers, without changing the guard rules, the tool set or the single allow-all mode.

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
- RIG-11 | Avoid the bash guard panic on assignment-only commands | Done

## Decisions
- DECISION-1 | Image paste behavior follows pi's inline placeholder and attachment model
- DECISION-2 | Single allow-all mode, bash network parameter and extended Exa tools
- DECISION-3 | Harness rules from the empty-loop design
- DECISION-4 | Strict loop and stage gates
- DECISION-5 | Compact LAYOUT.md into a package and module map
- DECISION-6 | State context and bash guards

## Current task
- id: RIG-11
- goal: Avoid the bash guard panic on assignment-only commands.

## Next check
`cargo test -p tools --lib shell::bash` and `RIG_MODEL=hy4-flash RIG_REASONING_EFFORT=max scripts/check` prove the empty-word guard fix, and `rig spec validate` proves the spec's shape. `cargo build --release --locked -p rig-cli` and `scripts/check --only size` prove the repaired binary fits the size cap.

## Stop conditions
- `packages/tools/src/shell/bash/guard.rs` handles segments with no command word left after stripping assignments and wrappers without panicking, and both guards keep their existing refusal and confirmation behaviour.
- Tests reproduce the `guard.rs:128` slice panic before the fix and pass after it, including through `BashTool::call`.
- No new tool, mode, approval prompt, exit code or `--json` event; `scripts/check` and `rig spec validate` are green.
