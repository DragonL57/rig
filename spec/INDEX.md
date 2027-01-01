## Goal
Optimize the cloud prompt-cache hit rate: keep the marked prefix byte-identical on the compaction summary request, report the true incremental cost of cache misses, and document cache-aware cloud operation.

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

## Decisions
- DECISION-1 | Image paste behavior follows pi's inline placeholder and attachment model
- DECISION-2 | Single allow-all mode, bash network parameter and extended Exa tools
- DECISION-3 | Harness rules from the empty-loop design
- DECISION-4 | Strict loop and stage gates
- DECISION-5 | Compact LAYOUT.md into a package and module map
- DECISION-6 | State context and bash guards
- DECISION-7 | Preserve the marked prefix on the compaction summary request

## Current task
- id: RIG-10
- goal: Optimize the cloud prompt-cache hit rate: keep the marked prefix byte-identical on the compaction summary request, report the true incremental cost of cache misses, and document cache-aware cloud operation.

## Next check
`RIG_MODEL=hy4-flash RIG_REASONING_EFFORT=max scripts/check --all` (workspace-wide, so a clean tree still proves the work), `cargo test -p anthropic --lib request::tests`, `cargo test -p openrouter --lib chat::tests`, `cargo test -p server --lib spend::tests` and `cargo test -p rig-cli --test all suite::autocompact` prove the prefix preservation and miss-cost fixes.

## Stop conditions
- The compaction summary request keeps the prior request's `model`, `tools` and cache marks on the shared prefix; only the summary question is new.
- `rig spend` attributes the incremental uncached-input cost to a cache miss instead of the full request cost; cache hit percentage stays in the report.
- `README.md` and `CHANGELOG.md` describe the cloud cache tuning and `rig spend` hit rate.
- No new tool, mode, approval prompt, exit code or `--json` event; `scripts/check` and `rig spec validate` are green.
