---
status: accepted
---

Changing a rule's meaning, adding a layer or breaking a contract requires a decision file under
`spec/decisions/` and an edit to this document before the code changes.

## Layers
- <layer-name> | <what it owns> | <layers it may depend on>

## File map
- <path> | <RULE-ID>

## Rules
- <RULE-ID>: <invariant>. Checked by: <check-command>. Scope: <scope>. Provenance: <provenance>. Owner: <owner>

## Check command
`<check command>` proves <the rules above>

## Contracts
<public types, events, CLI and exit codes, and when a version bump is required>

## Non-goals
- <what the project deliberately does not own>
