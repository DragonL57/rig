---
id: DECISION-6
title: State context and bash guards
date: 2027-01-01
---

## Context
The owner asked for safer `bash` execution and for the agent to follow a stable, quality workflow
without nudges: specific instructions and just enough context for each workflow state, a guard
that refuses complex inline bash and directs the model to write a script file, and a first-use
confirmation for destructive delete commands. The owner pointed at their personal framework in
`agent-state` and asked whether AOrchestra (arXiv:2602.03786) is a good sub-agent design.

## Decision
- Add a `## Context by state` section to `apps/server/src/context/workflow.md`: general
  instructions naming the exact context each stage needs and the artifact it hands on. The block
  stays in the stable `lasting` prefix (C4), out of lean runs (K10), and names no project-specific
  path (C7). State-specific briefs continue to arrive at the end of the conversation as tagged
  data (`<part>`, `<plan_data>`, `<spec_data>`, control notes), never by rewriting the prefix.
- Add two guards inside `packages/tools/src/shell/bash/` before the gate is asked (B14):
  `complex` refuses script-like inline commands and directs the model to write a script file with
  `apply_patch`, review it, then run the file as one short command; `dangerous` refuses a
  destructive delete the first time it is seen in a session lane with a note asking whether it is
  necessary, suggesting a backup, and telling the model that running the exact same command again
  confirms it. Both return `ToolError::Failed` as tagged data (C11) and never ask the person (K5).
- Keep the existing `Hooks` port and `Control` state machine as the enforcement path (G5, K11);
  add no Modulator-like nudge layer, no approval prompt and no mode. From AOrchestra take only
  `(Instruction, Context)` curation for fresh-context briefs; keep rig's fixed tool registry,
  person-chosen model and single-level delegation (C4, C7, C9, K9, K10).

## Alternatives
- A Modulator-style runtime that injects static instructions at each host event: rejected because
  the owner's own `agent-state/framework/harness-engineering.md` records no consistent gain from
  extra wording on workhorse models, and rig's `Control` notes already deliver state changes as
  data (C5, K11).
- Ask the person to approve destructive commands in `apps/server/src/gate.rs`: rejected because
  K5 and M1-SINGLE keep one allow-all mode with no approval prompts; the confirmation is between
  the model and the tool, and the person's explicit instruction is what the model checks.
- AOrchestra's full on-demand `<Instruction, Context, Tools, Model>` orchestrator: rejected
  because per-subtask tool subsets and model selection break the stable prefix (C4), the
  general-only prompt (C7) and the rule that only the person chooses a model (C9); its central
  orchestrator that never executes also adds delegation overhead to rig's lean default (K9).

## Consequences
Full runs carry explicit state-context instructions and two bounded `bash` guards; lean runs get
the guard rules in their short `bash` description; no tool, exit code or `--json` event is added.
Guards are enforced per `BashTool` (one per lane), so a split part gets its own confirmation
state and cannot inherit a main lane's confirmation. The OS sandbox remains the outer boundary
(B3), and a guard refusal never reaches the gate or runs a process.

The matching binding rules in the repository's `ARCHITECTURE.md` carry the same guard and state-context requirements; its core and gate rules hold as before.

## Touched rules
- H8-CTX
- H9-GUARD
- H6-STAGES
