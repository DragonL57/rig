---
version: 1
---

# Patterns

## Contents

- [Decision table](#decision-table)
- [Flow map](#flow-map)
- [Automatic-upgrade gate](#automatic-upgrade-gate)
- [Fresh-agent brief](#fresh-agent-brief)
- [Eval and regression](#eval-and-regression)

## Decision table

| moment | condition | owner | action | artifact | check | on failure |
|---|---|---|---|---|---|---|
| <when the decision fires> | <the trigger> | <who decides> | <the choice> | <where the choice is recorded> | <the command or evidence that proves it> | <the branch when the check fails> |

## Flow map

```
entry: <the trigger that starts the work>
artifacts: <inputs and outputs the flow carries>
steps:
  - <step name>: input <artifact>; output <artifact>; check <command or result>; on failure <branch>
handoffs: <from -> to: files, settled facts, rejected approaches, evidence, check, budget>
stop conditions: <named stop condition and next action>
exit check: <command or observable result>
```

## Automatic-upgrade gate

Mirrors the five gates under `Automatic upgrade` in `{{RIG_HOME}}/playbooks/observations.md`.

- [ ] Evidence is concrete: an explicit user correction, a failing check, the same gap twice, or a reviewer `must-fix` with a reproducible cause. A single unverified opinion stays open until a second instance or a failing check arrives.
- [ ] The change is one rule line, one focused check, or one small edit to an existing skill, playbook, agent, or doc, and it deletes or merges existing text before adding any.
- [ ] Every edited path is outside the sensitive-path list in `{{RIG_HOME}}/HARNESS.md`; no runtime behavior changes.
- [ ] A regression check or a routing assertion in the relevant `tests/` integration test fails before the edit and passes after it.
- [ ] One lesson per change.

## Fresh-agent brief

```
scope: <what this agent owns and must not touch>
files: <paths to read and edit>
settled facts: <verified facts and their sources>
rejected approaches: <approach and why it was rejected>
evidence: <commands and outputs that settle a question>
check: <the command that proves the change is done>
budget: <turn limit>
```

## Eval and regression

- Test the trigger: the skill or route opens on the task it should claim.
- Test the outcome: the change produces the required result on a real task.
- Test one held-out case the change was not written against.
- Prefer a deterministic check for code.
- Record a failure case from a real session as a regression case.
