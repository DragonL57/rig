---
id: TASK-1
title: Build the native Rust rig harness (v1)
status: Done
assignee:
  - '@thelong'
created_date: '2026-12-24T15:21:00Z'
updated_date: '2026-12-24T17:53:00Z'
labels: []
dependencies: []
priority: high
ordinal: 1000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Reimplement the agent-state rig setup as rig's own native harness: a standalone Rust agent runtime built ground-up on the mini-swe-agent design (linear message list, one bash tool, independent subprocess actions, exception-driven exit flow, trajectory saved every step). This is not a pi configuration and adds no dependency on pi or on mini-swe-agent. It carries the rig's contract, playbooks, role agents, skills, run-graph ledger, observation store, and Backlog work tracking. The design is documented formally from harness-engineering sources with diagrams.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 `cargo test` builds the crate and passes all unit and integration tests, and `cargo build --release` succeeds
- [x] #2 `tests/model_http.rs` with a fake OpenAI-compatible server: `rig run` executes a bash tool call, appends the observation, detects the submit marker, returns exit_status Submitted, and saves a trajectory JSON with `trajectory_format: "rig-1.0"` holding the linear message list; a response with no tool call appends the format-error message and three consecutive format errors end with RepeatedFormatError; an oversized response body above RIG_MAX_RESPONSE_BYTES ends ModelError with no retry
- [x] #3 Step-limit, wall-time-limit, and cost-limit tests end with LimitsExceeded or TimeExceeded, each reads trajectory.json from the run directory and asserts the last step's messages and exit status, and a cost limit set without both price variables fails at config load naming RIG_INPUT_COST_PER_MTOK and RIG_OUTPUT_COST_PER_MTOK
- [x] #4 `rig role <name>` loads role front matter (version, max_turns, optional model), composes contract plus role body, and writes a JSON result at `<run-dir>/result.json` (plus a copy at `--out` when given) with role, exit_status, submission, steps, cost_usd, and trajectory; an invalid or traversal role name fails before any file open; a missing role errors naming the path
- [x] #5 Workflow tests cover mark successors and skip cases, fail returns, stop rules, first-mark note rule, unresolved fail-return skip ban, next, graph, ledger schema validation, concurrent marks serializing under flock with no lost update, and plan lint (unit fields, disjoint files, waits, cycles, Fan-out order, Done when, placeholder tokens)
- [x] #6 Observe tests cover new/list/brief/check/resolve with the versioned TOML header, target validation for skill, agent, playbook, contract, and tool rejected before path join, local-store tracking, the due threshold of 10 open entries or 14 days, and archive destinations observations/archive/ and observations/local/archive/
- [x] #7 Asset tests pass: contract, task template, 18 playbooks, 7 roles, and 5 skills each carry version 1 front matter, resolve {{RIG_HOME}}, and contain no {{AGENT_STATE}} and no pi-only tool names; contract, role, and template loaders reject a missing version naming the path; the env test proves tool output, offloaded files, and the trajectory never contain the API key
- [x] #8 docs/harness-engineering.md cites HARNESS-DB nine layers, LangChain anatomy, Anthropic long-running harness patterns, and the CAR split with Mermaid diagrams; docs/design.md has the component and module map, data flow, run-loop and workflow state machines, versioned stores with retention, trust boundaries, and Mermaid diagrams
- [x] #9 Smoke run: rig run against the configured commandcode endpoint submitted a task and saved a trajectory with exit_status Submitted and usage recorded, OR is reported UNVERIFIED with the missing prerequisite named
- [x] #10 TASK-1 is Done with checked acceptance criteria, evidence notes, final summary, Phases chain, CHANGELOG Unreleased entry carrying TASK-1, the backlog decision records (native Rust, local-shell trust, storage layout, at-rest data and retention), and one local commit TASK-1 feat: build the native Rust rig harness
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
Reimplement the agent-state rig setup as rig's own native harness: a standalone Rust agent runtime built ground-up on the mini-swe-agent design (one linear message list, one bash tool, independent subprocess actions, exception-driven exit flow, trajectory saved every step) that carries the rig's contract, playbooks, role agents, skills, run-graph ledger, observation store, and Backlog work tracking. This is rig itself, not a rig rendered onto pi, and it adds no dependency on pi or on mini-swe-agent.

### Interpretation and defaults

