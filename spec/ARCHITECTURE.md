---
status: draft
---

Changing a rule's meaning, adding a layer or breaking a contract requires a decision file under
`spec/decisions/` and an edit to this document before the code changes.

## Layers
- contracts | ports only, no logic | none
- agent | loop, conversation, history, system prompt | contracts
- tools and stores | tools, workspace paths, providers, history store | contracts and provider kit
- protocol | interface/server messages | none
- apps | composition: `server`, `tui`, `cli` | packages, apps only from `cli`

## File map
- `apps/tui/src/composer/` | L1-INPUT
- `apps/tui/src/clipboard.rs` | L1-INPUT
- `apps/tui/src/attach/unix.rs` | L2-STORAGE
- `apps/tui/src/attach/bmp.rs` | L2-STORAGE
- `apps/server/src/context.rs` | L3-CONTEXT
- `apps/server/src/gate.rs` | M1-SINGLE
- `apps/server/src/cli.rs` | M1-SINGLE
- `packages/tools/src/shell/bash.rs` | M2-SANDBOX
- `packages/tools/src/shell/sandbox/` | M2-SANDBOX
- `packages/tools/src/websearch/` | M3-EXA
- `packages/agent/src/conversation.rs` | L3-CONTEXT
- `apps/cli/tests/suite/` | L5-TEST

## Rules
- L1-INPUT: Terminal input and clipboard handling live in `apps/tui`; pasted image bytes never enter the prompt as text. Checked by: `cargo test -p tui`
- L2-STORAGE: Pasted images are stored under the rig-owned home folder, never inside the user's project tree. Checked by: `cargo test -p tui`
- L3-CONTEXT: Image attachments reach the agent as `Message::Image` with their bytes, not as paths alone. Checked by: `cargo test -p agent`
- L4-ARCH: Layers L1-L5 of `AGENTS.md` hold; only `apps/cli` depends on apps. Checked by: `cargo test -p rig-cli --test all suite::repo::architecture`
- L5-TEST: Behaviour changes have failing-first tests at the layer where a person meets them. Checked by: `scripts/check`
- M1-SINGLE: One mode; no mode switching, allow/deny rules, approval prompts or mode text in the context or `--help`. Checked by: `cargo test -p rig-cli --test all`
- M2-SANDBOX: `bash` runs in the OS sandbox with no network by default; `network: true` runs outside the sandbox with network access on Linux and macOS. Checked by: `cargo test -p tools shell::sandbox`
- M3-EXA: `web_search`, `web_fetch` and `find_similar` share `EXA_API_KEY` hiding, untrusted-data stripping and the 20 s / 1 MB / 12,000-character bounds. Checked by: `cargo test -p tools websearch`

## Check command
`RIG_MODEL=hy4-flash RIG_REASONING_EFFORT=max scripts/check` proves the rules above.

## Contracts
Exit codes (`apps/server/src/exit.rs`) and `--json` events (`apps/server/src/output/json.rs`) are a public contract and change only with a schema bump and a CHANGELOG entry. ACP and TUI/protocol message shapes are shared with editors and the interface.

## Non-goals
- Rendering images inside the terminal; the composer shows a compact placeholder.
- Adding a new tool to the agent's tool set for reading pasted images.
