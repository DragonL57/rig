# rig

Rig is a standalone Rust agent harness. One command runs a model through bash steps in a project directory, saves the trajectory every step, and records workflow marks in a per-project ledger. It carries the agent-state contract, playbooks, role definitions, skills, run-graph workflow, observation store, and Backlog task tracking without pi or mini-swe-agent.

## Install

Install `rig` and its harness assets with one command:

```sh
curl -fsSL https://raw.githubusercontent.com/DragonL57/rig/main/install.sh | sh
```

The installer downloads the release tarball for Linux or macOS on x86_64 or aarch64, verifies its checksum, installs `rig` to `$HOME/.local/bin/rig`, installs the harness assets to `$HOME/.local/share/rig/harness`, and prints both installed paths. `RIG_INSTALL_DIR` changes the prefix, `RIG_VERSION` pins a release tag, and `RIG_NO_MODIFY_PATH=1` skips the shell PATH edit, which edits one shell config file and prints the file and `source <file>` next step. After the PATH edit, reload the shell with the `source <file>` line the installer prints, or open a new shell.

Run `rig` in a project directory to start an interactive session. `rig chat` starts the session explicitly, and `rig run --task ...` stays the one-shot command. Rig needs `RIG_MODEL`, `RIG_API_BASE`, and either `RIG_API_KEY` or `RIG_API_KEY_FILE`; [docs/knowledge.md](docs/knowledge.md) lists all configuration variables and defaults.

## Build and test

```sh
export PATH="$HOME/.cargo/bin:$PATH"
cargo test
cargo build --release
```

## Workflow and roles

Work follows six stages, `plan` -> `plan-review` -> `build` -> `review` -> `verify` -> `commit`, with `stop` as a control phase outside the six graph nodes. `rig mark` appends those stages to the per-project `.rig/ledger.jsonl`, a JSONL ledger written under an exclusive `flock` that stores schema 1 and schema 2 records; schema 1 stays byte and behavior compatible, and schema 2 adds scope locking plus `Host: rig` and Budget declarations so `rig check-plan` can validate focused plans against the harness sensitive-path list; `rig next` and `rig graph` read it. Twelve role cards in `harness/agents/` cover planning, building, and review, and the orchestrator runs them directly as native `Agent` calls or background `rig role` shell jobs, with no saved workflow or script scheduler. Harness assets carry `version: 1` front matter and are read in place from `RIG_HOME`, with no pi-style rendering, include compilation, or sync step. [docs/knowledge.md](docs/knowledge.md) and [docs/design.md](docs/design.md) carry the full phase, legacy-compatibility, role, and override rules.

## Documents

- [docs/knowledge.md](docs/knowledge.md): configuration variables, stores, CLI reference, workflow phases, smoke run.
- [docs/design.md](docs/design.md): components, module dependencies, state machines, versioned stores, trust boundaries, rejected options, gaps.
- [docs/harness-engineering.md](docs/harness-engineering.md): HARNESS-DB layers, LangChain anatomy, Anthropic long-running harness patterns, CAR split, sources.
- [harness/contract.md](harness/contract.md): instructions injected into every model session.
- [harness/playbooks/workflow.md](harness/playbooks/workflow.md): workflow entry playbook.
- [harness/HARNESS.md](harness/HARNESS.md): sensitive paths and open harness gaps.
- [AGENTS.md](AGENTS.md): entry point for agents working in this repository.
- [CHANGELOG.md](CHANGELOG.md): change history.