- Native means `rig` owns the CLI, agent loop, model adapter, bash environment, role runner, workflow ledger, observation store, and harness asset home (`harness/`). The pi host, its renderer, and its extensions stay out.
- Out of scope for v1: sandbox or container isolation, network policy, MCP tools, browser tools, websearch, UI skills (apple-design, browser-sessions), context compaction, the workspace manager, pi rendering and extensions, remote git operations, tool-layer enforcement of read-only reviewer roles, and Windows.
- Model config comes from env vars `RIG_MODEL`, `RIG_API_BASE`, `RIG_API_KEY` or `RIG_API_KEY_FILE`, overridden by CLI flags; no provider URL or key is hard-coded. `Config::load` is the single owner of every limit and produces one `Limits` value passed into `ModelConfig`, `AgentConfig`, and `EnvConfig`. Defaults: max steps 100, wall-time limit 3600 s, command timeout 120 s, model request timeout 120 s (clamped to remaining wall time), max output tokens 4096, model response body cap 4 MiB (`RIG_MAX_RESPONSE_BYTES`, default 4194304; an oversized response is a fatal `ModelError` with no retry), retries 3, no cost limit unless set. `RIG_COST_LIMIT`/`--cost-limit` (USD) requires both `RIG_INPUT_COST_PER_MTOK` and `RIG_OUTPUT_COST_PER_MTOK`; otherwise config load fails naming the missing variable. Cost is `prompt_tokens * input_price + completion_tokens * output_price` over 1e6 from the response usage; the limit is checked before each query and ends the run with `LimitsExceeded` as soon as accumulated cost reaches it. Step limit ends `LimitsExceeded`; wall-time limit ends `TimeExceeded`.
- Stores: ledger `<project>/.rig/ledger.jsonl` (`RIG_LEDGER` overrides), schema `1` per record, exclusive `flock` around read-validate-append so concurrent marks serialize and never validate against a stale tail, append-only for the project's life (deletion path: remove the file after task closure if the owner chooses). Trajectories `<project>/.rig/runs/<utc>-<run-id>/trajectory.json` with `trajectory_format: "rig-1.0"` and offloaded outputs under `<run>/outputs/`; the run directory is gitignored and pruned automatically at run start, keeping the newest 20 (`RIG_KEEP_RUNS` overrides). Observations `<project>/observations/`, TOML header with `version = 1`, local entries under `observations/local/` never tracked; due threshold is 10 open entries or oldest 14 days; `resolve --archive` moves a tracked observation to `observations/archive/` and a local one to `observations/local/archive/`; target names validate before any path join: skill, agent, playbook, and contract match `^[a-z0-9][a-z0-9-]*$`, tool matches `^[a-z0-9][a-z0-9_]*$` and resolves `src/<name>.rs`. Task records in `backlog/`: Backlog CLI owns the files; `workflow` only reads them under the documented markdown contract (frontmatter `id:` and the `## Implementation Plan` section with `### Graph` and `Done when:`) and never writes them. Harness assets in `harness/` (`RIG_HOME` overrides the compiled default at `<repo>/harness`); every asset file starts with front matter carrying `version: 1`, and contract, role, and template loaders reject a missing version.
- Dependencies, pinned by `Cargo.lock`: clap 4.6 for the CLI, serde 1 and serde_json 1 for JSON, ureq 3.6 with rustls (certificate verification on, `json` feature) for the synchronous OpenAI-compatible chat call, time 0.3.55 with `formatting` and `parsing` for UTC timestamps and dates (chrono was rejected after OSV reported RUSTSEC-2026-0543, unmaintained), toml 1.2 for observation front matter, libc 0.2 for process-group kill and `flock`. Rejected: shelling out to the Python mini-swe-agent stack (adds a Python runtime and breaks the native goal), an async HTTP stack (the loop is synchronous; no measured concurrency need), a host-global XDG ledger (hides audit trails from the project), more than one owner for the same limits (one `Limits` owner).
- Workflow marks for this task use the agent-state host ledger (`python3 -I "$AGENT_STATE_DIR/tools/riglog.py"`), while the new harness's own ledger lives in the project as above. Recorded user decisions: pin `rust-toolchain.toml` to `1.101.0`; keep README, `AGENTS.md`, `docs/knowledge.md`, and `harness/HARNESS.md` as short linking files (no duplicated facts); local shell privileges as in mini-swe-agent, recorded as a `backlog decision`; host riglog for TASK-1 marks.

### Product sketch

