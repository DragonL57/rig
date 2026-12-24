---
version: 1
name: project-knowledge
description: Keeps a project's compiled facts in one tracked file so the next session does not re-derive them. Use before the plan in a project with a knowledge file, after work that changes how the project works, when resuming work, or when the user asks a fact about the project.
---

# Project knowledge

One file holds what the next session would otherwise rediscover, so the next session does not search for it again.

## Find or keep the one home

1. When the project already names its knowledge home in `README.md`, `AGENTS.md`, `HARNESS.md`, or `docs/`, use that file. Keep it the only home.
2. Otherwise create `docs/knowledge.md` and add one line to the project's `AGENTS.md`: "Read `docs/knowledge.md` before the plan; update it in the same commit when the work changes how the project works."

Never keep a second copy of a fact another file states. Never put secrets, keys, tokens, passwords, or personal data in the file. Link files by path; do not paste code.

## Shape

Short sections, one entry per line:

- **Run and test**: exact commands.
- **Architecture**: a few lines that say where behavior lives.
- **Decisions**: `<date> <the choice>, because <the reason>`.
- **Gotchas**: `<what broke>` and `<the fix>`.
- **Terms**: words that mean something special here.

## Read before the plan

Read the file before writing the plan (`{{RIG_HOME}}/playbooks/workflow.md` step 1). Say which line decided a plan choice. When a line contradicts the code, fix it in this change.

## Update in the same commit

After work that changes how the project works, update the file in the same commit. Add or fix one entry for each of these that the work changed: a command or step the next session needs, a decision and its reason, a gotcha, a term. Skip the update when the work taught nothing new; most small changes add nothing.

## Check stale claims when work resumes

Check the file's commands and paths against the repo: a command still runs, a path still exists. Fix what is wrong in that branch, or flag it in the task notes.
