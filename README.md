# rig

Rig is a standalone Rust agent harness. One command runs a model through bash steps in a project directory, saves the trajectory every step, and records workflow marks in a per-project ledger. It carries the agent-state contract, playbooks, role definitions, skills, run-graph workflow, observation store, and Backlog task tracking without pi or mini-swe-agent.

## Build and test

```sh
export PATH="$HOME/.cargo/bin:$PATH"
cargo test
cargo build --release
```

## Documents

- [docs/knowledge.md](docs/knowledge.md): configuration variables, stores, CLI reference, workflow phases, smoke run.
- [docs/design.md](docs/design.md): components, module dependencies, state machines, versioned stores, trust boundaries, rejected options, gaps.
- [docs/harness-engineering.md](docs/harness-engineering.md): HARNESS-DB layers, LangChain anatomy, Anthropic long-running harness patterns, CAR split, sources.
- [harness/contract.md](harness/contract.md): instructions injected into every model session.
- [harness/playbooks/workflow.md](harness/playbooks/workflow.md): workflow entry playbook.
- [harness/HARNESS.md](harness/HARNESS.md): sensitive paths and open harness gaps.
- [AGENTS.md](AGENTS.md): entry point for agents working in this repository.
- [CHANGELOG.md](CHANGELOG.md): change history.
