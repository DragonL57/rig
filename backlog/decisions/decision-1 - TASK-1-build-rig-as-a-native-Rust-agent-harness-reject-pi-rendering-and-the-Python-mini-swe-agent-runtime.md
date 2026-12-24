---
id: decision-1
title: >-
  TASK-1: build rig as a native Rust agent harness; reject pi rendering and the
  Python mini-swe-agent runtime
date: '2026-12-24T16:34:00Z'
status: accepted
---
## Context

TASK-1 reimplements the agent-state rig setup as rig's own native harness. The existing setup renders a contract, playbooks, role definitions, and skills into a pi host and depends on pi extensions and a Python mini-swe-agent stack. That runtime adds a foreign host, a Python dependency, and a rendering step that must stay synchronized with the sources. The task asks for a standalone runtime that carries the same contract, playbooks, roles, skills, run-graph ledger, observation store, and Backlog tracking.

## Decision

Build rig as a native Rust agent runtime. The `rig` binary owns the CLI, the agent loop, the OpenAI-compatible model adapter, the bash environment, the role runner, the workflow ledger, the observation store, and the harness asset home under `harness/`. The loop follows the mini-swe-agent design: one linear message list, one bash tool, independent subprocess actions, an exception-driven exit flow, and a trajectory saved every step. The model transport is synchronous HTTP through `ureq` with rustls and certificate verification, with bounded retries and response caps.

## Consequences

Alternatives rejected: pi rendering and pi extensions as the runtime, because rig is its own harness with its own CLI, loop, and environment and adds no dependency on pi; and shelling out to the Python mini-swe-agent stack, because it adds a Python runtime and breaks the native Rust goal. Constraint: no dependency on pi, pi extensions, mini-swe-agent, or a host extension loader; the only runtime dependencies are the Rust crates pinned in `Cargo.lock` (clap, serde, serde_json, ureq with rustls, time, toml, libc). Cost: rig maintains its own loop, adapter, and environment; v1 omits sandbox or container isolation, network policy, MCP, browser and web search tools, UI skills, context compaction beyond observation truncation, the workspace manager, remote git operations, tool-layer read-only enforcement for reviewers, and Windows. The trade is a self-contained harness with one asset home and one runtime contract.
