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
- `packages/agent/src/agent.rs` | H1-LOOP
- `packages/tools/src/shelf.rs` | H2-CONTEXT
- `apps/server/src/control.rs` | H3-GUARD
- `apps/server/src/agents.rs` | H4-PHASES, H6-STAGES
- `apps/server/src/context/workflow.md` | H1-LOOP, H4-PHASES, H5-VERIFY, H6-STAGES
- `packages/tools/src/shell/bash/guard.rs` | H9-GUARD
- `apps/cli/tests/suite/` | L5-TEST
- `LAYOUT.md` | H7-MAP

## Rules
- L1-INPUT: Terminal input and clipboard handling live in `apps/tui`; pasted image bytes never enter the prompt as text. Checked by: `cargo test -p tui`. Scope: `apps/tui` input and clipboard. Provenance: RIG-1, DECISION-1. Owner: owner of `apps/tui`
- L2-STORAGE: Pasted images are stored under the rig-owned home folder, never inside the user's project tree. Checked by: `cargo test -p tui`. Scope: attached-picture storage. Provenance: RIG-1, DECISION-1. Owner: owner of `apps/tui`
- L3-CONTEXT: Image attachments reach the agent as `Message::Image` with their bytes, not as paths alone. Checked by: `cargo test -p agent`. Scope: image messages to the agent. Provenance: RIG-1, DECISION-1. Owner: owner of `packages/agent`
- L4-ARCH: Layers L1-L5 of `AGENTS.md` hold; only `apps/cli` depends on apps. Checked by: `cargo test -p rig-cli --test all suite::repo::architecture`. Scope: workspace dependencies. Provenance: ARCHITECTURE.md. Owner: repository owner
- L5-TEST: Behaviour changes have failing-first tests at the layer where a person meets them. Checked by: `scripts/check`. Scope: all behaviour changes. Provenance: AGENTS.md. Owner: repository owner
- M1-SINGLE: One mode; no mode switching, allow/deny rules, approval prompts or mode text in the context or `--help`. Checked by: `cargo test -p rig-cli --test all`. Scope: gate, context and help. Provenance: RIG-4, DECISION-2. Owner: owner of `apps/server/src/gate.rs`
- M2-SANDBOX: `bash` runs in the OS sandbox with no network by default; `network: true` runs outside the sandbox with network access on Linux and macOS. Checked by: `cargo test -p tools shell::sandbox`. Scope: `bash` execution. Provenance: RIG-4, DECISION-2. Owner: owner of `packages/tools/src/shell/sandbox/`
- M3-EXA: `web_search`, `web_fetch` and `find_similar` share `EXA_API_KEY` hiding, untrusted-data stripping and the 20 s / 1 MB / 12,000-character bounds. Checked by: `cargo test -p tools websearch`. Scope: Exa tools. Provenance: RIG-4, DECISION-2. Owner: owner of `packages/tools/src/websearch/`
- H1-LOOP: An outer loop accepts one goal and an inner loop calls the model, runs its tool calls and appends one result per call as tagged data until the model answers with no call. Refusals and failures return to the model with what happened and how to go on. Checked by: `cargo test -p agent` and `cargo test -p rig-cli --test all suite::exec`. Scope: agent loop and tagged data. Provenance: DECISION-3. Owner: owner of `packages/agent`
- H2-CONTEXT: Oversized tool results are cut with a note to ask for a smaller part, with the full text kept on the shelf; the stable prefix stays cacheable and the conversation compacts before the model's price step. Checked by: `cargo test -p agent` and `cargo test -p tools`. Scope: prompt assembly and compaction. Provenance: RIG-10, DECISION-7. Owner: owner of `packages/agent` and providers
- H3-GUARD: A task's steps, tokens, cost and time are bounded by values the app enforces, and effects outside the conversation pass through the gate and OS sandbox in one allow-all mode with no approval prompts. Checked by: `cargo test -p tools shell::sandbox` and `cargo test -p rig-cli --test all suite::exec`. Scope: budgets and effect gate. Provenance: DECISION-3. Owner: owner of `apps/server/src/control.rs`
- H4-PHASES: Independent parts of a job run in fresh contexts with self-contained briefs, and the lead checks each short note (what it did, found, left) before the next handoff. Checked by: `cargo test -p rig-cli --test all suite::split`. Scope: split and spawned agents. Provenance: DECISION-3. Owner: owner of `apps/server/src/agents.rs`
- H5-VERIFY: A change is proved by its named check and inspected actual outcome, not the model's final answer; findings name a concrete file, line, test or requirement. Checked by: `scripts/check --all`. Scope: named checks, evidence and spec rules. Provenance: DECISION-8. Owner: owner of `scripts/check`
- H6-STAGES: The standing workflow of a full run directs the main agent's stage order: parallel research before planning, a main-agent plan naming its proving check, an independent fresh-context review of that plan, split implementation on the pieces the model names with failing checks, adversarial review of the result (at most two rounds) with recorded disagreements and human skim/settle/reopen, and finalize/commit/push only on the person's command after plan, spec and checks are complete. Each model turn still ends on a message with no call; no tool, approval prompt or allow/deny rule is added. Checked by: `cargo test -p server --lib context::tests` and `cargo test -p rig-cli --test all suite::exec`. Scope: standing workflow guidance. Provenance: RIG-6, DECISION-4, DECISION-8. Owner: owner of `apps/server/src/context/workflow.md`
- H7-MAP: `LAYOUT.md` maps packages, apps and modules rather than every file: one short line per module group naming its role and layer rule, updated in the same change when a module is added, moved, removed or reassigned. Checked by: `scripts/check --all`. Scope: `LAYOUT.md` under 8192 bytes and valid links. Provenance: DECISION-5. Owner: repository owner
- H8-CTX: The standing workflow names the exact context each state needs and the artifact it hands on, keeping the stable prefix cacheable and state-specific briefs as tagged data at the end. Checked by: `cargo test -p server --lib context::tests`. Scope: context assembly and state briefs. Provenance: RIG-9, DECISION-6. Owner: owner of `apps/server/src/context.rs`
- H9-GUARD: `bash` refuses complex inline scripts with a write-a-script-file remedy, and refuses a destructive delete once until the exact same command is run again to confirm; no approval prompt or mode switch. Checked by: `cargo test -p tools --lib shell::bash`. Scope: `bash` guards. Provenance: RIG-9, DECISION-6. Owner: owner of `packages/tools/src/shell/bash/guard.rs`

## Check command
`RIG_MODEL=hy4-flash RIG_REASONING_EFFORT=max scripts/check --all` proves the rules above.

## Contracts
Exit codes (`apps/server/src/exit.rs`) and `--json` events (`apps/server/src/output/json.rs`) are a public contract and change only with a schema bump and a CHANGELOG entry. ACP and TUI/protocol message shapes are shared with editors and the interface.

## Non-goals
- Rendering images inside the terminal; the composer shows a compact placeholder.
- Adding a new tool to the agent's tool set for reading pasted images.
