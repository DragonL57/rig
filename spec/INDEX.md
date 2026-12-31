## Goal
Add pi-style pasted-image input to rig chat: paste a screenshot from the clipboard, store it in a rig-owned folder, show a compact placeholder in the composer, and send the image inline to the model.

## Architecture
Layered Rust workspace: `contracts`, `agent`, tools and providers, `protocol`, `queue`, `session`, composed by `apps/server`, `apps/tui` and `apps/cli`; the binding rules are in `spec/ARCHITECTURE.md` and the repository's `AGENTS.md` and `ARCHITECTURE.md`.

## Tasks
- RIG-1 | Paste images from clipboard | Done
- RIG-2 | Make tests independent of ambient RIG_* settings | Todo

## Decisions
- DECISION-1 | Image paste behavior follows pi's inline placeholder and attachment model

## Current task
- id: RIG-2
- goal: Audit every test in `apps/server/src` and `apps/cli/tests` for assumptions about ambient `RIG_*` environment variables so the suite passes in any shell.

## Next check
`RIG_MODEL=hy4-flash RIG_REASONING_EFFORT=max scripts/check` proves the task's architecture, lint and test criteria with ambient settings exported.

## Stop conditions
- Every test passes with ambient `RIG_*` settings exported and `scripts/check` is green; the remaining `RIG_*` assumptions are listed and fixed.
