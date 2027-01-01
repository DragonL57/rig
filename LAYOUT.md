# LAYOUT.md

The map of packages, apps and modules: what each holds and the layer it serves. ARCHITECTURE.md
says where a thing goes and what may know what, and AGENTS.md has the rules, tests and checks;
this says what is already there. Read the part for the package you are about to change before
opening files, and change its line in the same change when a module is added, moved, removed or
given another job.

Every dependency points inward (L1-L5). Text a model or person reads of a module lives in a
companion file beside it, brought in with `include_str!`: `told.md`, `told/`, `arguments.json`,
`.txt`, `.html`, `.lark` or `.sb`.

## Packages

### `packages/contracts` (L1)

- `chat.rs`, `catalog.rs`, `pace.rs`: chat-model port, model catalog, reply pace.
- `tool.rs`, `gate.rs`, `person.rs`, `hooks.rs`: tools, effect gate, questions, plugin hooks.
- `history.rs`, `inbox.rs`, `model.rs`, `shape.rs`, `web.rs`: sessions, arrivals, decider, schema and network ports.

### `packages/agent` (L2)

- `agent.rs` and `agent/`: the inner loop, parallel calls, stalls, schema result, window fitting.
- `conversation.rs` and `conversation/`, `history.rs` and `history/`: messages, compaction, pre-request preparation.
- `context.rs`, `observer.rs`, `schema.rs`: stable context, run events, schema result.
- `prompt.md`, `lean.md`, `fakes.rs`: system prompt, lean form (K10), test fakes.

### `packages/tools` (L3)

- `workspace.rs`, `shelf.rs`, `private.rs`: path resolution, day-long text shelf, person-only folders.
- `fs/` and `fs/patch/`: `apply_patch` parsing, gating, atomic writes, symlink safety.
- `seen.rs` and `seen/`: pictures and PDFs extracted from text or command bytes (B13).
- `shell/`: bash tool and its complex-script and delete guards, OS sandbox with `network: true`, process trees, output bounds (B1, B3, B6, B9, B13, B14).
- `mcp.rs` and `mcp/`: the `mcp` JS program, QuickJS engine, MCP client over stdio and HTTP (B1, B12).
- `ask.rs`, `websearch.rs` and `websearch/`: `ask`, and Exa `web_search`, `web_fetch`, `find_similar` (B1a, A7).
- `testing.rs`: test-only temporary directories, stray descriptors, recording gate.
- `build.rs`, `mcp/<revision>/`: flowapi-generated MCP types from the pinned schema.

### `packages/providers/` (L3)

- `kit/`: shared HTTP, OAuth, SSE, streaming, retries and credential storage; no port.
- `models/`: the model catalog, models.dev refresh and `MODELS.md` (B13).
- `local/`: local model servers and settings-named chat hosts (A4).
- `openrouter/`, `anthropic/`, `openai/`: chat completions, Messages and Responses APIs, sign-ins, cache marks (B7, B13).
- A new provider is a package here implementing `Chat`, added as one arm in `apps/server/src/providers.rs`.

### Other packages (L3, L11)

- `packages/protocol`: frames and types on the interface/server seam (W1-W8).
- `packages/acp`: build-time ACP types from the official schemas (L11).
- `packages/queue`: one inbound queue with per-entry policy.
- `packages/plugins`: Agent Plugins loading, skills, servers and hooks (G1-G7).
- `packages/session`: JSON Lines session journal and history store (K8).

## Apps

### `apps/server` (composition root, library `rig`)

- `cli.rs`, `commands.rs`, `commands/`: command line, `exec`, `run`, `plan`, `review`, `spec`, `memory`, ACP.
- `compose.rs`, `rig.rs`: build model, tools, agents, jobs, gate and inbox; drive one lane.
- `agent` configuration: `agents.rs` (K9), `jobs.rs` (B9), `plan.rs` (F1), `review.rs` (K12), `control.rs` (K11).
- `context.rs` and `context/`: stable context, five-job workflow, environment and spec pointer (C4).
- `instructions.rs`, `skills.rs`, `plugins.rs`, `attach.rs`: project instructions, skills, plugins, attached pictures.
- `gate.rs`, `interrupt.rs`, `brake.rs`: always-allow gate (K5), signals, stop conditions.
- `settings.rs`, `choice.rs`, `picker.rs`, `providers.rs`, `app.rs`, `autocompact.rs`: settings, model choice, provider wiring, compaction (C10).
- `output.rs` and `output/`, `error.rs`, `exit.rs`, `logs.rs`: run output, errors, exit codes, log.
- `spec.rs` and `spec/`, `server.rs` and `server/`, `web.rs`: spec templates, interface seam, editor MCP over HTTP.
- `desk.rs`, `arrivals.rs`, `checkpoints.rs`, `meta.rs`, `clock.rs`, `sync.rs`, `testing.rs`: lanes, arrivals, rewind, session metadata, clock, mutexes, test helpers.

### `apps/tui` (interface)

- `app.rs`, `screen.rs`, `composer.rs`, `within.rs`: transcript, live area, composer, selection and rich copy.
- `attach/`, `clipboard.rs`, `control/`, `markdown.rs`: pasted images, clipboard, controls, Markdown rendering.
- `client.rs`, `terminal.rs`, `questions.rs`, `sessions.rs`, `tree.rs`: server link (W1, L8), terminal, person's choices, session list, agent tree.
- `select/`, `widgets/`, `answer/`: selection views, widgets, answers to questions.

### `apps/cli` (the `rig` binary)

- `main.rs`, `terminal.rs`, `hardening.rs`: process start, interface front, key hardening.
- `tests/all.rs`, `tests/common/`, `tests/suite/`: the one integration-test binary, harness and suites.

## Root, scripts and tooling

- Root docs: `README.md`, `CHANGELOG.md`, `MODELS.md`, `RELEASING.md`, `CONTRIBUTING.md`, `SECURITY.md`, `LAYOUT.md`, `AGENTS.md`, `ARCHITECTURE.md`, `CLAUDE.md`.
- `action.yml`, `action/`: the GitHub Action.
- `examples/`, `docs/`, `site/`, `skills/rig/SKILL.md`, `.claude-plugin/`: examples, site guides, website, skill.
- `scripts/check` and `scripts/checks/`: the checks' one entry point and its rules; `scripts/gallery`, `scripts/shots/`: screen pictures.
- `.github/workflows/`, `scripts/runner/`: CI and release jobs.
- `conformance/mcp/`, `benchmark/`: pinned MCP conformance suite; rig scored as an agent.
- `.cargo/config.toml`, `.gitattributes`, `.config/nextest.toml`: build, line-ending and test settings.
