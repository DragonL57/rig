---
id: TASK-16
title: Round-trip reasoning content in model history
status: Done
assignee:
  - '@thelong'
created_date: '2026-12-26T16:08:50Z'
updated_date: '2026-12-26T16:44:10Z'
labels: []
dependencies: []
references:
  - https://api-docs.deepseek.com/guides/thinking_mode/
ordinal: 14000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
DeepSeek thinking-mode tool calls require prior assistant reasoning_content on later requests. Rig currently stores the raw response but omits reasoning_content from later Chat Completions history, which can degrade multi-turn tool use. Preserve the field through parsing, wire replay, compaction, and subagent redaction without changing endpoint transport, temperature, submission semantics, or loop guards.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 String reasoning_content, including an empty string, is stored with existing secret redaction and replayed on subsequent Chat Completions requests; missing or null values are omitted from requests and stored messages
- [x] #2 A non-string, non-null reasoning_content value produces a format error whose content names reasoning_content
- [x] #3 On the no-usage fallback and in trailing windows after a usage baseline, per-message estimates add ceil_div4(reasoning_content chars); a final usage-bearing assistant keeps its usage total unchanged; plan_compaction keep-budget accumulation includes the field; project_messages preserves it on kept messages; inherited subagent context applies the redactor to it
- [x] #4 Focused and full test suites pass, and current behavior documentation and the changelog are updated
- [x] #5 Agent::serialize emits rig-1.2, current docs and test pins agree, and pre-change message JSON without reasoning_content deserializes with None and re-serializes with the field absent
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
```text
Goal: Replay provider-returned reasoning_content on later Chat Completions requests and version the additive trajectory change.
Scope: Parse, store, replay, compact, redact, and document one optional reasoning field.
Requirements: AC1-AC3 cover wire behavior, malformed input, compaction, and redaction; AC4 covers tests and documentation; AC5 covers rig-1.2 and old-message compatibility.
Files: focused HTTP, compaction, subagent, agent-loop, asset, and CLI tests; message, model, compact, subagent, and agent sources; knowledge, design, harness-engineering, contract, AGENTS, changelog, decision-9, and TASK-16 records.
Units and waits: R1 runs alone in the main session with no waits because every edit depends on the same Message field and test-first boundary.
Routed playbooks: product.md, debugging.md, design.md, architecture.md, security.md, testing.md, parallel.md, performance.md, docs.md, writing.md, review.md, observations.md.
Defaults: Preserve only reasoning_content; keep empty strings present; omit missing or null values; bump to rig-1.2; make no live API calls.
Out of scope: Responses transport, other reasoning fields, temperature defaults, submission semantics, and duplicate-action guards.
Risks: provider stripping, reasoning-free compaction summaries, payload growth, owner reads for contract.md, design.md, and harness-engineering.md, and no repository skill loader in Vibe.
Checks: exact named regressions, cargo test --locked, cargo build --release --locked, target/release/rig check-plan TASK-16, and git diff --check.
```

## Product sketch

The user is the owner running multi-turn rig tool sessions with reasoning models. Their job is coherent tool continuation without manual restarts. Rig currently omits prior reasoning from later requests, and the latest inspected trajectory repeated one identical grep command 11 times.

The smallest end-to-end outcome is that the next fake-server request carries the exact prior `reasoning_content`, while malformed input produces a named format error. Non-goals remain the out-of-scope list above. The success signal is the captured second request plus focused and full tests; no live provider improvement is claimed. If the provider strips the field or returns a wrong type, rig keeps its existing error path rather than silently substituting a default.

## Architecture sketch

Data flows through one owned field:

```text
HTTP response -> parse_response validation -> Message.reasoning_content
-> project_messages or redact_message -> Message::api_value -> next HTTP request
```

`Message` owns the optional field. `estimate_message_tokens` reads that same field only when it estimates an individual message. No module, dependency, service, or store is added.

The three real call shapes are:

```rust
let mut message = Message::assistant(content, tool_calls, extra);
message.reasoning_content = reasoning_content;

map.insert("reasoning_content".into(), Value::String(text.clone()));

out.reasoning_content = message.reasoning_content.as_deref().map(|text| redactor(text));
```

