---
id: decision-5
title: 'TASK-2: native context compaction'
date: '2026-12-25T00:43:00Z'
status: accepted
---
## Context

TASK-1 left context compaction out of scope: the linear message list grew until a provider context-window error surfaced as `ModelError`. TASK-2 adds automatic compaction inside the agent loop with no new dependency, no manual compaction command, and no provider overflow retry beyond the explicit compaction failure path. The raw trajectory must stay complete for audit while the model request stays inside the window.

## Decision

Compaction runs automatically before each model query when the estimated context exceeds `context_window_tokens - compact_reserve_tokens` (strict `>`). Settings live in `Limits` and resolve from `RIG_CONTEXT_WINDOW_TOKENS` (default 200000), `RIG_COMPACT_RESERVE_TOKENS` (default 16384), `RIG_COMPACT_KEEP_TOKENS` (default 20000), and `RIG_COMPACT_MODEL` (optional, blank unset). A window of 0 disables compaction and skips window/reserve/keep validation; otherwise the window must exceed reserve plus keep and keep must be above 0.

`src/compact.rs` is a pure engine: `estimate_context_tokens` uses the last assistant usage baseline plus trailing message estimates, `should_compact` applies the threshold, `plan_compaction` picks a user or assistant cut point never at a tool message and marks a split turn when the cut is an assistant message with a preceding user message after the start, `build_summary_prompt` renders versioned `compaction-1` prompts with structured sections and 2000-char tool-result truncation, and `project_messages` returns the system message, a fixed `<summary>` user wrapper, and the kept suffix while excluding exit messages. Raw messages stay untouched. A split turn makes two summarization calls (History or Update, then TurnPrefix) and merges them into one record.

`Agent` calls `Model::summarize` with the optional `compact_model` override; `OpenAiModel::summarize` sends system and user messages with no tools, applies the same retry, status, timeout, and response-cap rules as `query`, and rejects `finish_reason == "length"`, tool calls, and empty content. Summary text is redacted before storage, projection, and recording. Any summarization error, or a missing plan or empty history span, finishes the run with `ModelError` and redacted content `compaction failed: ...` with no state mutation. Trajectory format bumps to `rig-1.1` with additive top-level `compactions` records and `info.stats` counters (`compactions`, `compaction_cost_usd`, `subagent_calls`, `subagent_steps`, `subagent_cost_usd`); no reader in rig parses trajectory files, so old `rig-1.0` run directories stay untouched and rollback is reverting the binary.

## Consequences

The model request context is capped at the summary plus the kept suffix while raw messages grow linearly for audit; this accepted scale limit is recorded in `docs/knowledge.md` and `docs/design.md`. Compaction cost adds to the run cost and to `info.stats.compaction_cost_usd`. A provider context-window error still surfaces as `ModelError` with no overflow retry. Alternative rejected: an external compaction binary (dependency, no audit) and a manual `/compact` command (out of scope). The prompt version `compaction-1` is written to every record so a future prompt change can be audited against stored summaries.

