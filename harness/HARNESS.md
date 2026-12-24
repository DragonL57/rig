---
version: 1
---
# Harness work

Notes for rig's native harness: open gaps, out-of-scope v1 items, sensitive paths, and settled pointers.

## Open gaps and out-of-scope v1 items

V1 does not include sandbox or container isolation, network policy, MCP tools, browser or web search tools, UI skills, context compaction beyond observation truncation, a workspace manager, remote git operations, tool-layer enforcement of read-only reviewer roles, or Windows.

## Sensitive paths

A change touching one of these waits for the owner's own read before sync or commit:

- `harness/contract.md`
- `harness/HARNESS.md`
- `harness/agents/`
- `harness/playbooks/`
- `harness/skills/`
- `harness/templates/task.md`
- `src/cli.rs`
- `src/roles.rs`
- `docs/design.md`
- `docs/harness-engineering.md`

## Settled

- `docs/design.md` holds the component and module map, data flow, run-loop and workflow state machines, store versions and retention, and trust boundaries.
- `docs/knowledge.md` holds the project knowledge.
- Loop trail: `.rig/loops/` is untracked, per project, owned by `harness/playbooks/loop.md`, kept by the owner, and deleted with the project's `.rig` directory.