- User and job: the owner runs autonomous coding tasks on repositories in this machine. Today the rig is a pi configuration rendered into `~/.pi/agent`; the workaround is running tasks through pi.
- Smallest end-to-end outcome: `rig run` drives a model through bash steps in a project and saves the trajectory every step; `rig role <name>` runs a reviewer or implementer child and writes a JSON result file; `rig mark/next/graph/check-plan` and `rig ledger check` enforce the strict run graph; `rig observe` keeps the learning store; the harness assets supply the instructions.
- Non-goals: the out-of-scope list above.
- Success signal: `cargo test` passes; a fake-server run submits and saves its trajectory; the workflow commands drive a task from plan to commit; a smoke run on the configured endpoint exits Submitted. Observed in test output and the trajectory `exit_status`.
- Failure path: a named error on stderr and a non-zero exit, with an exit message saved in the trajectory; a rejected mark exits 2 without appending and prints the allowed next phase; model, HTTP, and format failures have the outcomes in the table below.

### Architecture sketch

| Component | Owner files | Public surface | Must not cross |
| --- | --- | --- | --- |
| Foundation types | `src/message.rs`, `src/error.rs`, `src/render.rs` | `Message`, `Action`, `EnvOutput`, `Usage`, `RigError`, `render` | no I/O policy |
| Config and assets | `src/config.rs`, `src/harness.rs` | `Config::load`, `Limits`, `Overrides`, `resolve_home`, `contract`, `task_template`, `load_role`, `parse_front_matter` | config and harness never import model, agent, env, roles, or cli |
| Control core | `src/agent.rs` | `Agent::run`, `AgentConfig`, `RunOutcome`, `TrajectoryWriter`, `Agent::serialize` | no HTTP or process code; calls traits; may import model, env, config::Limits, message, render |
| Model adapter | `src/model.rs` | `Model` trait, `OpenAiModel`, `ModelConfig`, `QueryResult`, `parse_actions`, `format_observation_messages`, `redact_secret`, `FORMAT_ERROR_TEMPLATE` | imports config::Limits, error, message, render only; no trajectory or CLI code |
| Environment | `src/env.rs` | `Environment` trait, `LocalEnvironment`, `EnvConfig`, `ExecOutcome`, `child_env` with its own scrub-list constant (`RIG_API_KEY`, `RIG_API_KEY_FILE`) | imports config::Limits, error, message only; no model or workflow code |
| Roles and CLI | `src/roles.rs`, `src/cli.rs`, `src/main.rs` | `run_main`, `run_role`, `RoleReport`, `RunOutcome` wiring; clap `Cli`, dispatch | roles owns all wiring (Config, ModelConfig, EnvConfig, AgentConfig, TrajectoryWriter, OpenAiModel, LocalEnvironment, Agent); cli only calls roles, config, workflow, observe, harness, and is the only place that prints or exits |
| Workflow | `src/workflow.rs` | ledger read/append/check, mark validation, `next_state`, `check_plan`, `graph` | no model, env, or CLI code |
| Observations | `src/observe.rs` | store new/list/brief/check/resolve, validate | no workflow or model code |
| Harness assets | `harness/` | contract, playbook, role, skill, template markdown | no compiled behavior |
| Documentation | `docs/`, `README.md`, `AGENTS.md`, `CHANGELOG.md` | harness-engineering, design, knowledge, orientation, change log | no runtime behavior |

Dependency direction (acyclic): `main` -> `cli`; `cli` -> `roles`, `config`, `workflow`, `observe`, `harness`, `error`; `roles` -> `agent`, `model`, `env`, `config`, `harness`, `render`, `error`, `message`; `agent` -> `model`, `env`, `config::Limits`, `message`, `render`, `error`; `model` and `env` -> `config::Limits`, `message`, `error` (model also `render`); `config` -> `harness`, `error`; `harness` -> `render`, `error`; `render` -> `error`; `workflow` and `observe` -> `error` only, plus std subprocess for the observation git check (observe also `harness`? no: observe reads contract.md headings through the `home` path it is given). No module imports `cli`, and `config` or `harness` never import model, agent, env, roles, or cli; `Limits` lives in `config.rs` and flows one way into model, env, agent, and roles. The `Model` and `Environment` traits are justified by two test doubles (`ScriptedModel`, `RecordingEnv`) in `tests/agent_loop.rs` plus the production `OpenAiModel` and `LocalEnvironment`.