Reading nested `extra.response` is rejected because it leaks the provider wire shape into domain logic and does not give scripted messages one clear contract. Replaying arbitrary provider reasoning fields is rejected because their input contracts differ. `Agent::serialize` bumps to `rig-1.2` for additive schema consistency with decision-5. Old message JSON without the field still deserializes with `None` and re-serializes with the field absent; rig has no trajectory-file reader.

## Security sketch

Trust boundary: the provider controls HTTP response JSON. `parse_response` owns validation before a `Message` reaches history, outbound JSON, or trajectory storage. Sinks are serde JSON deserialization and serialization only; no shell, SQL, HTML, or path sink is added.

Protected assets are the API key and conversation content in trajectories and subagent snapshots. Existing `redact_json` covers stored strings, and `redact_message` owns inherited-context redaction. The API key still comes from the existing config and rotation is unchanged. Negative paths are wrong-type rejection with an error naming `reasoning_content`, the existing 4 MiB response cap, `trajectory_redacts_reasoning_content`, and the extended `inherit_context_redacts_parent_messages` test.

## Performance sketch

Workload: a two-turn fake HTTP exchange with a 798-character reasoning field, a no-usage compaction fixture with 10,000 reasoning characters, a trailing-window fixture, and a usage-baseline fixture totaling 120 tokens with the reasoning-bearing assistant last. Baseline: the second request omits the field and per-message estimates exclude it.

Budget: correctness only. The candidate request contains the exact string. The no-usage fallback and trailing-window estimates increase by `ceil_div4(chars)` for each estimated reasoning-bearing message; the final-usage-baseline fixture stays 120 because the estimator never adds per-message fields to a usage baseline. Provider token semantics are not independently verified. No latency or memory improvement is claimed.

Order: keep the existing single-pass field read. Reading nested `extra.response` is rejected because it has the same asymptotic cost with a worse boundary. Scale: 10x reasoning growth increases request bytes, stored bytes, and fallback estimates linearly, so compaction triggers earlier; concurrency is unchanged, and the existing 4 MiB response cap and compaction settings bound each response and run. Hot path: `api_value` runs once per history message per query, and `estimate_message_tokens` runs once per fallback or trailing message; inputs are role, content, tool calls, and reasoning content. CPU share is not measured because no latency claim is made. Focused assertions measure field bytes and token counts; the full suite checks behavior preservation.

## Steps

1. Add fake-server regressions in `tests/model_http.rs`: `reasoning_content_replays_on_following_request`, `reasoning_content_empty_null_and_missing_wire_shapes`, and `reasoning_content_wrong_type_is_a_format_error`. Assert exact second-request fields, trajectory presence when set, absence when missing or null, and error content naming `reasoning_content`. Run each by exact name and confirm the intended failure.
2. Add `reasoning_content_compaction_and_projection` in `tests/compact.rs`. Cover the no-usage `+2500` fallback, an unchanged final usage total of 120, a reasoning-bearing trailing message after a usage baseline, `plan_compaction` keep-budget accumulation, and the kept-message wire field. Extend `inherit_context_redacts_parent_messages` in `tests/subagent.rs`. Add `trajectory_redacts_reasoning_content` and `stored_message_without_reasoning_content_stays_absent` in `tests/agent_loop.rs`; the former requires a stored `<redacted>` field and no secret, and the latter requires `None` plus absent re-serialization. Use JSON deserialization where needed so the tests compile before the field exists and fail for the missing behavior.
3. Add optional `reasoning_content` to `Message` in `src/message.rs`, initialize it in constructors, and emit it from `api_value` only when present. Validate and populate it in `src/model.rs`; missing or null stays `None`, strings including empty stay exact, and other types become format errors naming `reasoning_content`.
4. Include the field in per-message estimates in `src/compact.rs` without adding it to provider usage baselines; existing projection clones preserve it. Redact it in `redact_message` in `src/subagent.rs`.
5. Bump `trajectory_format` to `rig-1.2` in `src/agent.rs` and update pins in `tests/assets_contract.rs`, `tests/agent_loop.rs`, `tests/cli.rs`, `tests/model_http.rs`, and `harness/contract.md` in lockstep.
6. Update `docs/knowledge.md`, `docs/design.md`, `docs/harness-engineering.md`, `CHANGELOG.md`, and the accepted-decision range in `AGENTS.md`. Move `decision-9` from proposed to accepted after plan review. The owner must read the exact harness/contract.md, docs/design.md, and docs/harness-engineering.md diffs before commit.
7. Run every named test by exact name, the full locked suite, release build, plan gate, and diff check. Read the final diff, repeat the repository-wide version-pin sweep, and record evidence in TASK-16.

