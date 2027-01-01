---
id: DECISION-7
title: Preserve the marked prefix on the compaction summary request
date: 2027-01-01
---

## Context
The owner uses cloud LLM providers only and asked how to optimize rig's prompt-cache hit rate as
Pi's `pi-prefix-cache-compaction` extension does. Rig already froze `now` per session, kept tool
specs stable per task run and appended the summary question to the exact prior typed conversation,
but its provider adapters recomputed the four `cache_control` breakpoints over the whole growing
conversation. Compaction asks append the assistant reply, its tool results and the summary question
after the prior request, so the marks on the preceding request moved onto newer messages and the
server re-read the shared prefix. `rig spend` also charged the full cost of a request that missed
the cache as the cost of the miss.

## Decision
- Add `preserve_prefix: Option<usize>` to `contracts::chat::Request`: the number of messages in the
  preceding request, whose cache marks must stay byte-identical. `Agent::run` records that length in
  `Fit` before each request; `Teller::tell` sets `preserve_prefix: Some(fit.sent)` for compaction
  summary asks, and `Forks::question` sets it to `last.asked.len()` for fork questions. Both the
  Anthropic `conversation()` and OpenRouter `messages()` split the conversation at that index, mark
  the prefix and append the new messages unmarked, so all four marks and every byte of the shared
  prefix match the preceding request and only what is new is prefilled (H2-CONTEXT, H8-CTX).
- Compute a cache miss's cost as the incremental uncached-input cost: price the whole input with
  `Model::price` from the app's catalog and subtract the same request priced with all of its input
  read from the cache, so the band rates come from the catalog and written tokens are counted once
  at the write rate; where the model is unknown, prorate `spent.cost * uncached / input`.
  `Output::new` passes the app's catalog into
  `spend::Streams`, which keeps `spend` free of a module cycle with `providers`. Report the miss
  total in `rig spend` and live miss notes; the hit percentage stays and `--json` `SCHEMA` stays 9
  (H5-VERIFY).
- Keep explicit `takes_marks` vendor eligibility: the catalog's `cache.explicit` also describes
  OpenAI's own breakpoint field and Gemini's single-mark mode, so using it directly would add
  marks that some hosts bill as writes or refuse.

## Alternatives
- Port Pi's captured raw HTTP request, 14-day disk cache and 1-token warm-up: rejected because
  rig already rebuilds the exact typed prefix without storing credentials on disk, and a warm-up
  adds a paid request on hosted APIs where explicit breakpoints already cache the new prefix.
- Drive breakpoint eligibility from `cache.explicit`: rejected because the data mixes OpenAI's
  breakpoint mechanism with OpenRouter's single-mark Gemini mode; the existing vendor rule avoids
  cache-write charges on models that do not take four `cache_control` marks.
- Raise the default `--autocompact` ceiling or change the 90%/30% fit constants: rejected because
  it changes behaviour for every model and window without a measurement from the new miss-cost
  report; the README now gives the tuning guidance instead.

## Consequences
Cloud users on Anthropic and Qwen/OpenRouter-compatible hosts get a full prefix-cache hit on the
summary and fork question requests, including the recent tail, and an honest incremental cost for
each miss. OpenAI Responses needs no adapter change because it has no explicit breakpoints and
keeps earlier input
items byte-identical. The internal `Request` field changes constructors in provider tests and
fakes; no public CLI flag, tool, mode, exit code or `--json` event is added, and `SCHEMA` stays 9.

## Touched rules
- H2-CONTEXT
- H5-VERIFY
- H8-CTX
- L5-TEST
