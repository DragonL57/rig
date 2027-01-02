# AGENTS.md

Instructions for AI coding agents working on this repository.

**ARCHITECTURE.md is binding: follow it strictly.** Read it before any change. It fixes the
layers and the crates of each, what may know what, and the rules by id (L, C, P, A, G,
K, W, R, S). Every new file goes where its layer says, in its crate's place. A change that
does not fit is redesigned, or ARCHITECTURE.md is changed first, in its own commit, with the
owner's agreement; an exception is never made in code. Cite the rule ids a change touches.

`rig` is a lightweight, high-performance coding agent for the terminal, ACP editor clients and CI. It has eight tools: `bash` (commands: the model reads and searches with it and runs the checks, one still running after 120 s going on in the background as a job, B1-B4, B9), `apply_patch` (every file it adds, changes, deletes or moves, as a patch of free text, B5), `ask`, a question to the person that the app answers, `agents`, other agents it starts (each a session with a parent, run in parallel), `jobs`, monitors and schedules, and `web_search`, `web_fetch` and `find_similar`, Exa web search, contents and similar on `EXA_API_KEY` (B1a). A session with MCP servers has a ninth, `mcp`: a JavaScript program the model writes, in which each server is an object and each of its tools a function, run in an engine that is rig started again with no way to the system but the calls rig makes for it (B1, B12). The tool set is deliberately minimal: no extra tools; a model on the person's machine is offered less, without `agents`, `jobs` and `web_search` (K10). A new capability goes into one of these (as an action), or is left to the shell; adding a tool is an owner decision recorded in ARCHITECTURE.md. Plugins in the Agent Plugins format (skills, MCP servers, hooks) add no tool of their own: their skills are listed to the model and read through `bash`, their servers called by the programs of `mcp`, their hooks called through a port (ARCHITECTURE.md G1-G7). An ACP client's servers are called the same way: a local one (stdio) is a process under the same gate and sandbox as a command (A1, B3, R10); one over Streamable HTTP has each listing and call asked of the gate as an effect beyond the sandbox, its subject the server's whole address and the operation, matched as one text (`Subject::Address`), the network through the `web` port the app implements (B1, B6).

## Layout

Packages and three apps: the server (the composition root), the interface and the binary. Every dependency points inward (rules L1-L5 below).

