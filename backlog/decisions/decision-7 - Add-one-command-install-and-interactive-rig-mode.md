---
id: decision-7
title: Add one-command install and interactive rig mode
date: '2026-12-25T02:56:27Z'
status: accepted
---
## Context

<!-- SECTION:CONTEXT:BEGIN -->
TASK-3 adds one-command install and interactive rig mode. Rig required a source checkout, cargo, and target/release/rig with RIG_HOME pointing at the repository harness; bare rig printed clap help. The repository is public, so a curl installer can fetch GitHub Release tarballs.
<!-- SECTION:CONTEXT:END -->

## Decision

<!-- SECTION:DECISION:BEGIN -->
Ship install.sh that downloads rig-<version>-<target>.tar.gz and SHA256SUMS from GitHub Releases, verifies the selected asset checksum, and installs the binary to RIG_INSTALL_DIR/bin/rig and the harness to RIG_INSTALL_DIR/share/rig/harness (default RIG_INSTALL_DIR is $HOME/.local). The latest tag follows the fixed https://github.com/DragonL57/rig/releases/latest URL. Release artifacts are built by .github/workflows/release.yml for Linux and macOS on x86_64 and aarch64. Harness home resolution (harness::resolve_home_with) order is RIG_HOME, then harness next to the installed binary (../share/rig/harness), then the repository layout (../../harness), then the XDG data directory, then the compile-time repo harness (default_home()), always tried last. Bare rig with a terminal starts an interactive session; bare rig with piped stdin runs one task; rig chat starts the session regardless of stdin. Agent::finish always pushes the exit message; Agent::run_turn continues one session across turns with messages, compaction, and cost retained, per-turn step and wall limits reset, and prior exit messages stripped before appending the next user prompt; subagent worker teardown happens at session close. In session mode a Submitted turn does not wait for pending background subagents; they keep running and their results arrive on a later turn, while /exit or EOF cancels pending children in close_session. Rendered user prompts are redacted through the model before entering messages in single-run and session turns.
<!-- SECTION:DECISION:END -->

## Consequences

<!-- SECTION:CONSEQUENCES:BEGIN -->
Installed binaries work without RIG_HOME. One-command install needs a v* tag so the release workflow publishes assets. Interactive sessions reuse one run directory and overwrite trajectory.json each turn; raw messages grow until /clear. The default interactive mode and harness-home resolution order are recorded decisions; changing them needs a new decision.
<!-- SECTION:CONSEQUENCES:END -->

## Alternatives

<!-- SECTION:ALTERNATIVES:BEGIN -->
Cargo-only installer rejected because it needs a Rust toolchain on the user machine. pi-style managed release launcher rejected because the binary resolves its sibling share/rig/harness directly. Full TUI rejected for scope and new dependencies.
<!-- SECTION:ALTERNATIVES:END -->

