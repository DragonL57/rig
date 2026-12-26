# Harness engineering

A harness is the software around a language model that turns model output into work. HARNESS-DB defines the harness as "the software between a language model and a task environment that assembles the model's input, runs the actions it chooses, and decides whether to continue" ([HARNESS-DB](https://github.com/harness-db/harness-db)). LangChain states the same idea as `Agent = Model + Harness` and adds "If you're not the model, you're the harness" ([LangChain](https://www.langchain.com/blog/the-anatomy-of-an-agent-harness), March 2026).

This document records the external sources rig is designed against, maps rig's modules to their layer names, and lists the accepted and rejected harness decisions. The source code and current behavior live in [design.md](design.md).

## Sources and scope

The claims in this file come from these sources. Claims about rig come from the rig source tree and link to [design.md](design.md).

- HARNESS-DB, version 1.0.0, https://github.com/harness-db/harness-db (dataset CC BY 4.0, code MIT).
- Vivek Trivedy, LangChain, "The Anatomy of an Agent Harness", March 2026, https://www.langchain.com/blog/the-anatomy-of-an-agent-harness.
- Justin Young, Anthropic, "Effective harnesses for long-running agents", November 2025, https://www.anthropic.com/engineering/effective-harnesses-for-long-running-agents.
- Awesome Harness Engineering, Foundations section, https://github.com/awesome-harness-engineering, for the CAR split citation: "Harness Engineering for Language Agents: The Harness Layer as Control, Agency, and Runtime", https://www.preprints.org/manuscript/202603.1756.

## How HARNESS-DB frames the field

HARNESS-DB codes 1,256 LLM agent harnesses from 2022 to 2026 on 38 design dimensions across nine layers, 47,728 cells in total. Each cell holds either a value with a verbatim quote and a reopenable file:line@commit locator or an explicit `not_reported` value. 48.9% of cells are documented silence. Field-weighted, 81.6% of sandbox and environment cells are not reported, against 24.9% for the control loop (HARNESS-DB, https://github.com/harness-db/harness-db).

The nine layers as HARNESS-DB names them, with their dimensions and field-weighted not-reported share from the dataset README:

| Layer | What it covers | Dimensions | Not reported |
|---|---|---:|---:|
| A. Context assembly | What the model sees each turn: system prompt, repository or environment context, compaction, observation format | 4 | 40.2% |
| B. Tool interface | How actions are expressed: call format, tool count, edit primitive, schema source, protocols (MCP, A2A) | 5 | 71.4% |
| C. Control loop | Loop primitives (ReAct, plan-execute, tree search), planning, multi-agent topology, delegation, human in the loop | 5 | 24.9% |
| D. Memory and state | Short-term state, long-term memory, persistence and resume | 3 | 63.3% |
| E. Verification and repair | Self-verification, retry policy, rollback | 3 | 60.9% |
| F. Budget and termination | Termination conditions, cost controls, timeouts | 3 | 65.1% |
| G. Sandbox and environment | Execution isolation, filesystem access, network policy, permission model | 4 | 81.6% |
| H. Observability and governance | Tracing, replayability, evaluation hooks, guardrails | 4 | 72.8% |
| M. Meta | Target domain, open source, model-agnostic, primary artifact, first release, pinned version, stars | 7 | 34.6% |

Rig maps to these layers as follows. The mapping is our application of the taxonomy. HARNESS-DB has no coded entry for rig, so the mapping carries no HARNESS-DB evidence cells.

- A. Context assembly: `harness::contract` and role front matter build the system prompt; `harness::task_template` plus render variables build the user prompt; `compact::project_messages` builds the compacted history; `model::format_observation_messages` builds each observation message (`src/harness.rs`, `src/compact.rs`, `src/model.rs`).
- B. Tool interface: `bash` plus the subagent tools `Agent`, `get_subagent_result`, and `steer_subagent`, all driven by one `ToolSpec` table and a `ToolSet`; OpenAI-compatible tool calls are parsed in `model::parse_actions` (`src/model.rs`).
- C. Control loop: linear message list and single-threaded loop in `src/agent.rs`; in-process subagent manager with a fixed worker pool in `src/subagent.rs`; run-graph enforcement in `src/workflow.rs`.
- D. Memory and state: trajectory JSON with every message and compaction records, subagent trajectories and results, ledger, observation store, task files, and harness assets (`src/agent.rs`, `src/subagent.rs`, `src/workflow.rs`, `src/observe.rs`).
- E. Verification and repair: plan `Done when:` gate in `workflow::check_plan`, workflow `review` and `verify` phases, format-error retry, model HTTP retry policy, compaction failure path, no rollback mechanism.
- F. Budget and termination: `Limits` in `src/config.rs` plus step, wall-time, cost, format-error, subagent depth, and subagent worker caps in `src/agent.rs` and `src/subagent.rs`.
- G. Sandbox and environment: `LocalEnvironment` runs `/bin/sh -c` in the project cwd with the owner's shell privileges, output caps, and process-group kill on timeout (`src/env.rs`). Subagents share the parent working directory and shared checkout. No sandbox or network policy exists.
- H. Observability and governance: `TrajectoryWriter` writes `trajectory.json` (`rig-1.2`) every step and offloads large output under `outputs/`; subagent files live under `subagents/<agent-id>/`; ledger marks, observations, and `rig` CLI validation cover governance (`src/agent.rs`, `src/subagent.rs`, `src/workflow.rs`, `src/observe.rs`).
- M. Meta: `Cargo.toml` and `Cargo.lock` pin dependencies; `rust-toolchain.toml` pins Rust 1.101.0; the crate is unpublished (`publish = false`) and MIT licensed.

## LangChain: anatomy of an agent harness

LangChain defines the harness as every piece of code, configuration, and execution logic that is not the model itself. A raw model becomes an agent when the harness gives it state, tool execution, feedback loops, and enforceable constraints (LangChain, https://www.langchain.com/blog/the-anatomy-of-an-agent-harness, March 2026).

The article lists five harness components:

| Component | Source wording and summary | Rig v1 |
|---|---|---|
| System prompts | Starting instructions injected at agent start | `harness/contract.md` plus role body in `src/roles.rs`; task template in `src/agent.rs` |
| Tools, skills, MCPs and descriptions | Callable tools and their descriptions; skills with progressive disclosure | `bash` plus `Agent`, `get_subagent_result`, and `steer_subagent` from one `ToolSpec` table in `src/model.rs`; skills under `harness/skills/`; MCP out of scope |
| Bundled infrastructure | Filesystem, sandbox, browser | Project filesystem via `/bin/sh -c` in `src/env.rs`; no sandbox or browser |
| Orchestration logic | Subagent spawning, handoffs, model routing | Native in-process `SubagentManager` in `src/subagent.rs` with foreground and background children; `rig role <name>` in `src/roles.rs`; workflow ledger in `src/workflow.rs`; no automatic model routing |
| Hooks and middleware | Deterministic steps such as compaction, continuation, lint checks | Automatic compaction in `src/compact.rs` and `src/agent.rs`; format-error feedback, HTTP retry, and output offloading in `src/model.rs` and `src/agent.rs`; continuation is out of scope |

The article then derives six primitives from work a model cannot do out of the box:

1. **Filesystems for durable storage and context management.** The filesystem is the most foundational harness primitive: it gives the agent a workspace, lets work be offloaded from context, and gives multiple agents and humans a shared surface; git adds versioning (LangChain, https://www.langchain.com/blog/the-anatomy-of-an-agent-harness). Rig uses the project filesystem, offloads tool output over 10,000 bytes to `outputs/`, and writes trajectory JSON to `.rig/runs/`. Git operations remain plain commands the model runs; rig makes no commits.
2. **Bash and code as a general-purpose tool.** The ReAct pattern reasons, acts through a tool call, observes the result, and repeats; bash lets the model solve problems by writing and executing code (LangChain, same URL). Rig implements this with one `bash` tool, one command string per call, and a linear message list.
3. **Sandboxes and tools to execute and verify work.** Sandboxes isolate agent-generated code and let a harness create environments on demand across many tasks; default tooling such as test runners, logs, screenshots, and browsers enables self-verification loops (LangChain, same URL). Rig runs commands on the host without sandbox isolation and has no browser tool; verification relies on project commands and the workflow gates.
4. **Memory and search for continual learning.** Harnesses inject a memory file such as `AGENTS.md` into context on start, and web search or MCP tools supply knowledge past the model cutoff (LangChain, same URL). Rig injects `harness/contract.md` and the role body on start and persists observations, ledger marks, and task files; web search and MCP tools are out of scope.
5. **Battling context rot.** Compaction summarizes a near-full window, tool-call offloading moves large outputs to the filesystem while keeping head and tail in context, and skills use progressive disclosure to avoid loading every tool description at start (LangChain, same URL). Rig offloads large output to `outputs/` and keeps 10,000 bytes in the observation message, and compacts automatically when the estimated context exceeds the window minus the reserve (`src/compact.rs`, `src/agent.rs`); progressive skill loading is out of scope.
6. **Long-horizon autonomous execution.** Durable state, planning, observation, and verification compound across context windows; Ralph loops intercept an exit and reinject the prompt in a clean context window (LangChain, same URL). Rig persists state to disk across runs and has no loop-continuation hook.

## Anthropic: effective harnesses for long-running agents

Anthropic describes the long-running problem: an agent works in discrete sessions, and each new session starts with no memory of the previous one. Its two-part solution is an initializer agent that sets up the environment on the first run and a coding agent that makes incremental progress each session while leaving clear artifacts for the next session (Anthropic, https://www.anthropic.com/engineering/effective-harnesses-for-long-running-agents, November 2025).

| Pattern | What the source states | Rig v1 coverage |
|---|---|---|
| Initializer agent and coding agent | Two prompts over the same harness: the first session sets up the environment; later sessions make incremental progress and leave structured updates (Anthropic, URL above) | Partial. `rig role <name>` loads `harness/agents/<name>.md` and runs a fresh context with contract plus role body (`src/roles.rs`). Roles such as implementer and reviewers cover some of the split; no dedicated initializer role or two-phase session handoff exists in v1. |
| JSON feature list with `passes` | The initializer writes a JSON list of end-to-end features, each with `category`, `description`, `steps`, and `passes: false`; coding agents may edit only `passes`, and JSON reduces accidental rewrites compared with Markdown (Anthropic, URL above) | Deferred. Rig tracks work in Backlog task files (`backlog/tasks/`, Markdown, owned by the Backlog CLI) and a ledger. A feature list with `passes` fields is outside v1. |
| Progress file and descriptive git history | Coding agents write summaries to a progress file (`claude-progress.txt`) and commit with descriptive messages so the next session can read state and recover working code (Anthropic, URL above) | Partial. Rig handoff artifacts are the task file, `.rig/runs/<utc>-<run-id>/trajectory.json`, offloaded `outputs/`, `.rig/ledger.jsonl`, and `observations/`. Rig does not write commit messages or commits; the workflow `commit` phase is a mark. |
| `init.sh` | The initializer writes an `init.sh` script that starts the development server so each session can reproduce the run setup (Anthropic, URL above) | Deferred. Rig has no `init.sh` convention; the model runs project commands through bash, and the plan `Done when:` command is the checked gate. |
| Self-verification | Agents must test end to end and only mark a feature passing after verification; in the demo, browser automation through Puppeteer MCP caught bugs that code inspection missed (Anthropic, URL above) | Partial. Harness playbooks and roles instruct verification; `workflow::check_plan` requires a concrete `Done when:` command and workflow phases add `review` and `verify`. Browser verification is out of scope in v1. |
| Handoff across context windows | The progress file, git history, feature list, and structured updates let the next session get up to speed instead of guessing (Anthropic, URL above) | Covered by files and compaction. Each `rig run` or `rig role` starts a new context from contract, role body, task template, and brief; persisted task, trajectory, ledger, and observation files carry state across process windows, and automatic compaction keeps a single long run inside the window (`src/compact.rs`). |

## CAR split: control, agency, runtime

The Awesome Harness Engineering Foundations list cites "Harness Engineering for Language Agents: The Harness Layer as Control, Agency, and Runtime" (https://www.preprints.org/manuscript/202603.1756), which "treats the harness layer as a first-class research object, proposes the control-agency-runtime (CAR) decomposition, and introduces HarnessCard for structured reporting of harness design and evaluation" (https://github.com/awesome-harness-engineering). The list entry does not reproduce the paper's detailed definitions; that detail is UNVERIFIED from the list entry alone. The mapping below is our organizing frame applied to rig. Treating the split as control decisions, agency surface, and execution runtime gives this placement:

| CAR layer | What it decides or does | Rig modules and files |
|---|---|---|
| Control | What the model sees, when to query, what to run, when to stop, and which workflow move is legal | `src/config.rs` limits and credentials; `src/harness.rs` contract and roles; `src/render.rs` template variables; `src/message.rs` records; `src/agent.rs` loop; `src/compact.rs` compaction planning; `src/model.rs` request, retry, and action parsing; `src/workflow.rs` run graph; `src/roles.rs` wiring; `src/cli.rs` dispatch; `src/error.rs` error types and exit codes |
| Agency | The action surface the model can invoke and the actors that carry a task | The `bash` and subagent tool schemas and `parse_actions` in `src/model.rs`; `SubagentManager` in `src/subagent.rs`; role definitions in `harness/agents/` run by `src/roles.rs`; playbooks in `harness/playbooks/` and skills in `harness/skills/` |
| Runtime | Where commands execute and where state persists | `src/env.rs` (`LocalEnvironment`, `/bin/sh -c`, timeout kill, output cap); `TrajectoryWriter` in `src/agent.rs` (`.rig/runs/`, `outputs/`); subagent files under `subagents/<agent-id>/`; ledger writes in `src/workflow.rs` (`.rig/ledger.jsonl`); observation store in `src/observe.rs` (`observations/`); task files in `backlog/tasks/` owned by the Backlog CLI and read by `src/workflow.rs` |

```mermaid
flowchart LR
  subgraph Control["Control"]
    cli["cli.rs dispatch"]
    roles["roles.rs wiring"]
    cfg["config.rs limits and key"]
    assets["harness.rs and harness assets"]
    loop["agent.rs loop, limits, compaction"]
    api["model.rs HTTP call and action parser"]
    wf["workflow.rs run graph"]
  end
  subgraph Agency["Agency"]
    tool["bash and subagent tool schemas"]
    actors["role actors in harness/agents"]
    skills["skills and playbooks"]
  end
  subgraph Runtime["Runtime"]
    shell["env.rs LocalEnvironment /bin/sh -c"]
    subs["subagent.rs worker pool"]
    obs["observe.rs observation store"]
    files["ledger.jsonl, loops/, runs/, outputs/, observations/, backlog/tasks/"]
  end
  cli --> roles
  cli --> wf
  cli --> obs
  cli --> assets
  roles --> loop
  roles --> api
  roles --> shell
  roles --> cfg
  roles --> assets
  loop --> api
  loop --> shell
  loop --> subs
  loop --> cfg
  api --> cfg
  shell --> cfg
  cfg --> assets
```

Arrows are module dependencies from [design.md](design.md); the Agency and Runtime boxes name surfaces and stores without adding module edges.

## Harness decisions

The accepted decisions are recorded as Backlog decisions `decision-1` through `decision-9` under `backlog/decisions/`.

| Decision | Choice | Reason or source |
|---|---|---|
| Native harness | Native Rust CLI owns the loop, model adapter, bash environment, role runner, workflow ledger, observation store, and harness asset home | Rejected pi rendering and the Python mini-swe-agent runtime; `decision-1`; TASK-1 plan |
| Tool surface | `bash` plus native `Agent`, `get_subagent_result`, and `steer_subagent` from one `ToolSpec` table; linear message list, independent subprocess actions, exception-driven exit flow, trajectory saved every step | One general-purpose tool covers commands without building a tool per action (LangChain, https://www.langchain.com/blog/the-anatomy-of-an-agent-harness); native subagents add in-process delegation (`decision-6`) |
| Context compaction | Automatic threshold compaction in `src/compact.rs` with structured `compaction-1` summaries, raw messages kept in the trajectory, `rig-1.2` additive records | LangChain context-rot primitive (https://www.langchain.com/blog/the-anatomy-of-an-agent-harness); `decision-5`, `decision-9` |
| Model transport | Synchronous HTTP through ureq with rustls certificate verification; request and body read caps; bounded retries | The loop is synchronous and has no measured concurrency need; TASK-1 plan |
| Model request controls | `RIG_REASONING_EFFORT` body field, one `CommandCode-Session-Id` header per conversation rotated on `/clear`, cached token usage and optional cache-read pricing, lossy REPL stdin decoding | Provider prompt-cache affinity and token accounting; `decision-8`; TASK-4 plan |
| Reasoning history | Optional `Message.reasoning_content` is validated at response parsing, replayed on later requests, included in per-message compaction estimates, preserved in kept suffixes, and redacted in trajectories and inherited context | Additive `rig-1.2` message schema with old-message compatibility; `decision-9`; TASK-16 |
| Trust boundary | Model commands run with the owner's shell privileges in the project cwd | Local-shell trust recorded in `decision-2`; matches mini-swe-agent execution model cited by HARNESS-DB (`docs/faq.md@a83fcae` in the HARNESS-DB example cell, https://github.com/harness-db/harness-db) |
| Ledger | Per-project `.rig/ledger.jsonl` with `schema: 1`, exclusive `flock` around read-validate-append, `RIG_LEDGER` override | A host-global XDG ledger hides the audit trail from the project; `decision-3` |
| Versioned records | Ledger `schema: 1`, trajectory `trajectory_format: "rig-1.2"`, observation TOML `version = 1`, harness asset front matter `version: 1` | Loaders reject unknown or missing versions; `decision-3`, `decision-5`, `decision-9`; `src/harness.rs`, `src/observe.rs`, `src/workflow.rs` |
| Observation store | `observations/` with TOML header, `observations/local/` untracked, due threshold 10 open entries or 14 days, archive moves | `src/observe.rs`; TASK-1 plan |
| At-rest data | Conversation data, observations, and trajectories stay unencrypted on the single-owner local host; retention and deletion paths are documented | `decision-4`; TASK-1 plan |
| Rejected alternatives | pi rendering; Python mini-swe-agent shell-out; async HTTP stack; host-global XDG ledger; chrono for timestamps (`RUSTSEC-2026-0543` unmaintained, replaced by time 0.3.55); more than one owner for limits | TASK-1 plan; `docs/design.md` carries the detailed rejection reasons |

Out of scope for rig:

- Sandbox or container isolation and network policy.
- MCP tools and browser or web search tools.
- UI skills (`apple-design`, `browser-sessions`).
- Loop continuation hooks (Ralph-style reinjection).
- Scheduled subagents, workflow scripting, `@agent` mentions, cross-extension RPC, UI views, persistent subagent memory, and worktree or container isolation for subagents.
- The workspace manager; `tools/state.py` and `tools/workspace.py` are not ported, and worktrees use plain git.
- Remote git operations and tool-layer read-only enforcement for reviewer roles.
- Windows support.

Out-of-scope and deferred items are labeled as such: the Ralph continuation, sandbox isolation, MCP, web search, and progressive skill loading items are out of scope, and the Anthropic feature list with `passes`, `init.sh`, and browser verification are deferred. Context compaction and native subagents are implemented (`decision-5`, `decision-6`). Only the CAR paper's detailed definitions are UNVERIFIED from the Awesome Harness Engineering list entry alone; the CAR mapping is our organizing frame. Current rig behavior is in [design.md](design.md).
