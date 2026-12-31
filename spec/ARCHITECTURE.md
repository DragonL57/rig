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
- `packages/agent/src/conversation.rs` | L3-CONTEXT
- `apps/cli/tests/suite/` | L5-TEST

## Rules
- L1-INPUT: Terminal input and clipboard handling live in `apps/tui`; pasted image bytes never enter the prompt as text. Checked by: `cargo test -p tui`
- L2-STORAGE: Pasted images are stored under the rig-owned home folder, never inside the user's project tree. Checked by: `cargo test -p tui`
- L3-CONTEXT: Image attachments reach the agent as `Message::Image` with their bytes, not as paths alone. Checked by: `cargo test -p agent`
- L4-ARCH: Layers L1-L5 of `AGENTS.md` hold; only `apps/cli` depends on apps. Checked by: `cargo test -p rig-cli --test all suite::repo::architecture`
- L5-TEST: Behaviour changes have failing-first tests at the layer where a person meets them. Checked by: `scripts/check`

## Check command
`scripts/check` proves the rules above.

## Contracts
Exit codes (`apps/server/src/exit.rs`) and `--json` events (`apps/server/src/output/json.rs`) are a public contract and change only with a schema bump and a CHANGELOG entry. ACP and TUI/protocol message shapes are shared with editors and the interface.

## Non-goals
- Rendering images inside the terminal; the composer shows a compact placeholder.
- Adding a new tool to the agent's tool set for reading pasted images.
