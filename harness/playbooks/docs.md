---
version: 1
---

# Documents

Use this playbook when documented behavior changes, when a choice is worth recording, or when evidence disproves a plausible hypothesis. Write each document following `{{RIG_HOME}}/playbooks/writing.md`.

## Where each kind of knowledge lives

Keep one authoritative home for each kind of knowledge:

- Current product truth: `backlog/docs/specs/`, managed with `backlog doc` as type `specification`.
- Human-run procedures: `backlog/docs/runbooks/`, normally as type `guide`.
- Rationale and trade-offs: `backlog/decisions/`.
- Planned work, its plan, status, and investigation trace: `backlog/tasks/`, with the plan in the task's `## Implementation Plan` section before any code exists.
- Durable falsified hypotheses: root `FINDINGS.md`.

Keep only the named value of a threshold or domain rule in the code.

## When behavior changes

Update the specification, and add a decision for a meaningful choice. Record why a choice was made in the decision; record current behavior in the specification. README and `AGENTS.md` may orient and link without duplicating authoritative product truth.

Create a decision with `backlog decision create "<title>" -s accepted --plain`, then fill its Context, Decision, and Consequences sections by editing the created file. This is the one exception to the Backlog rule against editing its files by hand, because the CLI offers no way to write those sections.

Record the task code in the decision's Context. When a later decision changes an accepted decision, create a new decision naming the one it supersedes and mark the old record with `backlog decision edit <id> -s superseded`. After a decision is recorded, do not rewrite its Decision section.

## Findings

- When the first qualifying finding exists, create `FINDINGS.md`.
- Record only durable falsified hypotheses: reproducible evidence or an authoritative source must falsify a plausible hypothesis likely to be retried and useful after the task closes.
- Record each entry's hypothesis, evidence, practical consequence, and links to the relevant task, specification, or decision.
- Leave announcements, refactors, file moves, and provisional failed attempts out.
- Add later evidence as a superseding finding to preserve history.

## Keep it to Backlog

Use Backlog's own metadata and the homes listed above, and keep documents as plain files maintained by hand.