Data flow: `roles::run_main`/`run_role` call `Config::load` for `Limits`, model, API base, and key, then construct `ModelConfig`, `EnvConfig::for_cwd(cwd, &config.limits)`, `TrajectoryWriter` in the run directory named from the clock, `AgentConfig`, `OpenAiModel`, `LocalEnvironment`, and `Agent`; task text renders the system (contract plus role body) and user (task template) messages; `Model::query` returns an assistant message with `actions` (parsed bash commands); `Environment::execute` runs each action; observation tool messages join the message list; every step (clean, limit, format error, or terminal error) atomically writes the trajectory through `TrajectoryWriter` (temp file plus rename); an exit message ends the loop and `Agent::run` returns `RunOutcome`. Boundaries: side effects live at the boundaries — HTTP and timestamps in model, processes in env, files in `TrajectoryWriter`, task reading in workflow, printing in CLI — while `agent` only orchestrates traits. Stored facts: ledger owned by workflow, observations owned by observe, trajectories and offloaded output owned by the run's `TrajectoryWriter`, task records owned by Backlog (read-only contract in workflow), instruction assets owned by `harness/`.

Failure table (model and HTTP):

| Condition | Behavior | Exit status |
| --- | --- | --- |
| 400, 401, 403, 404, 422 | no retry; fatal error naming status and message (no key or header echoed) | `ModelError` |
| 429, 5xx, connection error, request timeout | retry up to 3 times, exponential backoff 1 s, 2 s, 4 s plus 0-250 ms jitter, capped at 30 s; honor `Retry-After` capped at 30 s; after exhaustion fatal | `ModelError` |
| Malformed JSON, empty choices, wrong types, empty content with no tool calls | treated as format error (message appended), counted toward the consecutive cap | `RepeatedFormatError` after 3 |
| Unknown tool, bad JSON arguments, missing `command` | format error message appended, never executed, counted toward the cap | `RepeatedFormatError` after 3 |
| Model refusal text with no tool call | format error message appended | `RepeatedFormatError` after 3 |
| Response body above 4 MiB (`RIG_MAX_RESPONSE_BYTES`) | read capped, no retry, fatal | `ModelError` |

Call sites, as they will read:

```rust
// src/roles.rs
let config = Config::load(&overrides, &cwd)?;
let model_config = ModelConfig { model: config.model.clone(), api_base: config.api_base.clone(), api_key: config.api_key.clone(), limits: config.limits.clone() };
let env = LocalEnvironment::new(EnvConfig::for_cwd(&cwd, &config.limits));
let writer = TrajectoryWriter::new(run_dir.join("trajectory.json"));
let agent_config = AgentConfig { system_text, instance_template, limits: config.limits.clone(), max_consecutive_format_errors: 3, trajectory: Some(writer) };
let mut agent = Agent::new(OpenAiModel::new(model_config)?, env, agent_config);
let outcome = agent.run(&task, &vars)?;
// src/cli.rs
let next = workflow::next_state(&marks, "TASK-1");
```

### Security sketch

- Trust boundaries: model output crosses into the shell only after the `bash` tool arguments parse as JSON with a string `command`; malformed, unknown, or missing-command tool calls raise a format-error message and never execute. CLI arguments are validated by clap; task ids match `TASK-N`; role names match `^[a-z0-9][a-z0-9-]*$` before any path join (traversal rejected and tested); observation targets follow the target rules. `harness/` files are local trusted config; repository content read by the model is untrusted data.
- Protected assets: `RIG_API_KEY` or `RIG_API_KEY_FILE` is read once at process start into the model config, never reread during retries, so rotation takes effect on the next `rig run` or `rig role`; it is redacted as `<redacted>` in trajectory config and errors, never printed, and the auth header is never logged. Observation bodies and trajectory conversation data stay unencrypted at rest on this single-owner local host (recorded as a `backlog decision`); local observation retention ends by removing the file or resolving it with `--archive`, and trajectory retention is the newest-20 run-directory prune plus deleting `.rig/runs/`; `.rig/ledger.jsonl` is removed after task closure only by the owner. `LocalEnvironment` scrubs `RIG_API_KEY` and `RIG_API_KEY_FILE` from the child environment before spawning `sh -c`, and observation formatting and offloaded output replace any occurrence of the key value with `<redacted>`; a negative test runs `env` and a key-file read and asserts neither the tool output, the offloaded files, nor the trajectory contains the key. `observations/local/` stays out of git and `rig observe check` reports tracked local entries using `git -C <project> ls-files -z`.
- Sinks: `sh -c` is the intended agent privilege in the project cwd; every command has a timeout clamped to the remaining wall time (minimum 1 s) and kills its process group on expiry; child output is read with a 1 MiB cap (rest drained, marked truncated) and offload files hold at most 1 MiB; the observation keeps 10,000 bytes on UTF-8 character boundaries with the full output path included; model output becomes a shell command only through the parsed `command` field; JSON is written with serde.
- Negative paths: missing model, API base, or key fails before any request and names the env var; cost limit without prices fails at config load naming both price variables; HTTP failures follow the table above; a malformed ledger line or unknown schema fails reads and `rig ledger check`, and `rig mark` refuses; an invalid transition exits 2 without appending and names the allowed next phase; an unknown observation target or unknown header `version` fails validation naming the path or version; a missing harness file errors naming the path; role traversal fails before any file open.
- New dependencies (one named reason each): clap for CLI parsing; serde and serde_json for wire, ledger, and trajectory JSON; ureq with rustls for one HTTPS JSON client with certificate verification on; time for UTC timestamps and dates; toml for observation front matter; libc for process-group kill and `flock`. Versions pinned in `Cargo.lock`; OSV query results per crate are already collected (clap, serde, serde_json, ureq, toml, libc, time 0.3.55: zero advisories; chrono rejected for RUSTSEC-2026-0543) and recorded in task notes; build scripts are reviewed before the first build.
- Trust note: model commands hold the owner's shell privileges in the project cwd; this is recorded as a `backlog decision` with the constraint, the trust boundary, and the cost.

