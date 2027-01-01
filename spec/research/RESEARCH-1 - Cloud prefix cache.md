---
id: RESEARCH-1
title: Cloud prefix cache
date: 2027-01-01
---

## Question
How close is rig's context management to Pi's `pi-prefix-cache-compaction` for cloud-only providers,
and what concrete gaps remain in cache hit rate and cost attribution?

## Sources
- `https://github.com/jagdeepsinghdev/pi-prefix-cache-compaction`
- `packages/agent/src/history/summary.rs`, `packages/agent/src/history.rs`, `packages/agent/src/agent/fitting.rs`
- `packages/providers/anthropic/src/request.rs`, `packages/providers/openrouter/src/chat.rs`, `packages/providers/openai/src/responses/request.rs`, `packages/providers/models/src/lib.rs`
- `apps/server/src/context/late.rs`, `apps/server/src/spend/miss.rs`, `apps/server/src/spend.rs`, `apps/server/src/output/json.rs`

## Findings
- Rig already freezes `now` once per session behind `Arc<LazyLock>`, computes tool specs once per
  task run, and appends the summary question to the exact prior typed prefix.
- Rig already emits `cached_tokens` in `--json` turn events and reports `percent(cached, input)` in
  `rig spend`, so the hit rate is measured; `SCHEMA` is 9.
- The remaining cache leak is the fourth `cache_control` breakpoint: both Anthropic `marked()` and
  OpenRouter `cached()` move it from the previous last message to the appended summary question,
  changing bytes inside the shared prefix and forcing a cold re-read of the recent tail.
- `apps/server/src/spend/miss.rs` sets `Miss::cost` to `spent.cost`, charging the full request
  (including cached input and output) as the cost of a miss.
- `takes_marks` hardcodes `anthropic/` and `qwen/` vendor prefixes; `cache.explicit` in the
  catalog covers other mechanisms (OpenAI breakpoints, Gemini's single mark), so it cannot replace
  the vendor rule without risking cache-write charges.
- Pi's warm-up and 70% background summary target multi-minute local GPU prefill; on hosted
  Anthropic Pi's own extension excludes `api.anthropic.com` because explicit breakpoints are
  managed by rig already.

## Open questions
- Whether a catalog-driven `cache_control` capability field is worth adding if more cloud vendors
  adopt four-breakpoint explicit caching; keep the vendor rule until then.
