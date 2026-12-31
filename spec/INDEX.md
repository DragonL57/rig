## Goal
One allow-everything mode with no approval prompts, a sandbox-confined `bash` whose `network: true` parameter opts into internet access, and Exa's `web_search`, `web_fetch` and `find_similar` tools.

## Architecture
Layered Rust workspace: `contracts`, `agent`, tools and providers, `protocol`, `queue`, `session`, composed by `apps/server`, `apps/tui` and `apps/cli`; the binding rules are in `spec/ARCHITECTURE.md` and the repository's `AGENTS.md` and `ARCHITECTURE.md`.

## Tasks
- RIG-1 | Paste images from clipboard | Done
- RIG-2 | Make tests independent of ambient RIG_* settings | Done
- RIG-3 | Convert WSLg BMP clipboard pictures to PNG | Done
- RIG-4 | Single mode, bash network parameter and extended Exa tools | Done

## Decisions
- DECISION-1 | Image paste behavior follows pi's inline placeholder and attachment model
- DECISION-2 | Single allow-all mode, bash network parameter and extended Exa tools

## Current task
- id: RIG-4
- goal: Remove modes and approval prompts, keep the OS sandbox with a bash `network: true` parameter (default off), add `web_fetch` and `find_similar` beside `web_search`, and drop mode text from the context while keeping the full prompt.

## Next check
`RIG_MODEL=hy4-flash RIG_REASONING_EFFORT=max scripts/check` proves the task's architecture, lint and test criteria with ambient settings exported.

## Stop conditions
- No mode switching, allow/deny rules, approval prompts or mode text in the context or `--help`.
- `bash` stays confined without network by default; `network: true` runs outside the sandbox with network access on Linux and macOS.
- `web_search`, `web_fetch` and `find_similar` are offered with the same secret and untrusted-data bounds; the full prompt, tool specs and instruction loading stay as they were.
- Every test passes with ambient `RIG_*` settings exported and `scripts/check` is green.