### Performance sketch

- Workload: `rig run` on a project with a scripted fake server (tests) and a short real task (smoke); input shape is one task, linear message list up to `step_limit` 100, observation up to 10,000 bytes in context.
- Baseline: no speed claim and no baseline number; the loop is new code with no prior version to compare.
- Budget: `step_limit` 100 (override), wall-time 3600 s default, command timeout 120 s clamped to remaining wall time, model request timeout 120 s clamped to remaining wall time, `max_output_tokens` 4096, model response body cap 4 MiB, retries 3, command output read cap 1 MiB, offload file cap 1 MiB, observation 10,000 bytes kept, run directories kept newest 20.
- Hot path: the model HTTP call dominates wall time; observation capture and truncation are bounded service work. No measured profile share is claimed.
- Order: bounds first (timeouts, caps, truncation on UTF-8 boundaries), then simple linear scans; no cache, pool, or queue is introduced.
- Scale: at 10x steps the context grows linearly with 10,000 bytes per observation; context window overflow surfaces as a fatal `ModelError` from the provider, with context compaction out of scope for v1 and recorded as a gap in `harness/HARNESS.md`.
- Evidence: `tests/agent_loop.rs` (step, time, cost limits with the trajectory read back; truncation with a multi-byte character; format error cap), `tests/model_http.rs` (oversized response body), `tests/workflow.rs` (concurrent marks serialize under flock with no lost update), and `tests/env.rs` (command timeout kills the process group; output cap; secret scrubbing); no benchmark number is claimed.

### Docs sketch

- `docs/harness-engineering.md`: harness engineering foundations from HARNESS-DB's nine layers and 38 design dimensions, LangChain's anatomy (agent = model + harness; prompts, tools/skills, infrastructure, orchestration, middleware; six primitives), Anthropic's long-running harness patterns (initializer and coding agent, feature list, `init.sh`, progress handoff, self-verification), the CAR control-agency-runtime split, and the rig decision table, with Mermaid diagrams.
- `docs/design.md`: formal design of rig v1: component map, module ownership and dependency direction, data flow, run loop state machine, workflow run-graph state machine, ledger and observation record models with versions and retention, storage ownership, trust boundaries, failure table, port map from the agent-state rig, diagrams, and rejected options.
- `README.md`, `AGENTS.md`, `docs/knowledge.md`, `harness/HARNESS.md` are short link-first files; `CHANGELOG.md` has the Unreleased entry carrying TASK-1; `backlog decision` records cover the native Rust choice, the local-shell trust boundary, and the storage layout.

### Steps and units

