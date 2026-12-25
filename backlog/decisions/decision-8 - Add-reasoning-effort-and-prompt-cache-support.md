---
id: decision-8
title: Add reasoning effort and prompt cache support
date: '2026-12-25T07:42:47Z'
status: accepted
---
## Context

<!-- SECTION:CONTEXT:BEGIN -->
TASK-4 adds model request controls and cache visibility for the Command Code provider. Its `/provider/v1/chat/completions` endpoint accepts a `reasoning_effort` body field (off, low, medium, high, xhigh, max) and requires one stable printable-ASCII `CommandCode-Session-Id` header per conversation for GOAT/Pro/Max accounts, using it for prompt-cache affinity; responses report `usage.prompt_tokens_details.cached_tokens`. Before this change rig never sent reasoning_effort or a session id, dropped cached token counts from usage, cost, statistics, and output, and died on invalid UTF-8 stdin.
<!-- SECTION:CONTEXT:END -->

## Decision

<!-- SECTION:DECISION:BEGIN -->
Add `RIG_REASONING_EFFORT` (blank unset, trimmed and lowercased against the six allowed values, invalid fails at config load), stored in `Limits.reasoning_effort` and sent as `reasoning_effort` on query and summarize requests when set. `OpenAiModel` owns one 36-character UUID v4 session id generated from /dev/urandom with a time/pid/counter fallback, sends it as `CommandCode-Session-Id` on every query and summarize request, and exposes `Model::rotate_session_id` (default no-op); `Agent::reset_session` rotates it so /clear starts a new conversation, while each run, role, and subagent constructs a new model and id. Parse `usage.prompt_tokens_details.cached_tokens` as a non-negative integer not exceeding `prompt_tokens`; add `Usage.cached_tokens`, carry it through `usage_json`, compaction usage, trajectory `info.stats`, and `RunOutcome`. `Usage::cost_usd` takes an optional cache-read price: uncached prompt tokens use the input price, cached tokens use `RIG_CACHE_READ_COST_PER_MTOK` (defaulting to the input price when unset), and completion tokens use the output price; `RIG_COST_LIMIT` still requires only input and output prices. Print `cache_hit: <pct>% (<cached>/<prompt> prompt tokens)` when prompt tokens are nonzero and add prompt_tokens and cached_tokens to RoleReport. Interactive stdin is read as bytes and decoded with `String::from_utf8_lossy`; invalid UTF-8 prints `rig: input contained invalid UTF-8; invalid bytes replaced` to stderr and the lossy line runs as a task, keeping the session open while real I/O errors still exit with `cannot read stdin`.
<!-- SECTION:DECISION:END -->

## Consequences

<!-- SECTION:CONSEQUENCES:BEGIN -->
Every conversation gets a stable session id and cache accounting, and cached input is priced at the cache-read rate. The session id appears in trajectory `info.model.session_id`; it is not secret. The reasoning effort and cache-read price are recorded in trajectory limits and inherited by subagents. Cached token counts are additive additions to `Usage`, trajectory stats, and RoleReport; old trajectories remain readable because readers ignore unknown fields. An invalid UTF-8 input line is lossily decoded and reported on stderr rather than ending the session. Changing the session-id lifecycle, header name, reasoning-effort allowlist, or cache-price default needs a new decision.
<!-- SECTION:CONSEQUENCES:END -->

## Alternatives

<!-- SECTION:ALTERNATIVES:BEGIN -->
A local response cache was rejected because the provider owns the prompt cache and the client should not serve stale outputs. A `prompt_cache_key` body field was rejected because the provider documents `CommandCode-Session-Id` as the conversation identifier and cache-affinity header. A CLI flag for reasoning effort was rejected for scope; the env variable covers runs, roles, chat, and subagents from one place. Dropping invalid-UTF-8 lines or exiting the session was rejected because the owner's typed prompt may contain one stray byte and losing the session is the reported bug.
<!-- SECTION:ALTERNATIVES:END -->

