---
id: TASK-4
title: Add reasoning effort, prompt cache support, and resilient REPL input
status: Done
assignee:
  - '@thelong'
created_date: '2026-12-25T04:33:26Z'
updated_date: '2026-12-25T10:16:05Z'
labels: []
dependencies: []
ordinal: 4000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Add RIG_REASONING_EFFORT and prompt-cache session/usage support for the Command Code provider, expose cache hit statistics and cache-aware cost, and keep the interactive REPL alive when stdin contains invalid UTF-8. Reported by the owner: the REPL exited with 'cannot read stdin: stream did not contain valid UTF-8' on the second line.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 RIG_REASONING_EFFORT accepts off, low, medium, high, xhigh, max (blank unset, invalid errors naming the variable and values) and is sent as reasoning_effort on query and summarize requests.
- [x] #2 Every model query and summarize request sends CommandCode-Session-Id; OpenAiModel generates one printable UUID per model instance, Agent::reset_session rotates it, and trajectory info.model records it.
- [x] #3 Usage parses prompt_tokens_details.cached_tokens with validation; Usage.cost_usd takes an optional cache-read price defaulting to the input price; RIG_CACHE_READ_COST_PER_MTOK validates and RIG_COST_LIMIT still needs only input and output prices.
- [x] #4 Agent stats and RunOutcome track prompt, completion, and cached tokens across turns, format errors, and compaction; trajectory info.stats includes them; reset clears them.
- [x] #5 rig run, rig chat, and rig role print cache_hit: <pct>% (<cached>/<prompt> prompt tokens) when prompt_tokens > 0; RoleReport/result.json add prompt_tokens and cached_tokens.
- [x] #6 rig chat decodes stdin lines lossily, warns on stderr about invalid UTF-8, keeps the session open, and runs the lossy line; real I/O errors still fail naming cannot read stdin.
- [x] #7 tests/config.rs, tests/model_http.rs, tests/model_tools.rs, tests/agent_loop.rs, and tests/cli.rs cover the invariants; docs/knowledge.md, docs/design.md, CHANGELOG.md, decision-8, AGENTS.md, and docs/harness-engineering.md are updated; cargo test and cargo build --release pass; rig check-plan TASK-4 exits 0.
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
## Goal and scope

Add model-request controls and visibility for the Command Code provider: a validated `RIG_REASONING_EFFORT` setting sent as `reasoning_effort`, a stable per-conversation `CommandCode-Session-Id` header (required by the provider and used for prompt-cache affinity), and cache-aware usage, pricing, statistics, and output. Also fix the reported one-shot REPL failure: an input line with invalid UTF-8 must warn and continue instead of ending the session.

### Interpretation and defaults

