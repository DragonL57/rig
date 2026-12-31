---
id: DECISION-3
title: Harness rules from the empty-loop design
date: 2026-12-31
---

## Context
Tejas Kumar's AI Engineer Code Summit 2026 workshop builds a coding agent from a `while (true)`
loop and identifies three responsibilities around it: a tool registry, context management and
guardrails. It shows that a task is an outer loop containing an inner tool loop, that refusals and
errors must return to the model as tool results, that oversized tool results and pricing thresholds
need explicit bounds, and that long jobs succeed more often when split into fresh-context phases
with a self-contained brief and a short checked note. Rig already implements most of these pieces
across `packages/agent`, `apps/server` and `spec/`, but its standing workflow and binding rules did
not state them together.

## Decision
State the two loops, descriptive tool results, bounded context, enforced usage limits, phase
briefs with short checked notes and actual-outcome verification in the standing workflow
(`apps/server/src/context/workflow.md`), `ARCHITECTURE.md`, `AGENTS.md` and
`spec/ARCHITECTURE.md` (H1-LOOP, H2-CONTEXT, H3-GUARD, H4-PHASES, H5-VERIFY). Keep DECISION-2
intact: one allow-all mode, no approval prompts, and the OS sandbox confining `bash` by default
with `network: true` as the model's opt-in.

## Alternatives
- Reintroduce interactive approval prompts and allow/deny rules from the workshop's `ASK_FIRST`
  set: rejected by the owner's DECISION-2; the OS sandbox and plugin hooks supply the enforceable
  boundary instead.
- Add a new tool such as `run_phase` to the agent's registry: rejected because `agents` and
  `--plan` already carry fresh-context phases and briefs through the existing tools (B1).
- Change only the prose of the workflow without adding checked rules to `spec/ARCHITECTURE.md`:
  rejected, because the spec is the working file the agent reads before changing the project.

## Consequences
The model sees the full five-job workflow on every full run, including how the inner loop ends,
how refusals reach it and what a phase handoff carries. Lean runs keep their short rules (K10).
No tool, exit code, `--json` event or prompt cache prefix changes.

## Touched rules
- H1-LOOP
- H2-CONTEXT
- H3-GUARD
- H4-PHASES
- H5-VERIFY
- M1-SINGLE
- M2-SANDBOX
- L5-TEST