Done when: cargo test --locked --test model_http reasoning_content_replays_on_following_request -- --exact && cargo test --locked --test model_http reasoning_content_empty_null_and_missing_wire_shapes -- --exact && cargo test --locked --test model_http reasoning_content_wrong_type_is_a_format_error -- --exact && cargo test --locked --test compact reasoning_content_compaction_and_projection -- --exact && cargo test --locked --test subagent inherit_context_redacts_parent_messages -- --exact && cargo test --locked --test agent_loop trajectory_redacts_reasoning_content -- --exact && cargo test --locked --test agent_loop stored_message_without_reasoning_content_stays_absent -- --exact && cargo test --locked && cargo build --release --locked && target/release/rig check-plan TASK-16 && git diff --check && grep -q 'reasoning_content' docs/knowledge.md && grep -q 'reasoning_content' docs/design.md && grep -q 'rig-1.2' docs/harness-engineering.md && grep -q 'rig-1.2' harness/contract.md && grep -q 'decision-9' AGENTS.md && grep -q 'TASK-16' CHANGELOG.md

### Graph

```rig-graph
R1 | files=tests/model_http.rs,tests/compact.rs,tests/subagent.rs,tests/agent_loop.rs,tests/assets_contract.rs,tests/cli.rs,src/message.rs,src/model.rs,src/compact.rs,src/subagent.rs,src/agent.rs,docs/knowledge.md,docs/design.md,docs/harness-engineering.md,harness/contract.md,AGENTS.md,CHANGELOG.md,backlog/decisions/decision-9 - Replay-reasoning-content-in-model-history.md,backlog/tasks/task-16 - Round-trip-reasoning-content-in-model-history.md | waits=none | check=cargo test --locked --test model_http reasoning_content_replays_on_following_request -- --exact && cargo test --locked --test model_http reasoning_content_empty_null_and_missing_wire_shapes -- --exact && cargo test --locked --test model_http reasoning_content_wrong_type_is_a_format_error -- --exact && cargo test --locked --test compact reasoning_content_compaction_and_projection -- --exact && cargo test --locked --test subagent inherit_context_redacts_parent_messages -- --exact && cargo test --locked --test agent_loop trajectory_redacts_reasoning_content -- --exact && cargo test --locked --test agent_loop stored_message_without_reasoning_content_stays_absent -- --exact && cargo test --locked && cargo build --release --locked && target/release/rig check-plan TASK-16 && git diff --check | isolation=shared | turns=50
```

Fan-out: one unit, because all edits depend on one shared Message field and one test-first protocol boundary.

Plan round 2 final consolidation: all spec, taste, test, docs, security, and performance findings are applied. Exact test names replace substring filters. Old-JSON, trailing-window, keep-budget, trajectory-storage, and trajectory-redaction pins are explicit. harness/contract.md and AGENTS.md are included. The two performance minors are applied by removing the provider-token explanation and naming order, scale, and hot-path limits. The two-round review budget forbids another verdict round; the orchestrator verifies the final plan and diff directly.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Scope default: this quick patch fixes reasoning_content protocol handling only. Responses transport, other reasoning fields, temperature, submission semantics, and duplicate-action guards remain separate work. Resume observation review: seven open entries read; none met every automatic-upgrade gate because they need runtime changes, sensitive paths, owner decisions, larger test work, or stronger evidence.

