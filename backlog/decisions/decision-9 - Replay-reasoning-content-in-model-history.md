---
updated_date: '2026-12-26T16:21:36Z'
id: decision-9
title: Replay reasoning content in model history
date: '2026-12-26T16:09:22Z'
status: accepted
---
## Context

<!-- SECTION:CONTEXT:BEGIN -->
TASK-16. DeepSeek thinking-mode tool calls require prior assistant reasoning_content on later requests. Rig stores the raw response but its Message wire serializer omits that field. Provider JSON is untrusted input, and reasoning text can contain secrets in trajectories and inherited context.
<!-- SECTION:CONTEXT:END -->

## Decision

<!-- SECTION:DECISION:BEGIN -->
Add optional reasoning_content to Message. Validate it at the model boundary, replay it only when present, include it in per-message compaction estimates without double-counting provider usage baselines, preserve it in kept-message projection, and redact it in trajectories and inherited subagent context. Missing or null values stay absent, empty strings remain present, and wrong types become format errors naming reasoning_content. Agent::serialize bumps to rig-1.2 for additive-schema consistency; old message JSON without the field deserializes with None and re-serializes with the field absent.
<!-- SECTION:DECISION:END -->

## Consequences

<!-- SECTION:CONSEQUENCES:BEGIN -->
Later requests carry the reasoning history returned by the provider and grow by that returned content. Old message JSON remains readable, and rig has no trajectory-file reader. Compaction summaries still exclude reasoning prose. Endpoint transport, other reasoning fields, temperature, submission semantics, and loop guards stay unchanged. harness/contract.md, docs/design.md, and docs/harness-engineering.md require the owner read before commit.
<!-- SECTION:CONSEQUENCES:END -->

## Alternatives

<!-- SECTION:ALTERNATIVES:BEGIN -->
Keeping rig-1.1 is rejected for additive-schema consistency unless the owner explicitly excludes optional message fields from the version contract. Reading nested extra.response is rejected because it leaks the wire shape into domain logic. Blind replay of arbitrary provider reasoning fields is rejected because their input contracts differ. Responses-endpoint transport and submission changes are separate work.
<!-- SECTION:ALTERNATIVES:END -->