1. F (orchestrator): create `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `.gitignore`, the foundation modules (`src/error.rs`, `src/message.rs`, `src/render.rs`, `src/config.rs`, `src/harness.rs`, `src/lib.rs`, `src/main.rs`), and `tests/support/mod.rs` (fake HTTP server, `ScriptedModel`, `RecordingEnv`). Check: `cargo build`.
2. Pre-dispatch preparation (orchestrator, before unit dispatch): create the compiling skeletons in the unit-owned files `src/agent.rs`, `src/model.rs`, `src/env.rs`, `src/workflow.rs`, `src/observe.rs`, `src/roles.rs`, `src/cli.rs` with the declared API returning explicit `Unimplemented` errors, so the crate compiles and every unit owns and replaces its own files; then step 4 invariants: write the failing invariant tests in the test files the Graph assigns (each unit owns its test file from dispatch and extends but never weakens it), plus the asset tests, and watch them fail for missing behavior. Check: `cargo test --no-run` compiles and the runs fail with `Unimplemented` or assertion failures.
3. A: implement `src/agent.rs` (loop, limits, format error cap, every-step trajectory save via `TrajectoryWriter`, serialization redaction) and `src/model.rs` (OpenAI-compatible request with the bash tool, ureq timeouts clamped, retry table, action parsing, observation formatting with UTF-8-safe truncation and secret redaction), make `tests/agent_loop.rs` and `tests/model_http.rs` pass. Check: `cargo test --test agent_loop --test model_http`.
4. B: implement `src/env.rs` (`sh -c`, cwd/env, secret-env scrub, timeout clamped to remaining wall time with process-group kill, 1 MiB output cap, submit marker), make `tests/env.rs` pass. Check: `cargo test --test env`.
5. C: implement `src/workflow.rs` (locked ledger, schema 1 validation, run-graph validation, next, graph, plan-graph lint, ledger check), make `tests/workflow.rs` pass. Check: `cargo test --test workflow`.
6. D: implement `src/observe.rs` (observation store with versioned TOML header, target map: skill to `harness/skills/<name>/SKILL.md`, agent to `harness/agents/<name>.md`, playbook to `harness/playbooks/<name>.md`, contract to a heading slug in `harness/contract.md`, tool to `src/<name>.rs`; git tracked-local check via subprocess; new/list/brief/check/resolve), make `tests/observe.rs` pass. Check: `cargo test --test observe`.
7. E: implement `src/roles.rs` (role front matter version/max_turns/model, contract plus body composition, JSON result file always at `<run-dir>/result.json` with `{role, exit_status, submission, steps, cost_usd, trajectory}` and an extra copy at `--out <path>` when given, name validation) and `src/cli.rs` (clap dispatch for `run`, `role`, `mark`, `next`, `graph`, `check-plan`, `ledger check`, `observe`, `info`), make `tests/cli.rs` pass. Check: `cargo test --test cli`.
8. G: write `docs/harness-engineering.md`, `docs/design.md`, `docs/knowledge.md`, `README.md`, `AGENTS.md`, `CHANGELOG.md`; create the three `backlog decision` records with the Backlog CLI. Check: `cargo test`.
9. H: write `harness/contract.md`, `harness/HARNESS.md`, `harness/templates/task.md` with `version: 1` front matter, and `tests/assets_contract.rs`, including a missing-version rejection test naming the path for contract and template. Check: `cargo test --test assets_contract`.
10. I: port the 18 playbooks into `harness/playbooks/` with `version: 1` front matter, `{{RIG_HOME}}` tokens, `rig role` in place of the pi Agent tool, `rig mark/next` in place of riglog, no pi-only tool names, and `tests/assets_playbooks.rs`. Check: `cargo test --test assets_playbooks`.
11. J: port the 7 role definitions into `harness/agents/` and the 5 skills (agentic-system-design, instruction-craft, project-knowledge, grilling, verify-app) into `harness/skills/` with the same token and tool adaptation, and `tests/assets_roles.rs` including a missing-version rejection test naming the path for roles. Check: `cargo test --test assets_roles`.
12. Verify: run `cargo test`, `cargo build --release`, OSV dependency check, `rig check-plan TASK-1`, and the real smoke run when a key is available; report each Done when clause against the output.
13. Handoff and commit: append evidence and phase chain to the task, check the acceptance criteria, write the final summary, mark TASK-1 Done, and make one local commit `TASK-1 feat: build the native Rust rig harness`.

Done when: `cargo test` passes, `cargo build --release` succeeds, `rig check-plan TASK-1` exits 0, and a smoke `rig run` on the configured endpoint saves a trajectory with `exit_status: Submitted` (reported UNVERIFIED with the missing prerequisite named when no key is available).

### Graph

```rig-graph
F | files=Cargo.toml,Cargo.lock,rust-toolchain.toml,.gitignore,src/lib.rs,src/main.rs,src/error.rs,src/message.rs,src/render.rs,src/config.rs,src/harness.rs,tests/support/mod.rs | waits=none | check=cargo build | isolation=shared | turns=50
A | files=src/agent.rs,src/model.rs,tests/agent_loop.rs,tests/model_http.rs | waits=F | check=cargo test --test agent_loop --test model_http | isolation=shared | turns=50
B | files=src/env.rs,tests/env.rs | waits=F | check=cargo test --test env | isolation=shared | turns=50
C | files=src/workflow.rs,tests/workflow.rs | waits=F | check=cargo test --test workflow | isolation=shared | turns=50
D | files=src/observe.rs,tests/observe.rs | waits=F | check=cargo test --test observe | isolation=shared | turns=50
E | files=src/roles.rs,src/cli.rs,tests/cli.rs | waits=A,B,C,D | check=cargo test --test cli | isolation=shared | turns=50
G | files=docs/harness-engineering.md,docs/design.md,docs/knowledge.md,README.md,AGENTS.md,CHANGELOG.md | waits=E | check=cargo test | isolation=shared | turns=50
H | files=harness/contract.md,harness/HARNESS.md,harness/templates/task.md,tests/assets_contract.rs | waits=E | check=cargo test --test assets_contract | isolation=shared | turns=40
I | files=harness/playbooks/,tests/assets_playbooks.rs | waits=E | check=cargo test --test assets_playbooks | isolation=shared | turns=40
J | files=harness/agents/,harness/skills/,tests/assets_roles.rs | waits=E | check=cargo test --test assets_roles | isolation=shared | turns=40
```

Fan-out: F first; A, B, C, D after F in one message; E after A, B, C, D; G, H, I, J after E in one message.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Skeleton built: cargo build passes with foundation modules and Unimplemented stubs in unit-owned files. Failing invariant tests written and confirmed failing: tests/agent_loop.rs (6), tests/model_http.rs (7), tests/env.rs (7), tests/workflow.rs (9), tests/observe.rs (5), tests/cli.rs (6); tests/support/mod.rs holds FakeServer, ScriptedModel, RecordingEnv, OpenAI reply builders, fixture_harness, and write_task. Conventions fixed for units: observation tool messages are a JSON string with command, returncode, output, exception_info, timestamp, plus elided_chars when truncated and offloaded_path when offloaded; model response body capped by Limits::max_response_bytes; retry base delay Limits::retry_base_ms (RIG_RETRY_BASE_MS); workflow::mark_at takes an explicit ledger path; role result is <run-dir>/result.json plus a copy at --out; check_plan takes task text; graph_payload has task, nodes, edges, mermaid; CLI commands: run, role, mark, next, graph, check-plan, ledger check, observe, info; exit 2 for rejected workflow marks, 1 for other errors. Wave 1 implementers A-D dispatched in one message after this mark.

### Verification evidence (pre-review)
- `cargo test`: 65 tests pass across lib unit test, agent_loop (8), model_http (10), env (9), workflow (11), observe (8), cli tests, assets_contract (3), assets_playbooks (3), assets_roles (3); zero failures.
- `cargo build --release`: succeeds, zero warnings.
- OSV querybatch on pinned versions: clap 4.6.10, serde 1.0.230, serde_json 1.0.157, ureq 3.6.0, rustls 0.23.49, time 0.3.55, toml 1.2.3, libc 0.2.192 all report zero advisories; chrono rejected for RUSTSEC-2026-0543 and not in the lockfile.
- `rig --cwd . check-plan TASK-1`: exits 0 (plan gate passes).
- Real smoke run on 2026-12-24 against https://api.commandcode.ai/provider/v1 with model deepseek/deepseek-v4.1-flash, cwd /tmp/rig-smoke-project: exit 0, exit_status Submitted, steps 4, hello.txt created (3 bytes), trajectory .rig/runs/20261224T164659Z-task-smoke-1223588/trajectory.json with trajectory_format rig-1.0, 11 messages, model_calls 4, and no occurrence of the API key in the trajectory text; cost_usd 0.0 because no price variables were set.
- Assets present: 18 playbooks, 7 role agents, 5 skills; harness/contract.md, harness/HARNESS.md, harness/templates/task.md.
- Backlog decisions created: decision-1 (native Rust), decision-2 (local-shell trust), decision-3 (storage/versioning/retention), decision-4 (at-rest data and key rotation).
- Note: RIG_RETRY_BASE_MS (default 1000 ms) was added to Limits as a test-speed limit; retry backoff stays exponential with jitter and 30 s cap in production.

### Review and final verification (post-fix)
- Review round 1: 8 reviewers (spec/taste core runtime, spec/taste workflow+observe, spec/taste assets+docs, docs-reviewer, test-reviewer): all 8 returned changes needed. Marked review fail and re-dispatched.
- Fix units: U1 config/message/env, U2 agent/model/roles/cli, U3 workflow, U4 observe, U5 assets/docs/decisions. Fixes landed: --time-limit and --api-key-file override env; Config::ledger_path removed; env timeout kept armed for pipe readers and process-group kill; EnvConfig.secret wired by roles; Message::try_actions surfaced as redacted ModelError; submission redacted; recursive trajectory JSON string redaction with <redacted>; Retry-After honored on 429 and 5xx; model errors redacted; real-usage cost formula and cost-limit tests; production OpenAI model redaction test; role model/max_turns/--model/--max-turns/--output/--api-key-file tests; workflow shape validation before ledger touch, timestamp-sorted marks, derived phase table, full AC5 test matrix (stop rules, ledger field matrix, unit fields, isolated Fan-out order, one-unit exemption, barrier concurrency, graph nodes/edges, timestamp order); observe ListOutcome per-file errors, Brief.error semantics, 60s git timeout with concurrent pipe draining, contract read-error propagation, due-threshold boundary tests; support helpers split under tests/support/ with no allow(dead_code); contract restored code-quality/error/dependency rules and deduped; instruction-craft pi mechanics removed; uiux/ui HIG references qualified unavailable; loop trail moved to .rig/loops/ with .gitignore/docs/HARNESS owners; playbook cleanup; decisions decision-1..4 bodies filled; docs deduped/ASCII/false diagram edges removed; asset tests extended.
- Review round 2 (verification, budget cap): 6 reviewers: spec-core clean, docs clean, assets clean (one minor uiux wording, fixed), tests clean (minor cost-accumulation note), spec-workflow/observe and taste both found one must-fix: observe run_git polled child without draining pipes (large git output stalls 60s); fixed with concurrent reader threads joined after wait/kill, added large_tracked_listing_does_not_stall_the_git_check test; also fixed due-test UTC-midnight boundary guard, docs support paths/git wording/resolve <slug>.md form, design Limits duplicate prose, uiux-reviewer/ui.md HIG leftovers. Third verdict round not run (review budget cap); fixes verified by full suite and rerun.
- Final checks: cargo test 110 passed, 0 failed (lib 1; agent_loop 12; assets_contract 4; assets_playbooks 4; assets_roles 6; cli 14; config 8; env 12; model_http 15; observe 15; workflow 19; bin/doctest 0); cargo build and cargo build --release zero warnings; cargo test --no-run zero warnings; rig --cwd . check-plan TASK-1 exits 0; OSV querybatch on pinned direct deps clean (chrono rejected); zero occurrences of forbidden asset tokens in harness/; zero non-ASCII in new docs/README/AGENTS/CHANGELOG/decisions; decisions decision-1..4 accepted with filled Context/Decision/Consequences; CHANGELOG [Unreleased] carries TASK-1.
- Final smoke (release binary, 2026-12-24): commandcode endpoint https://api.commandcode.ai/provider/v1, model deepseek/deepseek-v4.1-flash, RIG_INPUT_COST_PER_MTOK=2, RIG_OUTPUT_COST_PER_MTOK=8, RIG_COST_LIMIT=1, RIG_MAX_STEPS=10: exit 0, exit_status Submitted, steps 5, cost_usd 0.116944, hello.txt created containing hi, trajectory_format rig-1.0 with 12 messages, model config api_key <redacted>, zero occurrences of the API key in trajectory.json. Also earlier 6-step run ended LimitsExceeded with cost_usd 0.133902 and no leak. Model substitutions: none.

### Phases chain
plan -> plan-review (round 1 fail, round 2 ok) -> proceed -> invariants -> dispatch -> review (round 1 fail) -> dispatch (fix round) -> review (round 2 ok at 2-round cap after applying final must-fix) -> verify -> handoff -> commit.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Built rig v1 as a native Rust agent harness in /home/thelong/Projects/rig: CLI, OpenAI-compatible model client, local shell environment with process-group timeout and key scrubbing/redaction, linear agent loop with per-step atomic trajectories and recursive <redacted> redaction, seven role runners, file-locked workflow ledger with full plan lint, versioned observation store, and the full ported harness asset home (contract, HARNESS, templates, 18 playbooks, 7 roles, 5 skills). Verified by 110 passing tests, zero-warning debug/release builds, OSV-clean pinned dependencies, a passing TASK-1 plan check, and a live smoke run against the commandcode endpoint that submitted a task (steps 5, cost 0.116944, rig-1.0 trajectory, no API key leak). Decisions decision-1 through decision-4 record the native Rust choice, local-shell trust boundary, storage/versioning layout, and at-rest data/retention and key rotation. One local commit: TASK-1 feat: build the native Rust rig harness.
<!-- SECTION:FINAL_SUMMARY:END -->
