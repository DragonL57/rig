---
version: 1
---
# Harness work

Notes for rig's native harness: open gaps, out-of-scope v1 items, sensitive paths, and settled pointers.

## Open gaps and out-of-scope v1 items

Rig does not include sandbox or container isolation, network policy, MCP tools, browser or web search tools, UI skills, a workspace manager, remote git operations, tool-layer enforcement of read-only reviewer roles, scheduled or RPC subagents, persistent subagent memory, a manual compaction command, saved workflow or script orchestration of role waves, a separate fallback role, or Windows. Context compaction and native in-process subagents (`Agent`, `get_subagent_result`, `steer_subagent`) are implemented; see `docs/knowledge.md` for settings and stores.

## Roles and orchestration

The harness defines twelve roles under `harness/agents/`: `implementer`, `scout`, `planner`, `plan-critic`, `review-coordinator`, `spec-reviewer`, `taste-reviewer`, `test-reviewer`, `docs-reviewer`, `uiux-reviewer`, `security-reviewer`, and `performance-reviewer`. Orchestration is direct native `Agent` fan-out in one message or background `rig role` shell jobs; no saved workflow or script orchestrates the scout, planner, plan-critic, implementer, or reviewer waves, and no separate fallback role exists. The implementer is the only editing role; reviewer roles are read-only by instruction, not by tool-layer enforcement.

Focused mode follows `harness/contract.md` (`Focused mode`); current spawn has no host turn/count enforcement, so actual host budget enforcement and live speedup are UNVERIFIED. Symlink and case-insensitive filesystem aliases remain UNVERIFIED limits of focused sensitive-path matching.

## Sensitive paths

Harness-home assets are read in place when a product session uses them; the owner-read gate applies to every listed path. A change touching one of these paths waits for the owner's own read of the exact diff before any sync or commit and before any product session relies on the edited asset:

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