Plan round 1: taste 11/12 found the docs/design.md omission (accepted). Spec 15/12 found AC3 ambiguity, usage-baseline double-count risk, and Done-when coverage gaps (accepted); its 15/12 budget overage is recorded. Product and security sketches were added in the same revision. Version user decision: choose rig-1.2 for additive-schema consistency; the alternative is keeping rig-1.1 only if the owner explicitly excludes optional message fields from the version contract. Correction reviews use 8 turns.

Plan round 2 at 2026-12-26T16:20:33Z: spec 7/8, taste 5/8, docs 10/12, security 8/12, test 11/12, performance 9/12. All findings are applied in the final consolidation, including harness/contract.md, AGENTS.md, exact test filters, old-JSON and trailing-window coverage, keep-budget accounting, and trajectory redaction. Performance was clean with two documentation minors, both applied. The orchestrator read back the final plan; the two-round budget forbids another verdict round.

Final consolidated plan gate passes at 2026-12-26T16:20:33Z. Plan review is recorded OK by orchestrator verification; no third verdict round is launched because the two-round budget is exhausted.

Test-first baseline: all seven exact named regressions compiled and failed before implementation with the intended assertion (missing replay, empty string, wrong-type acceptance, 0 versus 2500 fallback tokens, missing inherited/trajectory redaction, and missing stored field). The initial cargo launch was not a test result because cargo was absent from PATH; using /home/thelong/.cargo/bin resolved it.

Implementation: all seven exact regressions pass after the change; cargo test --locked passes. Full tracked diff read: 338 insertions and 29 deletions; review split into Batch A runtime/tests (328 changed lines) and Batch B docs/records (196 including new records). Version sweep leaves rig-1.1 only in historical TASK-2 changelog content and old decision alternatives.

Correction to the version-sweep note: the repository-wide sweep also finds historical TASK-2 task/decision records and a .pi output, plus the intentional rig-1.1 alternative in decision-9 and these TASK-16 notes. No current src, tests, docs, or harness pin remains at rig-1.1; the earlier narrower wording was incomplete.

Diff review complete: eight reviewers all returned clean; zero must-fix findings and zero conflicts. Batch A spec/taste/test/security/performance covered all 11 runtime/test files; Batch B docs/spec/taste covered all 8 docs/record files. Coordinator consolidated 7 raw minor entries to 6 unique: accepted decision-9 citations (duplicate reports), contract redaction wording, ceil-versus-floor coverage, and chars-versus-bytes coverage; all four fixes have clean follow-ups. Rejected direct-field test-helper rewrite because JSON round-trip preserves test-first compilation, and rejected optional priority metadata as outside scope and not repo-required. review-coordinator covered every in-scope file and returned no verdict. Orchestrator verdict: review ok. cargo build --release --locked and post-correction cargo test --locked pass.

Final Done when command exited 0 after the last code/docs correction: all seven exact regressions, cargo test --locked, cargo build --release --locked, target/release/rig check-plan TASK-16, git diff --check, and every documentation grep passed. AC1-AC5 are checked against that evidence and the final source/diff read. Owner reads of the exact sensitive diffs remain pending, so TASK-16 stays In Progress before commit.

Owner read gate satisfied in this session: all three exact final sensitive diffs were presented as standalone files and approved. docs/design.md: 60 lines, SHA-256 44d6010ca0b2789778a73edd520de78efefa9e5037c09c3df8731e368398aa40. docs/harness-engineering.md: 36 lines, SHA-256 e298b78ce821a6a2daff3362a20ae5251cae176a7742efe378801a3a008f455f. harness/contract.md: 18 lines, SHA-256 756adf1c13d06a94f319a2ae95c8121419b736303b0aa6dddd4554ff75303d8b. No sensitive file changed after those reads.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Added validated optional reasoning_content storage and replay, compaction accounting, projection preservation, and trajectory/subagent redaction; trajectory output is rig-1.2 with old-message compatibility. Seven test-first regressions, cargo test --locked, cargo build --release --locked, check-plan, and git diff --check pass; eight reviewers and the coordinator found no must-fix issues. Live provider behavior remains UNVERIFIED; reasoning-free summaries and linear payload growth remain accepted residuals, and transport, temperature, submission semantics, and loop guards are unchanged.
<!-- SECTION:FINAL_SUMMARY:END -->
