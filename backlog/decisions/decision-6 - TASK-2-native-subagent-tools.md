---
id: decision-6
title: 'TASK-2: native subagent tools'
date: '2026-12-25T00:43:00Z'
status: accepted
---
## Context

TASK-1 delegated roles only by shelling out `rig role` background jobs, with no live steering, no in-process result lookup, and no submit gate. TASK-2 adds native in-process subagent tools alongside `bash`: `Agent`, `get_subagent_result`, and `steer_subagent`. Out of scope: scheduled subagents, workflow scripting, `@agent` mentions, cross-extension RPC, UI views, worktree or container isolation, persistent subagent memory, and Windows.

## Decision

`src/subagent.rs` owns validation, resolution, accounting, storage, and redaction through `SubagentManager`; a `SubagentLauncher` only builds and runs a child `Agent` from a resolved `LaunchRequest`. `AgentConfig` stays unchanged; `RunMetadata { model, task_id, cwd, harness_home }` carries the run context. Tool schemas come from one `ToolSpec` table in `src/model.rs` that drives OpenAI request schemas, `parse_actions`, and format-error wording; `ToolSet` is `bash_only` or `all`. The main `rig run` session always gets all four tools; a role gets subagent tools only when its front matter sets `allowed_subagents` to `all`, `*`, or a role list and the depth cap `RIG_SUBAGENT_DEPTH` (default 2, root depth 0) is not reached. Shipped roles keep `allowed_subagents` unset (none).

Background runs use a fixed worker pool of `RIG_MAX_SUBAGENTS` threads (default 8, 1..=32) with a FIFO pending queue capped at four times that count; a spawn beyond the cap returns the named tool observation error `subagent queue full`. Agent ids are `<role>-<n>` with one run-wide monotonic counter across foreground and background; optional names are unique across the run. Each launched child writes `<run-dir>/subagents/<agent-id>/trajectory.json` and the manager writes `result.json` for every finished child, including a queued child cancelled before launch (`trajectory: null`). Foreground calls run inline and return their result; background results are delivered once as a `Background subagent results:` user message before the next query, and a bash submit marker defers while any background child is queued, running, or finished-undelivered, filling skipped observations for later tool calls in the same batch. Resume keeps the same id and role, restores the stored `SessionSnapshot`, and rejects unknown, running, role-mismatched, or `inherit_context` combinations. Steering queues redacted messages for queued or running children and rejects finished or unknown ones. Accounting tracks cumulative totals and unaccounted deltas per record so each launch is counted once; parallel background spend may exceed the parent cost cap until completion roll-up, which is documented in `docs/knowledge.md`.

## Consequences

Subagents share the parent working directory and the shared checkout; there is no worktree or container isolation, and tool-layer read-only enforcement for reviewer roles remains out of scope. The manager redactor and child model redactor both apply the API key redaction to stored sessions, results, notifications, steering messages, and observations. The worker pool bounds concurrency and queue memory; nested foreground children spawning background children on the same manager do not deadlock because the manager never holds its state lock across launcher calls, waits, or file I/O. Alternative rejected: shelling `rig role` background jobs (process overhead, no live steering, result lookup, or submit gate), an external compaction binary, and an async runtime (a fixed std worker pool bounds the background queue). The trajectory format bump to `rig-1.1` records the additive `compactions` array and `info.stats` subagent counters; rollback is reverting the binary because no reader parses trajectory files.