- `packages/contracts`: ports only, no logic.
- `packages/agent`: the agent: the loop, the conversation, how history is prepared, the system prompt (`prompt.md`).
- `packages/plugins`: Agent Plugins (ARCHITECTURE.md G1-G7): a plugin read and checked, its skills, servers and hooks, and what a hook's answer comes to.
- `packages/tools`: the tools (`fs/`, `shell/`, `ask.rs`, `mcp/` with its engine and the client that reaches the servers, `websearch.rs`), and `workspace.rs`, where paths resolve.
- `packages/providers/`: the models' providers, a package each: `kit/` (what they share), `models/` (the model catalog, MODELS.md), `local/`, `openrouter/`, `anthropic/`, `openai/`.
- `packages/protocol`: what the interface and the server say to each other (ARCHITECTURE.md W1-W8).
- `packages/queue`: the primitive an app composes, with no workspace dependency.
- `packages/acp`: ACP's types (L11), made at build time by flowapi from the official schemas.
- The lab's libraries, pinned in the root `Cargo.toml` and never kept as workspace crates: flowschema (`github.com/localixai/flowschema`), which `--schema` is checked by, named by the server alone (ARCHITECTURE.md P8); flowdown (`github.com/localixai/flowdown`, its Rust crate), which reads the Markdown a model writes into the tree the interface draws (L7); flowapi (`github.com/localixai/flowapi`, its core and Rust target), a build dependency of `tools` and `acp`, which makes the MCP types from the specification's `schema.json` (`packages/tools/mcp/<revision>/`, `build.rs`). A change to how data is checked, how Markdown is read or how types are made is made there, then the pin moves here.
- `packages/session`: the history store, a JSON Lines file per session.
- `apps/server`: the composition root, package `server`, its library `rig`.
- `apps/tui`: the session's interface, package `tui`.
- `apps/cli`: the `rig` binary, package `rig-cli`, and the one integration-test binary, `tests/all.rs`.
- `action.yml` and `action/`: the GitHub Action. `examples/`: ready-made uses. `skills/rig/SKILL.md`: the skill.
- `docs/`: the guides, each a page of the site. `site/`: the website (npm, Vite, React).
- `scripts/`: `check` (the checks' one entry point, below) with `checks/`, the hooks, the release and the runners' scripts. `benchmark/`: rig scored as an agent.

**[LAYOUT.md](LAYOUT.md) is the map of packages and modules**: what each holds and the layer it serves. Read the part for the package you are about to change before opening files to find out, and change its line in the same change when a module is added, moved, removed or given another job.

## Rules

Layers (checked by `apps/cli/tests/suite/repo/architecture.rs`):

- L1: `contracts` depends on no workspace package.
- L2: `agent` depends only on `contracts`.
- L3: tools and stores (every other package under `packages/`) depend only on `contracts`; the primitive an app composes (`queue`) on no workspace package; providers (under `packages/providers/`) only on `contracts` and the provider kit, which depends on no workspace package. A tool knows nothing of the agent, the models or the other tools. A provider knows nothing of tools or of the other providers.
- L4: only apps compose packages. Only the binary (`apps/cli`) depends on apps: the server and the interface (its tests list the two again, with their `testing` features); nothing else depends on an app.
- L5: `contracts` and `agent` name no tool or provider: no browser, page, URL, OpenRouter, OpenAI, model name. The agent learns what a tool's world is like through `ToolSpec::description`. Where the run happens (the directory, the system) reaches the agent through the app's context.

Behaviour:

- Two loops carry a run: the outer loop accepts one goal at a time, and the inner loop calls the model, runs its tool calls and appends one result per call as tagged data until the model answers with no call. Refusals and failures return to the model with what happened and how to go on; nothing judges the final answer or pushes for another turn (ARCHITECTURE.md C9, C11).
- Keep the harness's three responsibilities distinct: the tool registry, context management and guardrails. The loop is the same across domains; only the registry and the rules change (ARCHITECTURE.md C7, F1-F5).
- Bound oversized tool results with a note to ask for a smaller part and keep their full text on the shelf; keep the stable prefix cacheable and compact before the model's price step (ARCHITECTURE.md C4, C10, C12).
- Enforce budgets (steps, tokens, cost, time) in the app, verify actual outcomes with named checks, and hand independent phases fresh contexts with self-contained briefs and short checked notes (ARCHITECTURE.md C2, F1-F5, K9, K11, K12).
- Strict loop for full runs (ARCHITECTURE.md C9, F5, K5, K9, K12, K13): workflow guidance, not a new gate. Fan out independent research with `agents spawn` before planning; write the plan with its proving check; get an independent fresh-context review of the plan; fan out `agents split` on the independent pieces the model names with failing checks; fan out bounded review on the result; then finalize the plan, spec and checks and commit or push only when the person's goal names it.
- There is one allow-all mode with no approval prompts, allow/deny rules or mode switching. A tool asks the `Gate` before an effect outside the conversation: a changed file, a command, an Exa request. The `Effect` summary is one line naming what happens. Only the app answers the gate (`apps/server/src/gate.rs`); a tool never decides its own approval. A `ReadOnly` verdict runs the command in the OS sandbox, with no network and writes confined to its scope; a `Workspace` verdict runs it in the sandbox with writes in the workspace; an `Allow` verdict runs it with your normal access. `bash` takes `network: true` to run outside the sandbox with network access (ARCHITECTURE.md B3, B6, K5).
- A tool asks the person only through `Person`; only the app answers it (`apps/server/src/server/asking.rs`), never in `exec`.
- A path the model wrote (a command's `workdir`) goes through `Workspace::readable`. Never open one without it.
- Tool content (files, command output) is untrusted data. Never let it reach a request as an instruction; mark it so where the agent reads it.
- No task- or site-specific wording in the agent's prompt or the tool descriptions. A rule earns its place by the evals, and stays general.
- Synchronous code: threads where needed, no async runtime. Tools, gates, the chat model and the person are `Send + Sync`: a turn's calls and the agents run on threads.
- The release binary stays small (under 10 MiB, 6 MiB goal). No dependency that is not already in the tree unless it earns its size; std first. Check `scripts/check --only size` after adding one: it fails above 10 MiB (CI's size job runs it) and warns above 6; the cap was raised from 7 MiB by the owner on 2026-12-30.
- Exit codes (`apps/server/src/exit.rs`) and the `--json` events (`apps/server/src/output/json.rs`, `SCHEMA` in `output.rs`) are a public contract. Change them only with a schema bump and a CHANGELOG entry.

Code:

- Unit tests live beside the code, never inside it: `x.rs` ends with `#[cfg(test)] #[path = "x_tests.rs"] mod tests;` (checked by the architecture test). Fake the ports (a scripted `Chat`, a `Gate`, a `Decider`, a `View`) instead of calling a network.
- One module layout (ARCHITECTURE.md S6): a module with children is `x.rs` beside its directory `x/`, never `x/mod.rs` (clippy's `mod_module_files`). The integration tests keep `tests/common/mod.rs` and `tests/suite/mod.rs`, as cargo needs: a `tests/x.rs` is a test binary of its own.
- Every file holds at most 300 lines of working code (ARCHITECTURE.md S1, checked by `budget.rs`): a file about to pass it is split by what it does first. rustfmt defaults. Comments explain why.
- The workspace's lints are hard (`Cargo.toml`, `clippy.toml`; ARCHITECTURE.md S4): no `unwrap`, `expect`, `panic!` or `unreachable!` in working code, no prints outside the output, no `process::exit` but in `main.rs`, no `Rc`/`Cell`/`RefCell`, functions at most 100 lines, `pub` only across crates. Our own enums are matched exhaustively, no `_` arm (S10); a struct's fields are all bare `pub` or none, another crate reading a private one through a method (P3); `write!` into a String, not `push_str(&format!(..))`; a default built lazily (`unwrap_or_else`, `map_or_else`); `clone_from` over a value already there; `sort_unstable` for primitives; a parameter only read is borrowed; a method returning a changed copy is `#[must_use]`; no dependency left unused (the clippy checks). Never turn a lint off in `Cargo.toml` or for a whole module to get a change through: handle the case; the exception is an `#[expect(lint, reason = "...")]` on the smallest item, never an `#[allow]` (an exception that no longer applies fails the build); one that fires on one system or build only goes under `cfg_attr`, and a foreign enum's `_` arm names the enum in its reason. `unsafe` only in `tools` and the apps (S5).
- The project stays under 70,000 lines of working code (`apps/cli/tests/suite/repo/budget.rs`; build scripts count; tests, comments and blanks do not). This is the maximum. New code is paid for first by cutting or simplifying existing code. If a change still cannot fit, stop and ask the owner before going over: say how many lines it needs, what was already cut, why the rest cannot be, and the alternatives. Never raise the limit on your own.
- English only, in code, comments and docs.

## Lab ids

The lab's engineering standard names the same rules across repositories; a change cites both,
`P6 (LS-ERR-3)`. This repository's ids (ARCHITECTURE.md) and the lab's:

| Here | Lab id |
| --- | --- |
| L1–L7 | LS-ARCH-1, LS-ARCH-2 |
| L10 | LS-ARCH-6 |
| C1, C2 | LS-CORE-2, LS-CORE-3 |
| C3, S10 | LS-TYPE-3 |
| C5 | LS-SEC-1 |
| P1 | LS-CORE-4 |
| P2, P5, R5, K6 | LS-ERR-2 |
| P3, P4 | LS-TYPE-2, LS-TYPE-6 |
| P6 | LS-ERR-3 |
| A7 | LS-DEP-1 |
| A1, B3 | LS-SEC-4 |
| R1, R2, R6, R7, R8 | LS-RS-4, LS-EVID-5 |
| R3, R9 | LS-EVT-6, LS-EVT-1 |
| R4, S4 | LS-ERR-1, LS-GATE-5 |
| R10 | LS-SEC-5 |
| S1, S2 | LS-REPO-1, LS-REPO-6 |
| S3, S6 | LS-REPO-3, LS-DOC-3 |
| S5, S11 | LS-SEC-3 (the compiler too: `#![forbid(unsafe_code)]` in every crate that calls no OS) |
| S7, S8 | LS-DOC-7, LS-EVID-7 |

## Tests first (TDD)

Every change is red, green, refactor:

- A bug: first a test that reproduces it, at the layer where a person meets it, run and seen failing for the right reason; then the fix; then the test passes. The red run is the proof the test can fail: never break working code to get one.
- A feature or a change of behaviour: its tests first, written from what a person does and sees (keys pressed, the screen, what the model was sent), then the code.
- Refactor only on green. A test that cannot fail, or that restates a text or a constant, is deleted, not kept.

The layers:

- unit tests beside the code (`x_tests.rs`), with the ports faked;
- screen tests in the crate: the `App` driven by keys and events and drawn into a `vt100` screen (`apps/tui/src/test_support.rs`), asserting what the screen shows, never the app's fields;
- one integration binary, `apps/cli/tests/all.rs` (`common/` for the harness, `suite/` for the tests): the real binary against a scripted model server that keeps every request (assert what the model received), and pty flows in `suite/tui/` that press keys and read the screen as a person does.

A change to what a person sees is looked at before it is called done: `scripts/gallery` draws every screen of the interface (agents, background commands, monitors, schedules, questions, typing, the lists, a narrow terminal) as pictures on one page, `target/rig-gallery/index.html`, in about ten seconds and with no network (`scripts/gallery agents` for one scene; the screens as text are beside the pictures). A new screen or state gets a scene in `apps/cli/tests/suite/gallery/`.

## When changing behaviour

Update these together:

- the `--help` text (clap doc comments in `apps/server/src/cli.rs`);
- `README.md`;
- `CHANGELOG.md`, under `## Unreleased`.

## Checks

`scripts/check` is the one entry point, and the same commands run everywhere: by hand, in the git hooks, in Claude Code's Stop hook, and in CI (each step of `.github/workflows/ci.yml` is `scripts/check --only NAME`). It prints a plan (each check, its scope, why), runs it in one fixed order, stops at the first failure with that check's output, and ends with one summary line; exit 0, 1, or 2 for a usage error. `scripts/check --list` names the checks, `--plan` prints the plan for the paths on stdin.

What runs when:

- Before you say a change is done: `scripts/check`. The checks the branch's change needs: everything changed since the merge base with main, plus the working tree (staged, unstaged, untracked).
- When a Claude Code agent ends its turn: `scripts/check --fast` (`scripts/hooks/claude-stop`, in `.claude/settings.json`), only when the working tree changed since a check last saw it (a stamp in `target/rig-check/`), so an unchanged tree costs nothing. A failure blocks the stop with its output; the same failing tree is let through the second time, with a note. It changes no file and stops after 240 s. `RIG_STOP_CHECK=off` turns it off.
- `git commit`: `scripts/check --fast --staged` on what the commit stages (a staged file with unstaged edits is refused: the checks read the working tree). `git push`: `scripts/check --fast` on what is pushed (since the remote's commit), in seconds; the tests, the size and the site run in CI, and by hand with `scripts/check` before a change is called done. Install both once with `scripts/setup` (`git config core.hooksPath scripts/hooks`); `--no-verify` skips them.
- CI: every check but `coverage`, a job for each group (`check`, `windows`, `size`, `site`, `action`). `scripts/check --all` runs the same set locally, in CI's order; add `--coverage` before a release.
`spec/` validates the spec with `rig spec validate` (not in `--fast`).

The plan comes from the changed paths alone (`scripts/checks/plan.awk`, with an example of each rule in `scripts/checks/check_test.sh`): a crate's directory brings `fmt`, `clippy` and `test` for the crate and its dependents (cargo metadata's graph; `--fast`: clippy on the crate alone), and `windows`, the workspace linted as Windows builds it (skipped without the target: `rustup target add x86_64-pc-windows-msvc`); the root `Cargo.toml`, `Cargo.lock`, `clippy.toml` or `rust-toolchain.toml` the same for the workspace; a manifest, the lock or the toolchain the release `size`; anything the repository's rules (`repo`: `suite::repo`, unless the tests run them); `packages/tools` (or a crate it depends on), the root's manifests, `conformance/` or `apps/server/examples/` the `mcp` check (the MCP client against the official conformance suite, `conformance/mcp`; skipped without its `node_modules`); `site/`, `docs/` or `examples/README.md` the `site` build; `action.yml` or `action/` the `action` tests; `scripts/check` or `scripts/checks/` the checks' own tests (`check-test`); a shell script `shellcheck`; a workflow, `action.yml` or an example `actionlint`, and an example the `examples` conventions; `skills/` or `.claude-plugin/` the `skill` check (the skill's frontmatter through the pinned yq, the skills the plugin's manifest lists through the pinned jq); Markdown, or a path gone, `mdlinks` (relative links and anchors); anything, `secrets` (gitleaks on every commit and on what the index and the working tree change; a finding known to be fake goes in `.gitleaksignore` by its fingerprint). `--fast` leaves out the tests, Windows, the size, the MCP suite and the site. The linters are pinned (shellcheck, actionlint, yq, jq, gitleaks in `scripts/checks/tools.sh`): downloaded once into `~/.cache/rig/tools`, each checked against its SHA-256, never the one on the PATH.

Ratchets: the line budget and the 300-line files (`budget.rs`), the `expect`s in working code, which only fall (`code.rs`, S4), the coverage floor (`scripts/coverage.sh`), the MCP conformance suite's lists of failing scenarios, which only shrink (`conformance/mcp/REVISION.failing`), and the binary's cap (`size`: fails above 10 MiB, warns above 6).

What the checks run (`scripts/checks/run.sh`), and the rest by hand:

```bash
cargo fmt --all --check                                       # fmt
cargo clippy --workspace --all-targets -- -D warnings          # clippy
cargo clippy --workspace --lib --bins -- -D warnings -D unused_crate_dependencies  # then: no dependency unused (tests left out)
cargo test --workspace            # test: unit tests, apps/cli/tests/all.rs (the binary, the layer rules)
cargo test -p rig-cli --test all -- suite::repo::                  # repo: the repository's rules alone
cargo run --quiet --locked --offline --bin rig -- spec validate  # spec: validate spec/ (headings, rules, evidence)
scripts/check --only windows      # windows: clippy for x86_64-pc-windows-msvc, its tests compiled; on Windows itself, the tests that run there
cargo nextest run --workspace     # the same tests under cargo-nextest
scripts/coverage.sh               # coverage: line coverage with cargo-llvm-cov; fails under 90% (raised with coverage, never lowered)
cargo build --release             # size: target/release/rig under 10 MiB, warned above 6
(cd conformance/mcp && npm ci) && sh scripts/checks/mcp.sh  # mcp: the official MCP conformance suite, scored client scenarios of each revision; the failing ones listed in conformance/mcp/REVISION.failing, which only shrinks
(cd site && npm ci && npm run build)  # site: types, build, prerender (scripts/check skips it without site/node_modules)
bash action/test.sh               # action: the action's script on a stub rig
sh scripts/checks/check_test.sh   # check-test: the plan's examples, the link and skill checkers'
sh scripts/checks/mdlinks.sh      # mdlinks: relative links and anchors in every Markdown file
sh scripts/checks/skill.sh        # skill: the skill's frontmatter (YAML, name, description, allowed-tools) and the plugin manifest's skills
scripts/check --only secrets      # secrets: gitleaks (pinned) on every commit and the working tree's changes
scripts/check --only shellcheck,actionlint,examples  # the pinned linters, and the examples' conventions
```

- The log, `~/.config/rig/logs/rig.log`: what every rig process did (each call with its arguments, each failure, each task's end); `RUST_LOG=rig=debug` adds the model's turns and words, `RUST_LOG=off` keeps nothing.
- `rig -v` shows each tool result and model turn in the trace.
