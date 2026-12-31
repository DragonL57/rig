## Goal
Cut release 0.3.0 with the harness rules, strict workflow, English-only docs and compact layout.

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

## Decisions
- DECISION-1 | Image paste behavior follows pi's inline placeholder and attachment model
- DECISION-2 | Single allow-all mode, bash network parameter and extended Exa tools
- DECISION-3 | Harness rules from the empty-loop design
- DECISION-4 | Strict loop and stage gates
- DECISION-5 | Compact LAYOUT.md into a package and module map

## Current task
- id: RIG-8
- goal: Cut release 0.3.0 with the version bump, changelog, checks, commit, tag and push.

## Next check
`RIG_MODEL=hy4-flash RIG_REASONING_EFFORT=max scripts/check --all --coverage` proves the release criteria before commit, tag and push.

## Stop conditions
- `[workspace.package] version` in `Cargo.toml` is `0.3.0` and `Cargo.lock` follows it; no code constant holds a version.
- `CHANGELOG.md` has a `## 0.3.0` section with the release notes and a fresh empty `## Unreleased` above it; `scripts/release-notes.sh 0.3.0` is non-empty.
- `scripts/check --all --coverage`, `cargo +1.89 check --workspace --all-targets --locked` and `rig spec validate` are green.
- Commit `Release 0.3.0` includes all pending files and the three untracked decision files, pushed to `main`, with tag `v0.3.0` pushed to origin.
