---
version: 1
name: agentic-system-design
description: "Designs, audits, or revises an agentic system: its workflow, decision routing, roles, handoffs, context budget, autonomy boundaries, guardrails, review loop, and self-improvement loop. Use when building or changing a harness, an agent workflow, a multi-agent topology, or the rig that runs agents; when work stalls, loops, drops context, or ships unverified results; or when deciding whether a step needs fixed control flow or model judgment."
---

Load `instruction-craft` for the wording of a rule, prompt, or skill; use this skill to settle the system's shape first.

## Model the flow first

- Before writing rules, name the entry trigger, exit check, actors, artifacts, and handoffs.
- When the steps are known, use a fixed sequence.
- When the input or next step varies, name the decision the agent makes and its allowed outcomes.
- Pick the simplest of prompt chain, routing, orchestrator-workers, or evaluator-optimizer that clears the verifier.
- Give every step an input, an output, a check, and a failure branch.

## Write decisions as rows

- Put each decision in a row with moment, condition, owner, action, artifact, check, and failure branch.
- Route at the step where the decision fires.
- Keep one home per rule.
- Give every route a caller and an output.
- When a list names topics but no moment, do not call it a route.
- When order matters, write numbered steps; otherwise write bullets.

## Run straight through

- Keep one flow from intake to local commit.
- Do not add a user checkpoint for a reversible step.
- For open decisions, use plan defaults, or the conservative option when the plan names none.
- When no safe default exists, ask one numbered batch with a recommendation per question.
- While an answer is pending, continue independent work.
- Stop only at a named stop condition.
- Stop retries at the budget the plan sets; three approaches that fail the same exit condition is a plateau.
- Name the plateau when retries keep failing the same exit condition.

## Gather context and hand off state

- Run an information sweep over project knowledge, task record, repository, docs, git state, observations, and public sources.
- Before asking the user, resolve every unknown a repository read, command, or public source can settle.
- Persist state in task notes, plans, and decisions; do not rely on transcripts.
- Give each fresh `rig role` subprocess the files, settled facts, rejected approaches, evidence, and check.
- Keep each rule at the step where it fires; do not rely on a summary to carry it.

## Verify before calling done

- Define done as a command or an observable result.
- For shipping behavior, write the failing test first.
- Use deterministic checks for code and rubric checks for judgment.
- Stop an evaluator-optimizer loop at pass, budget, or repeated failure.
- Require evidence for each claim.
- Fix what is inside scope.
- When a fix falls outside scope, report the exact gap.

## Guard the irreversible

- Classify each action as read-only, local write, reversible, or irreversible.
- Stop for an irreversible, sensitive, or third-party action.
- Name the exact target and recovery.
- Keep destructive actions out of autonomous loops.
- Keep sensitive-path reads with the owner.

## Make the system learn

- When a correction, failed check, repeated workflow, or stale rule appears, capture it at that moment.
- Admit a lesson only from an explicit correction, a failing check, a repeated cluster, or a reproducible reviewer must-fix.
- Before adding a rule line or check for a lesson, delete or merge existing text.
- Turn one lesson into one rule line or one check.
- Run a regression check and the normal review and check gate.
- Commit atomically and record provenance.
- Route a sensitive or larger change to a human-reviewed task.
- Cap automatic upgrades at one cluster per pass.
- Re-evaluate a rule on fresh or held-out cases rather than the case that suggested it.

## Audit a harness

- Inventory agents, playbooks, skills, routes, gates, and checks.
- Trace two or three real tasks through the flow.
- Find missing routes, dead routes, duplicate rules, stops with no next action, loops with no exit, and state that does not survive a handoff.
- Change the highest layer that can hold the fix.
- Test the trigger and the outcome.
- Prune a rule that does not change behavior.

## Failure modes

- monolithic prompt
- topic table with no moment
- hidden branch in prose
- approval on a reversible step
- silent fallback
- unbounded retry
- rule resting on a summary
- rule added from one anecdote
- harness bloat
- benchmark or evaluator gaming
- missing stop condition

## References

- [references/patterns.md](references/patterns.md) holds the decision-table, flow-map, automatic-upgrade gate, fresh-agent brief, and eval/regression templates.
- [references/sources.md](references/sources.md) lists the sources and one-line takeaways.
