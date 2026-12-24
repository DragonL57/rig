---
id: decision-2
title: >-
  TASK-1: model shell commands run with the owner's shell privileges in the
  project cwd; cost, trust boundary, and constraint recorded
date: '2026-12-24T16:34:00Z'
status: accepted
---
## Context

TASK-1 designs a harness where a model emits commands that run in the owner's project. The previous agent-state setup ran model actions with the owner's shell privileges in the project directory. A sandbox or container boundary, a permission policy, and tool-layer enforcement for read-only reviewers are not part of v1. The design must state the trust boundary and its cost explicitly.

## Decision

Model shell commands run through `/bin/sh -c` in the project working directory with the owner's shell privileges. Every command has a timeout clamped to the remaining wall time, kills its process group on expiry, and its output is capped at 1 MiB per stream with large output offloaded under the run's `outputs/`. `LocalEnvironment` scrubs `RIG_API_KEY` and `RIG_API_KEY_FILE` and any value containing the configured secret from the child environment. Model output becomes a shell command only after it parses as a `bash` tool call whose JSON arguments contain a non-empty string `command`; malformed, unknown, or missing-command calls append a format-error message and never execute. Reviewer roles are instructed to stay read-only in their prompts, not enforced by the shell.

## Consequences

Trust boundary: repository content read by the model is untrusted data; `harness/` files and the project working tree are trusted local data. Any command the model emits has the owner's access in the project cwd, including writes outside the owned files if the model ignores its brief. Cost: a bad or compromised model command can change files with the owner's permissions; v1 accepts that risk on the owner's local machine and records the out-of-scope sandbox, filesystem permission policy, and network policy in `docs/design.md` and `harness/HARNESS.md`. Constraint: the harness never turns the model into an extra privilege path; the owner's shell privileges are the intended agency surface, and secrets are removed from the child environment before spawning.