- Reasoning effort: `RIG_REASONING_EFFORT` is optional; empty or whitespace means unset; the trimmed, lowercased value must be one of `off`, `low`, `medium`, `high`, `xhigh`, `max`; any other value is a config error naming `RIG_REASONING_EFFORT` and the allowed values. When set it is sent as `"reasoning_effort"` in both query and summarize request bodies; when unset the field is absent. The value lives in `Limits.reasoning_effort` so child subagents inherit it and the trajectory records it. No CLI flag.
- Session header: `OpenAiModel` owns one session id per model instance (one conversation): a 36-character UUID v4 generated from `/dev/urandom` (a short or failed `/dev/urandom` read takes the fallback, which formats a time/pid/counter-derived 36-character UUID v4 with the version and variant bits set), printable ASCII, at most 256 characters. Every query and summarize request sends `CommandCode-Session-Id: <id>`. `Model::rotate_session_id` has a default no-op and `OpenAiModel` replaces the id with a fresh one; `Agent::reset_session` calls it, so `/clear` starts a new id. `ModelConfig.session_id` seeds the id; `OpenAiModel` owns the live value used for headers and `serialize_info`. Every run, role, and subagent constructs a new `OpenAiModel` and therefore a new id. The id is recorded in trajectory `info.model.session_id` (not secret).
- Cache usage: parse `usage.prompt_tokens_details.cached_tokens` as a non-negative integer; missing or null details or cached_tokens mean 0; a wrong type, a non-object `prompt_tokens_details`, or `cached_tokens > prompt_tokens` is a format error whose reason names the field. `Usage` gains `cached_tokens` with serde default 0; `usage_json`, compaction usage, and trajectory stats carry it. `Agent` tracks session-cumulative `prompt_tokens`, `completion_tokens`, and `cached_tokens` from assistant messages, format-error messages, and both split-turn summaries; `run_with_control` resets them for a single-run or role run, `run_turn` keeps them cumulative across session turns, and `reset_session` clears them; `RunOutcome` adds `prompt_tokens`, `completion_tokens`, and `cached_tokens`.
- Cache pricing: `Usage::cost_usd(input, output, cache_read)` charges uncached prompt tokens at the input price, cached tokens at the cache-read price, and completion tokens at the output price. `RIG_CACHE_READ_COST_PER_MTOK` is optional, finite, and non-negative; blank counts as unset, and `NaN` or infinite values are config errors naming the variable; when unset, cached tokens are charged at the input price (the same total as before when no cache price is known). `RIG_COST_LIMIT` still requires only the input and output prices.
- Output: after `cost_usd:` print `cache_hit: <pct>% (<cached>/<prompt> prompt tokens)` when `prompt_tokens > 0`, with one decimal place, for `rig run`, each `rig chat` turn (session-cumulative), and `rig role`; `RoleReport` and `result.json` add `prompt_tokens` and `cached_tokens`. When prompt tokens are 0, omit the line.
- Interactive input: `repl_loop` reads raw bytes with `read_until(b'\n')`; each line is decoded with `String::from_utf8_lossy`; when the bytes were not valid UTF-8, print `rig: input contained invalid UTF-8; invalid bytes replaced` to stderr and continue with the lossy line as the task text, keeping the session open. Slash-command dispatch runs on the lossy line, so a line with a corrupted command is not recognized and prints `unknown command` without ending the session. Real I/O errors still end the loop with `cannot read stdin`. The piped bare-`rig` one-task path and `rig role --brief -` keep their existing UTF-8 error behavior.
- Out of scope: local response caching, provider cache TTL or `prompt_cache_key` body fields, CLI flags for reasoning effort, changing compaction behavior, web search or MCP tools, and a release tag or push (the commit is local; push and release need the owner's go-ahead).
- Defaults for reviewer user decisions: keep the documented defaults unless a reviewer finding names a concrete defect; record any chosen alternative in the task notes.

### Product sketch

- User and job: the rig owner runs the installed `rig` against `deepseek/deepseek-v4.1-flash` on Command Code, wants the model to run at max reasoning effort, and wants prompt-cache hits accounted and as high as the provider allows.
- Current workaround: the model runs at provider-default reasoning effort because rig never sends `reasoning_effort`; the API requires a stable `CommandCode-Session-Id` per conversation and rig sends none; cached token counts are dropped from usage, cost, statistics, and output; an invalid byte on stdin kills the whole interactive session.
- Smallest end-to-end outcome: `RIG_REASONING_EFFORT=max` sends `reasoning_effort: "max"`; every conversation sends a stable session id that rotates on `/clear`; trajectory stats and CLI output show cached and prompt tokens plus the cache hit percentage; an invalid-UTF-8 line warns and the session keeps going.
- Non-goals: local caching, cache TTL control, new slash commands, `.env` files, web search tools, and an installer or release change.
- Success signal: config, model, agent, and CLI tests pass; a live run against Command Code records `cached_tokens > 0` on a repeated prefix once the prefix exceeds the provider minimum; the invalid-byte REPL test exits 0 and runs the lossy line.
- Failure path: an invalid `RIG_REASONING_EFFORT` fails at config load naming the variable and allowed values; a malformed cached-token field is a format error; invalid UTF-8 prints the warning and runs the replacement text; a real stdin I/O error still exits naming `cannot read stdin`; cached tokens of 0 still succeed and report 0.0%.

### Architecture sketch

| Component | Owner files | Public surface | Must not cross |
| --- | --- | --- | --- |
| Usage and cost | `src/message.rs` | `Usage.cached_tokens`, 3-argument `Usage::cost_usd`, `Message::extra_usage` (AC #4 per-message usage read for assistant messages, format errors, and compaction usage merge) | no HTTP, config, or process code |
| Configuration | `src/config.rs` | `REASONING_EFFORTS`, `Limits.reasoning_effort`, `Limits.cache_read_cost_per_mtok`, env validation | no model transport code |
| Model transport | `src/model.rs` | `ModelConfig.session_id`, `new_session_id`, `Model::rotate_session_id`, header, `reasoning_effort` body field, cached usage parsing, `serialize_info` | no agent policy or CLI printing |
| Agent accounting | `src/agent.rs` | session-cumulative token counters, `RunOutcome.prompt_tokens`, `RunOutcome.completion_tokens`, `RunOutcome.cached_tokens`, `reset_session` rotation | no HTTP headers or formatting |
| Roles and CLI | `src/roles.rs`, `src/cli.rs`, `src/interactive.rs` | `build_agent` session id, `RoleReport` token fields, cache-hit output line, lossy REPL input | `roles` owns wiring; `interactive` owns line reading and outcome printing; `cli` dispatches and prints role output |
| Docs and decision | `docs/knowledge.md`, `docs/design.md`, `CHANGELOG.md`, `AGENTS.md`, `docs/harness-engineering.md`, `backlog/decisions/decision-8 - Add-reasoning-effort-and-prompt-cache-support.md` | variable table, request/session/cost/stats/REPL design, changelog, decision index | no runtime behavior |

Dependency direction: `cli` -> `interactive`, `roles`; `interactive` -> `roles`, `error`; `roles` -> `agent`, `model`, `env`, `config`, `harness`, `subagent`, `message`, `render`, `error`; `agent` -> `message`, `model`, `config`; `model` -> `config`, `message`; `message` and `config` keep only their existing dependencies. No new dependency; the session id uses `/dev/urandom` through the standard library with a time/pid/counter fallback.

### Performance sketch

- Workload: live `rig chat` and `rig run` against `https://api.commandcode.ai/provider/v1/chat/completions` with `deepseek/deepseek-v4.1-flash`, plus the fake-server tests in `tests/model_http.rs`, `tests/model_tools.rs`, and `tests/cli.rs`. The metric is provider prompt-cache hits from trajectory `info.stats`: `cached_tokens / prompt_tokens`.
- Baseline: measured in the TASK-4 investigation on 2026-12-25 with a ~1,519-token system prefix: without `CommandCode-Session-Id`, first request had `prompt_tokens` 1519 and `cached_tokens` 0, while the follow-up extended conversation had `prompt_tokens` 1531 and `cached_tokens` 1408 (about 92%); with a `CommandCode-Session-Id` header the first request already reported `cached_tokens` 1408 of 1519 (about 92.7%). The current rig sends no session header, does not parse `prompt_tokens_details.cached_tokens`, reports no cache statistics, and prices all prompt tokens at the input price. The provider requires one stable session id per conversation from 2026-12-23 23:59 UTC for GOAT/Pro/Max accounts.
- Budget: no latency target; the target is structural: every query and summarize request carries one stable non-empty session id, `cached_tokens` is parsed and reported, and a live repeated-prefix request shows cached tokens above 0 once the prefix exceeds the provider cache minimum. Deterministic tests verify the header, rotation, parsing, and cost math; the live run verifies the provider reports cache hits.
- Hot path: the provider owns the prompt cache; the client adds one header string per request and parses one nested usage integer. No local cache lookup, eviction, or background work is added.
- Order: structural fix first (stable session id header, which the provider requires and uses for cache affinity), then usage/cost/statistics accounting on the existing response path. A local response cache is rejected because the provider cache is server-side and authoritative; a `prompt_cache_key` body field is rejected because the provider documents the session header.
- Scale: one 36-character session id string per `OpenAiModel`; one header per request; token counters are three `u64` values per agent; no queues, retries, or caches are added. Ten times the conversations means one id per model instance; compaction still bounds prompt size.
- Cache contract: key is `CommandCode-Session-Id`; owner is `OpenAiModel`; invalidation is a fresh id on every new model (new run, role, or subagent) and on `Model::rotate_session_id` from `Agent::reset_session` (`/clear`); TTL and size limit are provider-owned with no local store; the miss path is `cached_tokens: 0`, which still succeeds and prints 0.0%; negative-path tests cover missing details, wrong types, cached greater than prompt, and id rotation.
- Evidence: config, model, agent, and CLI tests; a live `rig run` and two-turn `rig chat` readback of `trajectory.json` `info.stats.prompt_tokens`, `info.stats.cached_tokens`, and `info.model.session_id`, with the before/after probe numbers recorded in task notes; no latency or memory improvement is claimed.

### Security and trust boundaries

- No new secret or credential. `CommandCode-Session-Id` carries a random non-secret UUID; the API key stays in `Config` and the Authorization header and remains redacted from output and trajectory.
- `RIG_REASONING_EFFORT` is validated against the six-value allowlist before it is inserted into a JSON body; invalid values fail at config load.
- Response usage fields are untrusted model output: `prompt_tokens_details` must be an object when present, `cached_tokens` must be a non-negative integer, and `cached_tokens` must not exceed `prompt_tokens`; failures become format errors through the existing retry/cap path.
- REPL stdin bytes are decoded lossily with no panic, no raw byte echo, and a fixed warning; an I/O error still exits naming the action.
- No new dependency, no new network endpoint, no changed certificate or timeout behavior.

### Test invariants (when X then Y)

- Config (`tests/config.rs`): unset or whitespace `RIG_REASONING_EFFORT` gives `None`; `max` and `MAX` give `Some("max")`; an unknown value errors naming `RIG_REASONING_EFFORT` and the exact list `off, low, medium, high, xhigh, max`; `RIG_CACHE_READ_COST_PER_MTOK=0.003` and `" 0.003 "` give `Some(0.003)`; blank or whitespace gives `None`; negative, non-numeric, `NaN`, and `inf` values error naming the variable; `RIG_COST_LIMIT` with input and output prices but no cache price still loads.
- Model headers and body (`tests/model_http.rs`, `tests/model_tools.rs`): every query request carries `CommandCode-Session-Id` equal to the model's session id; when `reasoning_effort` is set the body carries `reasoning_effort` and when unset the field is absent; summarize sends the same session header and reasoning effort; `rotate_session_id` changes the header and `serialize_info` carries the live rotated id; two models have different ids; the generated UUID and the fallback helper are 36-character printable ASCII UUID v4 strings with different ids for two calls in one process.
- Usage and cost (`tests/model_http.rs`, `tests/model_tools.rs`): `prompt_tokens_details.cached_tokens` populates `Usage.cached_tokens`; missing details or missing cached_tokens give 0; a wrong type, non-object details, or cached greater than prompt becomes a format error naming the field; with input 1.0, output 2.0, cache 0.25 per MTok, prompt 100, cached 80, completion 10 cost is 0.00006; without a cache price the same usage costs 0.00012 and a cache-limit run uses the same pre-change total; negative and non-integer cached_tokens are format errors; with cache price 0 the same usage costs 0.00004; missing, null details, or null cached_tokens count as 0; a format-error response's usage is recorded and attributed with `cached_tokens`; summary usage and cost include cached tokens; `usage_json` and trajectory `usage` include `cached_tokens`.
- Agent accounting (`tests/agent_loop.rs`): assistant messages, format errors, and split-turn compaction add prompt, completion, and cached token counts to session totals; `run_with_control` resets them for single-run and role runs, `run_turn` keeps them cumulative across session turns, and `reset_session` clears them; `RunOutcome` carries prompt, completion, and cached totals on every terminal outcome including `LimitsExceeded`, `RepeatedFormatError`, `Cancelled`, and `ModelError` after an accounted message (a returned `Err` has no `RunOutcome`); trajectory `info.stats` has `prompt_tokens`, `completion_tokens`, and `cached_tokens`; `info.agent.config.limits` has `reasoning_effort` and `cache_read_cost_per_mtok`; `info.model.session_id` is the live id, so a trajectory saved after `/clear` carries the rotated id.
- CLI (`tests/cli.rs`): `rig run` prints `cache_hit: 80.0% (80/100 prompt tokens)` when the response reports prompt 100 and cached 80, and the trajectory carries the token stats; `rig role` prints the same line and `result.json` carries `prompt_tokens` and `cached_tokens`; `rig chat` keeps one session header across turns before `/clear` and uses a different header after `/clear`; `rig chat` with `first\n\xff\n/exit\n` (raw invalid byte) warns on stderr, runs the lossy line as a second turn, and exits 0; a corrupted slash line such as `/ex\xffit\n` warns, prints `unknown command`, and keeps the session open; a real stdin read error (stdin from a directory) exits 1 naming `cannot read stdin`; the `cache_hit:` line is omitted when prompt tokens are 0 and prints `33.3% (1/3 prompt tokens)` for one cached token of three; after `/clear` the trajectory `info.model.session_id` equals the new request header.
- Docs read-back: `docs/knowledge.md` names `RIG_REASONING_EFFORT`, `RIG_CACHE_READ_COST_PER_MTOK`, `CommandCode-Session-Id`, `cached_tokens`, `cache_hit:`, and the invalid-UTF-8 warning; `docs/design.md` names `CommandCode-Session-Id`, `reasoning_effort`, `cached_tokens`, `rotate_session_id`, `RIG_CACHE_READ_COST_PER_MTOK`, and `defaulting to the input price`; `CHANGELOG.md` `[Unreleased]` carries TASK-4; the decision file names `CommandCode-Session-Id`, `TASK-4`, `reasoning_effort`, `RIG_CACHE_READ_COST_PER_MTOK`, and `cache-read price`; `AGENTS.md` and `docs/harness-engineering.md` list decision-8; edited files contain no non-ASCII bytes except any pre-existing ones.

### Units and graph

- **U1 model settings, usage, and headers** (`src/config.rs`, `src/message.rs`, `src/model.rs`, `tests/support/http.rs`, `tests/config.rs`, `tests/model_http.rs`, `tests/model_tools.rs`): config parsing and validation for reasoning effort and cache price; `Usage.cached_tokens`, cache-aware `cost_usd`, `Message::extra_usage`; `ModelConfig.session_id`, `new_session_id`, `Model::rotate_session_id`, `OpenAiModel` session header, `reasoning_effort` in query and summarize bodies, nested cached usage parsing and cost, `usage_json`, `serialize_info`; request header recording in the test server; config and model tests. Check: `cargo test --test config --test model_http --test model_tools`.
- **U2 agent stats, session wiring, CLI, and REPL** (`src/agent.rs`, `src/roles.rs`, `src/cli.rs`, `src/interactive.rs`, `tests/agent_loop.rs`, `tests/cli.rs`; waits U1): agent token counters and `RunOutcome` fields, compaction usage merge, reset rotation, stats and limits serialization; `roles::build_agent` session id and `RoleReport` token fields; CLI cache-hit output; `print_outcome` token arguments; lossy REPL input with warning; agent and CLI tests including raw invalid stdin bytes and session-header rotation on `/clear`. Check: `cargo test --test agent_loop --test cli`.
- **U3 docs and decision** (`docs/knowledge.md`, `docs/design.md`, `CHANGELOG.md`, `AGENTS.md`, `docs/harness-engineering.md`, `backlog/decisions/decision-8 - Add-reasoning-effort-and-prompt-cache-support.md`; waits U2): update the variable table, CLI output, stores/stats, design data flow and records, security notes, changelog under `[Unreleased]`, decision index lines, and the decision record with Context naming TASK-4. Check: python read-back over the required strings and ASCII-only edited files.

### Graph

```rig-graph
U1 | files=src/config.rs,src/message.rs,src/model.rs,tests/support/http.rs,tests/config.rs,tests/model_http.rs,tests/model_tools.rs | waits=none | check=cargo test --test config --test model_http --test model_tools | isolation=shared | turns=60
U2 | files=src/agent.rs,src/roles.rs,src/cli.rs,src/interactive.rs,tests/agent_loop.rs,tests/cli.rs | waits=U1 | check=cargo test --test agent_loop --test cli | isolation=shared | turns=60
U3 | files=docs/knowledge.md,docs/design.md,CHANGELOG.md,AGENTS.md,docs/harness-engineering.md,backlog/decisions/decision-8 - Add-reasoning-effort-and-prompt-cache-support.md | waits=U2 | check=python3 -I -c "from pathlib import Path; req={'docs/knowledge.md':['RIG_REASONING_EFFORT','RIG_CACHE_READ_COST_PER_MTOK','CommandCode-Session-Id','cached_tokens','cache_hit:','invalid UTF-8'],'docs/design.md':['CommandCode-Session-Id','reasoning_effort','cached_tokens','rotate_session_id','RIG_CACHE_READ_COST_PER_MTOK','defaulting to the input price'],'CHANGELOG.md':['TASK-4'],'backlog/decisions/decision-8 - Add-reasoning-effort-and-prompt-cache-support.md':['CommandCode-Session-Id','TASK-4','reasoning_effort','RIG_CACHE_READ_COST_PER_MTOK','cache-read price'],'AGENTS.md':['decision-8'],'docs/harness-engineering.md':['decision-8']}; texts={f:Path(f).read_text() for f in req}; assert all(all(s in texts[f] for s in ss) for f,ss in req.items()); assert all(all(ord(c)<128 for c in t) for t in texts.values()); print('docs readback ok')" | isolation=shared | turns=30
```

Fan-out: U1 first; U2 after U1; U3 after U2. Serial because U2 compiles against U1's new `Usage`, `Limits`, and `ModelConfig` fields and U3 documents the landed behavior.

Done when: `cargo test` passes, `cargo build --release --locked` succeeds, `target/release/rig check-plan TASK-4` exits 0, and the U3 docs read-back passes. Evidence (not a deterministic gate): the live `rig run` trajectory shows `info.stats.cached_tokens` and `info.model.session_id`, and a two-turn `rig chat` shows cumulative `cached_tokens`.

Note: U2 touches the sensitive paths `src/cli.rs` and `src/roles.rs`; U3 touches `docs/design.md` and `docs/harness-engineering.md`; the commit waits for the owner's own read of those diffs per `harness/HARNESS.md`.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Verification (2026-12-25): cargo test 236 passed, 0 failed; cargo build --release --locked ok; target/release/rig check-plan TASK-4 exit 0; docs read-back ok; git diff --check ok. Live rig run (RIG_REASONING_EFFORT=max, cache prices 0.15/0.6/0.003) submitted with trajectory info.model.session_id and token stats; live two-turn rig chat submitted both turns with cumulative cache_hit 95.8% (7552/7886) then 94.9% (15360/16186). Review: plan gate + plan review round 2 clean (spec/uiux clean, taste must-fix resolved); code review round 1 spec changes-needed (fallback UUID shape, trim, null cached tokens) and round 2 correction checks all clean; accepted minors recorded in main session. Sensitive-path diff read pending before commit: src/cli.rs, src/roles.rs, docs/design.md, docs/harness-engineering.md.

Phases: plan -> plan-review -> proceed -> invariants -> review -> verify -> handoff (dispatch skipped: main session wrote the change). Sensitive-path gate cleared 2026-12-25: owner read and approved the src/cli.rs, src/roles.rs, docs/design.md, docs/harness-engineering.md diffs; commit and push approved. Final re-verification this session: cargo test 236 passed 0 failed, cargo build --release --locked ok, rig check-plan TASK-4 exit 0, docs read-back ok, git diff --check ok, ledger ok. Retrospective: rig observe brief reports no observations directory; no new entries (observations: none).
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Added RIG_REASONING_EFFORT (off/low/medium/high/xhigh/max, blank unset, invalid errors naming the variable) sent as reasoning_effort on query and summarize bodies; a per-conversation CommandCode-Session-Id UUID v4 header owned by OpenAiModel, sent on every query and summarize request, recorded in info.model.session_id, and rotated on /clear via Model::rotate_session_id; validated usage.prompt_tokens_details.cached_tokens with cache-aware cost (RIG_CACHE_READ_COST_PER_MTOK optional, defaulting to the input price; RIG_COST_LIMIT still needs only input and output prices), session-cumulative prompt/completion/cached token stats in trajectory info.stats and RunOutcome, cache_hit: <pct>% output on rig run, rig chat, and rig role, and prompt_tokens/cached_tokens in RoleReport and result.json; lossy REPL stdin decoding that warns on invalid UTF-8, runs the lossy line, and keeps the session open while real I/O errors still fail with cannot read stdin. Verified: cargo test 236 passed 0 failed; cargo build --release --locked ok; rig check-plan TASK-4 exit 0; docs read-back ok; live rig run and two-turn rig chat submitted with cached tokens, token stats, and session id recorded. Risks: none known; accepted review minors (formatting helper duplication, exact cost string contract, extra boundary tests) recorded in notes. Follow-ups: none required.
<!-- SECTION:FINAL_SUMMARY:END -->
