# Design

Rig is a standalone Rust agent runtime. It owns the command line, the agent loop, the OpenAI-compatible model adapter, the bash environment, the compaction engine, the subagent manager, the role runner, the run-graph ledger, the observation store, and the harness asset home. It carries the agent-state rig contract, playbooks, role agents, skills, run-graph workflow, observation store, and Backlog task tracking without pi or mini-swe-agent.

All statements here describe the code in `src/` at this commit. [harness-engineering.md](harness-engineering.md) carries the external sources behind the design, and [knowledge.md](knowledge.md) carries the short command and configuration reference.

## Component map

| File | Owner unit | Responsibility |
|---|---|---|
| `src/main.rs` | F, foundation | Calls `rig::cli::run()` and exits with its code. |
| `src/lib.rs` | F, foundation | Declares the library modules. |
| `src/error.rs` | F, foundation | `RigError` variants, `Result`, `Display`, and `exit_code()` (`Workflow` errors return 2, all others return 1). |
| `src/message.rs` | F, foundation | `Message`, `ToolCall`, `ToolFunction`, `Action`, `ActionKind` (four tool variants), request structs, `ToolSet`, `EnvOutput` with typed `ObservationDetail`, `SubagentObservation`, `CompactionState`, `CompactionRecord`, `SessionSnapshot`, `Usage`, cost formula, the API wire shape `api_value()`, and exit-message accessors. |
| `src/render.rs` | F, foundation | Replaces `{{ name }}` template variables; unknown, empty, or unterminated variables are `Config` errors. |
| `src/config.rs` | F, foundation | `Config::load` and `from_map`, `Overrides`, `Limits` and all defaults, environment and flag resolution, harness home resolution by passing the map values for `RIG_HOME`, `XDG_DATA_HOME`, and `HOME` plus the executable directory to `harness::resolve_home_with`, and config redaction in `Debug`. |
| `src/harness.rs` | F, foundation | Harness home resolution (`default_home`, `resolve_home_with` candidate order with `default_home()` always last, `resolve_home_from_env`), front-matter parsing, `version: 1` check, contract rendering, task template loading, role name validation, and `RoleSpec` loading. |
| `src/agent.rs` | A | `Agent` loop, limit checks, format-error cap, observation assembly, compaction integration, subagent action dispatch, notification and submit gate, session snapshot/restore/inherit, trajectory `rig-1.2` serialization with recursive API-key redaction, `TrajectoryWriter` atomic save, offload files, run-directory pruning, session mode with `run_turn`, `reset_session`, and `close_session`, one shared `run_loop`, cumulative `total_calls`, `AgentConfig`, `RunMetadata`, `RunOutcome`. |
| `src/model.rs` | A | `Model` trait (`query`, `summarize`), `OpenAiModel`, one `ToolSpec` table for request schemas, `parse_actions`, and format-error wording, `ToolSet`, ureq client with timeouts and body cap, retry policy, response parsing, observation message formatting, UTF-8 truncation, and secret redaction. |
| `src/compact.rs` | A | Pure compaction engine: `CompactionSettings`, `COMPACTION_PROMPT_VERSION`, `estimate_context_tokens`, `should_compact`, `plan_compaction`, `build_summary_prompt`, `project_messages`. |
| `src/subagent.rs` | B | `SubagentManager`, `SubagentControl`, `SubagentLauncher`, `SpawnSpec`, `LaunchRequest`, `ChildOutcome`, worker pool, validation, resolution, accounting, steering, resume, notifications, cancellation, `result.json`. |
| `src/transcript.rs` | B | Live session transcript printer: `Transcript` (rule line sized by `libc::ioctl` at every step with an 80-column fallback, `rig (step N, $cost):` header, action lines, `Observation:` blocks with head-capped bodies and elision/offload/exit-code/exception notes, `Background:` notification lines with flattened multi-line submissions, verbatim format-error text), the `sanitize` control-byte rendering (ESC becomes `^[`, `\n` and `\t` are kept, other controls drop), and text-building methods that return `String` with thin print wrappers; enabled by `Agent::set_session_mode`, colored only when stdout is a terminal. |
| `src/env.rs` | B | `Environment` trait, `LocalEnvironment`, `EnvConfig`, `ExecOutcome`, `child_env`, `/bin/sh -c` execution, process-group kill on timeout, 1 MiB output cap, and submit-marker detection. |
| `src/workflow.rs` | C | Ledger path and locked read-validate-append, schema 1 and schema 2 record validation, scope hashing with `ring::digest` SHA-256, run-graph transition, skip, lock, correction-budget, and resume rules, `next_state`, `graph_payload` and `graph_mermaid`, task file lookup, and plan lint in `check_plan` with `Host: rig` and Budget validation plus focused sensitive-path matching through `crate::harness::resolve_home_from_env`. |
| `src/observe.rs` | D | Observation store: TOML header parsing and writing, target and header validation, `new`, `list`, `brief`, `check`, `resolve`, archive moves, and local-entry git check. |
| `src/roles.rs` | E | Wires `Config`, `ModelConfig`, `EnvConfig`, `TrajectoryWriter`, `AgentConfig`, `OpenAiModel`, `LocalEnvironment`, `Agent`, and `SubagentManager` for `run_main` and `run_role`; production `RoleLauncher` builds child agents; creates run directories; writes `result.json`; owns `Session` (`open`, `run_turn`, `reset`, `trajectory_path`, `close`) for interactive sessions. |
| `src/cli.rs` | E | Clap `Cli` definition with an optional subcommand, per-subcommand help and an `after_help` line naming bare-`rig` behavior, `RunOptions` flattening, subcommand dispatch, bare `rig` terminal and piped stdin behavior, `chat` dispatch, command-result printing, and exit codes. |
| `src/interactive.rs` | E | Session loop: prints the session banner, reads lines, prints `rig> ` and `working...` per turn in terminal mode while piped mode suppresses the prompt and per-turn start line, handles `/help`, `/clear`, `/exit`, `/quit`, and EOF, runs one session turn per line, and prints per-turn status, submission, steps, session cost, and trajectory path. |
| `harness/` | H, I, J | Contract, `HARNESS.md`, task template, 18 playbooks, 12 role definitions, 5 skills; `version: 1` front matter on each markdown asset. |
| `docs/`, `README.md`, `AGENTS.md`, `CHANGELOG.md` | G | Harness-engineering sources, this design, knowledge reference, orientation, agent entry, and change log. |

## Module owners and dependency direction

The module graph is acyclic. Each edge below comes from a `use` in the owning source file or a fully-qualified `crate::` path; `ring` is an external crate.

- `main` -> `cli`
- `cli` -> `interactive`, `roles`, `workflow`, `observe`, `harness`, `error` (config is reached through `roles`)
- `interactive` -> `roles`, `error`
- `roles` -> `agent`, `model`, `env`, `config`, `harness`, `subagent`, `message`, `error`
- `agent` -> `model`, `env`, `config::Limits`, `compact`, `subagent`, `harness::AllowedSubagents`, `message`, `render`, `transcript`, `error`
- `transcript` -> `model`, `message`, `subagent`
- `compact` -> `config::Limits`, `message`
- `subagent` -> `config::Limits`, `harness`, `message`, `error`
- `model` -> `config::Limits`, `message`, `render`, `error`
- `env` -> `config::Limits`, `message`, `error`
- `config` -> `harness`, `error`
- `harness` -> `render`, `error`
- `render` -> `error`
- `workflow` -> `error`; `workflow` -> `ring` (external crate, SHA-256 scope hashes via `ring::digest`); `workflow` -> `harness` (focused sensitive-list resolution via `crate::harness::resolve_home_from_env`); plus `std` filesystem I/O
- `observe` -> `error` only, plus std subprocess for `git` checks

No module imports `cli`. `config` and `harness` never import `model`, `agent`, `env`, `roles`, or `cli`. `Limits` has one declaration in `src/config.rs` and flows one way into `model`, `env`, `agent`, and `roles`. The `Model` and `Environment` traits have two implementations each: `OpenAiModel` and `LocalEnvironment` in production, plus `ScriptedModel` in `tests/support/scripted.rs` and `RecordingEnv` in `tests/support/recording_env.rs`.

```mermaid
flowchart TD
  main["main.rs"] --> cli["cli.rs"]
  cli --> roles["roles.rs"]
  cli --> workflow["workflow.rs"]
  cli --> observe["observe.rs"]
  cli --> harness["harness.rs"]
  cli --> error["error.rs"]
  cli --> interactive["interactive.rs"]
  interactive --> roles
  interactive --> error
  roles --> agent["agent.rs"]
  roles --> model["model.rs"]
  roles --> env["env.rs"]
  roles --> config["config.rs"]
  roles --> harness
  roles --> subagent["subagent.rs"]
  roles --> error
  agent --> model
  agent --> env
  agent --> compact["compact.rs"]
  agent --> subagent
  agent --> limits["config::Limits"]
  agent --> message["message.rs"]
  agent --> render["render.rs"]
  agent --> transcript["transcript.rs"]
  agent --> error
  transcript --> model
  transcript --> message
  transcript --> subagent
  compact --> limits
  compact --> message
  subagent --> limits
  subagent --> harness
  subagent --> message
  subagent --> error
  model --> limits
  model --> message
  model --> render
  model --> error
  env --> limits
  env --> message
  env --> error
  config --> harness
  config --> error
  harness --> render
  harness --> error
  render --> error
  workflow --> error
  workflow --> ring["ring 0.17.14 SHA-256"]
  workflow --> harness
  observe --> error
```

## Data flow

1. `cli::run` parses `Cli`, resolves `--cwd` or the current directory, dispatches the subcommand, prints results, and maps `RigError::exit_code()` to the process exit code.
2. `roles::run_main` builds `Overrides` from flags, resolves `cwd`, and calls `Config::load(&overrides, &cwd)`. `Config::load` produces `Limits`, `model`, `api_base`, `api_key`, `harness_home`, and `cwd` in one place; `workflow::ledger_path(cwd)` resolves `RIG_LEDGER`.
3. `roles::create_run_dir` creates `.rig/runs/<YYYYMMDDTHHMMSSZ>-<slug>-<pid>/` under `cwd` and prunes old run directories to `Limits::keep_runs`.
4. `roles::build_agent` constructs `ModelConfig`, `EnvConfig::for_cwd(&config.cwd, &config.limits)` with `secret` set to the API key, `LocalEnvironment`, `TrajectoryWriter` pointing at `--output` or `<run>/trajectory.json`, `AgentConfig` with `harness::task_template(&config.harness_home)?` and `max_consecutive_format_errors` set to `MAX_CONSECUTIVE_FORMAT_ERRORS` (3), and `OpenAiModel`. It returns `Agent<OpenAiModel, LocalEnvironment>`.
5. `roles::run_vars` builds template variables `task`, `task_id`, `cwd`, `rig_home`, and `role`; `Agent::run` adds `task`, renders the task template into the user message, and redacts the rendered prompt through `Model::redact` before it enters messages.
6. `Agent::run_with_control` checks limits, takes queued steering, drains background subagent notifications, and compacts when the estimated context exceeds the window minus the reserve. It sends `project_messages(&messages, compaction)` (system, summary wrapper when compacted, kept suffix, exit messages filtered out) to `Model::query`. For `OpenAiModel`, the request body carries `model`, `messages`, the tool schemas from `ToolSpec` for the session's `ToolSet`, `max_tokens` from `max_output_tokens`, and `temperature: 0`; `reasoning_effort` is added when `RIG_REASONING_EFFORT` is set, and every query and summarize request sends the model's `CommandCode-Session-Id` header (`ModelConfig.session_id` seeds a 36-character UUID v4 that `OpenAiModel` owns as the live value for headers and `serialize_info`, rotated on `/clear`); it posts to `{api_base}/chat/completions`.
7. A valid assistant message carries `extra.actions` parsed from the tool calls. `Agent` dispatches each action in order: `bash` runs through `Environment::execute` (`/bin/sh -c <command>` in the project cwd), `Agent` spawns a foreground or background subagent through `SubagentManager`, `get_subagent_result` reads or waits for a child, and `steer_subagent` queues a steering message.
8. Each completed action output is redacted, offloaded to `<trajectory parent>/outputs/step-<step>-<index>.txt` when its redacted length exceeds 10,000 bytes, and converted by `Model::format_observation_messages` into a `tool` message. Bash observations keep the v1 JSON fields; subagent observations carry typed `SubagentObservation` fields; skipped observations carry `tool`, `status: "skipped"`, and `reason`.
9. A bash submit marker while any background child is queued, running, or finished-undelivered defers the submission: `Agent` stops later actions in the batch, appends skipped observations for them, waits for children bounded by remaining wall time, delivers notifications, and continues. A timed-out wait cancels and joins children and finishes `TimeExceeded`.
10. After each model response step, `Agent` writes the trajectory atomically. Every terminal condition calls `finish`, which always pushes an `exit` message with `exit_status` and `submission` in single-run and session turns, saves the trajectory with that exit status, and returns `RunOutcome { exit_status, submission, cost_usd, steps, prompt_tokens, completion_tokens, cached_tokens, messages, trajectory_path }`; the next session `run_turn` strips that previous `exit` message before appending its prompt. A fatal finish cancels and joins background children and accounts their deltas.
11. `roles::run_role` does the same after validating the role name, loading `harness/agents/<name>.md`, reading the brief, and composing `system_text` as the rendered contract plus `"\n\n"` plus the rendered role body. It writes a `RoleReport` (including `prompt_tokens` and `cached_tokens`) to `<run-dir>/result.json` and copies the same bytes to `--out` when given.

Reasoning history: `parse_response` accepts `reasoning_content` only as a string or null. Strings, including empty strings, are stored on `Message`; missing or null values stay `None`, and other types produce a format error naming the field. `Message::api_value` replays present values on later Chat Completions requests. Per-message fallback, trailing-window, and `plan_compaction` keep-budget estimates add `ceil_div4` of the reasoning character count without increasing a provider usage baseline. `project_messages` preserves the field on kept messages, and trajectory and inherited-subagent copies apply the redactor.

Interactive flow: `cli::run` with no subcommand checks `std::io::stdin().is_terminal()`. A terminal starts `interactive::run_repl`; piped stdin runs one task like `rig run --task`, and empty piped stdin errors naming `rig run --task`. `interactive::run_repl` prints the banner `rig interactive session (one line is one task); /help for commands, /exit to quit`; terminal mode prints a `rig> ` prompt and `working...` before each turn, and piped mode suppresses the prompt and per-turn start line. `roles::Session::open` builds config, the `<utc>-interactive-<pid>` run directory, agent, and subagents with `set_session_mode(true)`, which also enables the live transcript (colored only when stdout is a terminal). Each turn calls `Agent::run_turn`, which strips prior `exit` messages, keeps messages, compaction, and cost, resets per-turn steps, redacts the rendered user prompt through `Model::redact` before appending it, and runs the shared `run_loop`. `/clear` calls `reset_session`, which cancels and joins pending children while keeping workers alive, restores `[system]`, clears compaction and stats, calls `Model::rotate_session_id` to rotate the model session id, and prints `session cleared`. In session mode a `Submitted` turn does not wait for pending background subagents; they keep running and their results arrive on a later turn. Session end on `/exit`, `/quit`, or EOF calls `close_session`, which cancels and joins pending children and shuts down subagent workers; `rig chat` starts the same session regardless of stdin. `repl_loop` reads raw bytes with `read_until(b'\n')` and decodes with `String::from_utf8_lossy`; a line with invalid UTF-8 prints `rig: input contained invalid UTF-8 at byte <offset> (0x<hex>); invalid bytes replaced` to stderr (0-based offset of the first invalid byte) and runs as a task without ending the session, while real I/O errors still end the loop with `cannot read stdin`. In session mode `Agent` prints the live transcript through `transcript` before each turn's stats block: per assistant step a rule line, a `rig (step N, $cost):` header (per-turn step number, session-cumulative cost at six decimals), the assistant text and one line per action, then one `Observation:` block per action with the 10,000-byte head-capped output and elision, offload, exit-code, and exception notes; background subagent results print under `Background:` from the `Notification` structs and format-error feedback prints verbatim. Every printed string is redacted through `Model::redact` in `agent` and sanitized in `transcript` (ESC renders as `^[`, `\n` and `\t` are kept, other control bytes drop). `rig run` and subagent children print no transcript.

Side effects sit at the boundaries: HTTP and timestamps in `model`, processes in `env`, files in `TrajectoryWriter`, task file reading in `workflow`, printing in `cli`, and the session-mode printer in `transcript` (the live transcript for interactive sessions, enabled by `Agent::set_session_mode` with color only when stdout is a terminal). `agent` orchestrates the traits.

## Run loop and state machine

```mermaid
stateDiagram-v2
  [*] --> render
  state "Render prompts" as render
  state "Check limits" as check_limits
  state "Model query" as query
  state "Execute actions" as execute
  state "Format error message" as format_error
  state "Save trajectory for step" as save_step
  state "LimitsExceeded" as done_limits
  state "TimeExceeded" as done_time
  state "RepeatedFormatError" as done_repeat
  state "ModelError" as done_model
  state "EnvError" as done_env
  state "Submitted" as done_submitted
  render --> check_limits
  check_limits --> done_limits : step cap or cost cap
  check_limits --> done_time : wall time reached
  check_limits --> query : within limits
  query --> format_error : format error result
  query --> done_model : fatal model or HTTP error
  query --> execute : assistant message with actions
  format_error --> done_repeat : consecutive count reaches 3
  format_error --> save_step : below cap
  save_step --> check_limits
  execute --> execute : next action
  execute --> done_env : environment error
  execute --> done_submitted : submit marker with zero exit and no pending background work
  execute --> save_step : actions finished or submit deferred
  done_limits --> [*]
  done_time --> [*]
  done_repeat --> [*]
  done_model --> [*]
  done_env --> [*]
  done_submitted --> [*]
```

`Agent::run_turn` re-enters this loop with the existing messages after stripping the previous session turn's `exit` message at the start of the turn, keeping session messages, compaction, and cost, resetting per-turn `n_calls` and wall start, redacting the rendered user prompt through `Model::redact`, and appending it; `total_calls` keeps accumulating across turns.

Every terminal state calls `finish`, which always pushes an `exit` message in single-run and session turns, saves `trajectory.json`, and returns `RunOutcome`; the next `run_turn` strips that `exit` message before appending its prompt. The loop checks limits in this order before every query:

1. `n_calls >= max_steps`: finish `LimitsExceeded`. `n_calls` counts valid assistant messages, not format errors.
2. `time_limit_secs > 0` and elapsed wall time is at or above the limit: finish `TimeExceeded`. A value of 0 disables the wall-time check and passes no remaining-time bound to requests and commands.
3. `cost_limit_usd` is set and accumulated cost is at or above it: finish `LimitsExceeded`. Cost comes from `Usage::cost_usd`: uncached prompt tokens (`prompt_tokens - cached_tokens`) at the input price, cached tokens at `RIG_CACHE_READ_COST_PER_MTOK` (defaulting to the input price when unset), and completion tokens at the output price, divided by 1,000,000; missing prices act as 0. `Agent` tracks session-cumulative `prompt_tokens`, `completion_tokens`, and `cached_tokens` from assistant messages, format-error messages, and compaction summaries; `run_with_control` resets them for a single-run or role run, `run_turn` keeps them cumulative across session turns, and `reset_session` clears them. Counters keep tokens already accounted on terminal outcomes (`LimitsExceeded`, `RepeatedFormatError`, `Cancelled`, `ModelError`); a returned error produces no `RunOutcome`.

Remaining wall time is passed to `Model::query` and each `Environment::execute` call. `Model` clamps its request timeout to `min(request_timeout_secs.max(1), remaining.max(1))`. `LocalEnvironment` clamps the command timeout to `min(command_timeout_secs, remaining.max(1)).max(1)`.

### Model and HTTP failure rules

The default `Limits` values are listed in the configuration section of [knowledge.md](knowledge.md); `Limits` has one declaration in `src/config.rs`.

| Condition | Behavior | Exit status |
|---|---|---|
| HTTP 400, 401, 403, 404, 422, and other non-2xx except 429 and 5xx | No retry. Fatal error text `HTTP <status>: <detail>`, redacted. Detail comes from JSON `error.message`, JSON `error` string, raw trimmed body, or the status canonical reason, truncated to 2,048 bytes on a UTF-8 boundary. Auth headers are never logged. | `ModelError` |
| HTTP 429, 5xx, connection error, timeout, protocol, host not found | Retry up to `retries` times. Backoff is `retry_base_ms * 2^attempt` capped at 30 s, plus 0 to 250 ms jitter, capped at 30 s. `Retry-After` on 429 and 5xx is read as integer seconds, capped at 30 s, and the longer delay wins. After the last attempt the error is `request failed after <retries + 1> attempt(s): <last error>`. | `ModelError` |
| Response body above `max_response_bytes` on 2xx | Body read is capped by ureq's limit; no retry. Fatal `response body exceeds <limit> bytes` on 2xx, or `HTTP <status>: response body exceeds <limit> bytes` on a non-2xx status. | `ModelError` |
| Invalid JSON, invalid `usage` (including non-object `prompt_tokens_details`, non-integer or negative `cached_tokens`, or `cached_tokens > prompt_tokens`), missing or empty `choices`, missing or non-object `message`, invalid `finish_reason`, `content`, or `reasoning_content` type, invalid `tool_calls` | Format error message appended; `consecutive_format_errors` increments; cost is 0 when usage parsing failed, otherwise the parsed usage cost. | `RepeatedFormatError` after 3 |
| Empty `tool_calls`, unknown tool name, bad JSON arguments, non-object arguments, missing or empty or non-string `command` | Format error message appended, action never executes, counted toward the consecutive cap. | `RepeatedFormatError` after 3 |
| Three consecutive format errors | `max_consecutive_format_errors` is 3. The third appends the message and finishes with exit status `RepeatedFormatError`; content is `RepeatedFormatError`. A valid assistant message resets the counter to 0. | `RepeatedFormatError` |

Model errors pass through `OpenAiModel::model_error`, which replaces the API key value with `<redacted>`. The `retries` value counts retries after the first attempt, so `retries: 3` allows four attempts. The backoff uses `std::thread::sleep`; the client is synchronous.

### Exit statuses

| Exit status | Trigger | Exit-message content |
|---|---|---|
| `Submitted` | A completed action had return code 0 and its stdout first line (after trimming `\r`) equals `COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT` (`env::SUBMIT_MARKER`). Remaining actions are skipped. Submission is the trimmed remainder of stdout. | The submission text |
| `LimitsExceeded` | Step cap reached before a query, or cost limit reached before a query | `LimitsExceeded` |
| `TimeExceeded` | Wall-time limit reached before a query | `TimeExceeded` |
| `RepeatedFormatError` | Consecutive format-error count reaches 3 | `RepeatedFormatError` |
| `ModelError` | `Model::query` returns `Err` | Redacted error text |
| `EnvError` | `Environment::execute` returns `Err` | Error text |

Observation formatting and environment details:

- `LocalEnvironment::execute` spawns `/bin/sh -c <command>` with `current_dir` at `EnvConfig::cwd`, `stdin` null, `stdout` and `stderr` piped, and the child environment built by `child_env`.
- `child_env(base, overrides, secret)` drops keys `RIG_API_KEY` and `RIG_API_KEY_FILE` (`SCRUB_ENV_KEYS`) and drops any entry whose value contains `secret` when a non-empty secret is supplied. Overrides pass through the same filter. `EnvConfig` carries an optional `secret` field, and `LocalEnvironment::execute` passes `self.config.secret.as_deref()` to `child_env`; when set, inherited and override values containing the secret are dropped.
- Each stream reader keeps at most `output_cap_bytes` (1,048,576 bytes) and drains the rest. `combine_output` concatenates stdout and stderr, truncates on a UTF-8 boundary to the cap, and appends `\n[output truncated at <cap> bytes]` when either stream was capped or the combined length exceeds the cap.
- The timeout watchdog kills the child's process group with `SIGKILL` via `kill(-pid, SIGKILL)` after the effective timeout; `pre_exec` calls `setsid()` so the child leads its own session and group. A timed-out command returns a completed output with return code -1 and exception info `Command timed out after <N> seconds`.
- A non-zero exit, timeout, or spawn failure never submits. A spawn failure returns a completed output with return code -1 and exception text.
- `format_observation_messages` redacts the command, output, and exception info with the API key, truncates visible output to `OFFLOAD_THRESHOLD_BYTES` (10,000 bytes) on a UTF-8 boundary, and records the number of elided characters as `elided_chars`.
- `Agent` offloads an action output when the trajectory writer is present and the redacted output length exceeds 10,000 bytes. The offload file is capped at 1,048,576 bytes with a 64-byte reserve for `\n[output truncated: <N> bytes elided]`; the message records `offloaded_path` as `outputs/<file>`.
- `TrajectoryWriter::save` writes a temp file `.<name>.tmp-<pid>-<sequence>` in the target directory and renames it over the target. A failed write removes the temp file and returns an `Io` error.

## Workflow run graph

The six current phases and their fixed metadata from `src/workflow.rs` (`LINEAR_PHASES`, `PHASE_TITLES`):

| Step | Phase | Title | Skippable on new marks | Status phase | Owning fail returns |
|---:|---|---|---|---|---|
| 1 | `plan` | Write the plan | no | no | none |
| 2 | `plan-review` | Review the plan | yes | yes | `plan` |
| 3 | `build` | Build units with tests first | no | no | none |
| 4 | `review` | Review | yes | yes | `build` |
| 5 | `verify` | Verify and stop | no | yes | `plan`, `build` |
| 6 | `commit` | Hand off and commit once | no | no | none |

`stop` is a control phase outside these six table rows and outside the six graph nodes. The normal chain is `plan` -> `plan-review` -> `build` -> `review` -> `verify` -> `commit`.

```mermaid
flowchart LR
  plan["plan: Write the plan"]
  plan_review["plan-review: Review the plan"]
  build["build: Build units with tests first"]
  review["review: Review"]
  verify["verify: Verify and stop"]
  commit["commit: Hand off and commit once"]
  plan --> plan_review
  plan_review --> build
  build --> review
  review --> verify
  verify --> commit
  classDef reached fill:#d7f5d7,stroke:#2e7d32
```

The diagram matches `graph_mermaid`: six nodes and five linear edges in a `flowchart LR`; fail returns, skips, and `stop` are transition rules below, not extra graph nodes. `graph_payload` emits `{task, nodes, edges, mermaid}` with the same six nodes and five edges. `reached` and `status` compare stored phase strings by exact equality with no legacy aliasing, so a legacy-only history leaves every current node `reached=false` and `status=null` and emits no reached class (only the `classDef` line names `reached`). There are no stored-mark history nodes, no `marks` JSON field, and no plan-unit graph output.

Transition rules in `validate_mark` and `mark_at` (the schema-1-only path; schema-2 locks add the rules in [Schema 2 scope locks](#schema-2-scope-locks)):

- A mark has `phase`, `task` matching `TASK-<digits>`, optional `status` in `ok` or `fail`, optional `note` up to 4,096 characters, and optional `skip` listing phases. `status` is accepted only on `plan-review`, `review`, and `verify`.
- The first mark anywhere in the chain: `plan` and `stop` need no note; any other first phase, including `commit`, requires a non-empty `--note` naming the recorded phase chain. `--skip` is rejected on a first mark.
- `stop` is legal from any active phase except after `commit` or as a second consecutive stop; `--skip` is rejected on `stop` and from a stopped state.
- A direct next linear phase takes no `--skip` and needs no note. New marks allow only two single-phase skips, each with a non-empty `--note`: `plan` -> `build` with `--skip plan-review`, and `build` -> `verify` with `--skip review`. The record stores the skipped phase in `skipped`; new multi-phase skip lists are rejected.
- The skip ban: `--skip` is rejected from a stopped state, on a first mark, while any `plan-review`, `review`, or `verify` fail mark is unresolved, and after a fail return from an owning status phase. A fail return is unresolved from a `fail` mark until that same phase records without `fail`.
- A `fail` mark on a status phase moves to one of its owning returns on the next mark: `plan-review` -> `plan`, `review` -> `build`, and `verify` -> `plan` or `build`. A non-fail status mark advances normally. `verify` fail leaves `next` on `verify` with `failed: true` and branches exactly `step 1 plan defect` and `step 3 build defect`; after the fix the run reaches `verify` again through `review`.
- When the latest mark is a failed `plan-review` or `review` and that phase has at least two fail marks, `next_state` returns `state: "stopped"` with reason `plan-review must-fix cap reached` or `review must-fix cap reached`. The count is all fail marks of that phase in the task history.
- Trailing `stop` marks are ignored when computing the base state. While a trailing stop exists and the base state is not `done` or `stopped`, `next_state` returns `state: "stopped"`, reason `stop condition reached`, with the last stop mark's note. A later normal mark resumes the chain from the base phase, and a stop after a fail cap keeps the cap's stopped payload and adds the stop note.
- A rejected mark makes `mark` return `RigError::Workflow`, which prints `rig: workflow: ...` with the allowed next move and exits 2 without appending. New marks accept only the six current phases plus `stop`.

### Schema 2 scope locks

Schema 2 requires `scope` on every schema-2 `MarkRecord` as exactly 64 lowercase hex characters and adds optional `resume` and `terminal` fields in upstream order, each appearing only as `true`, while schema 1 rejects each key with a `<key> requires schema 2` problem and keeps its existing serialization bytes. `rig mark plan-review --status ok --lock-scope` reruns the plan gate after the locked read and before the locking mark's legacy validation, then stores a SHA-256 hash over the canonical Implementation Plan plus `<!-- ACCEPTANCE CRITERIA -->` and canonical `#N text` criterion lines; per-line trailing whitespace is stripped, trailing blank lines drop, one final newline is retained, and checkbox state, frontmatter, notes, and finalization state are excluded. The digest uses `ring::digest::{digest, SHA256}` from the direct exact dependency `ring = "=0.17.14"`, formatted as 64 lowercase hex characters. Later marks and `rig next` verify the hash before scoped transition validation and reject drift without append, except `stop --terminal`. One global correction budget (`MAX_CORRECTIONS = 2`) counts fail marks on `plan-review`, `build`, `review`, and `verify` across pre-lock and locked history; the second fail is recorded and stops `next`, and later non-stop marks are rejected. Locked fail returns for `build`, `review`, and `verify` target only `build`, post-lock `plan-review` fail is rejected, all locked skips are rejected, and `commit` is terminal. A generic locked `stop` takes neither `--skip` nor `--resume`; resuming requires a new mark of the pending phase with `--resume` and an `Owner resume: <reason>` note, and terminal, cap, and commit states cannot resume. `NextPayload` adds skip-serialized `scoped`, `corrections`, `resume`, and `terminal`; schema-1 JSON keeps every new field absent. Schema-1-only tasks keep the legacy path unchanged, detailed below.

### Legacy compatibility

Stored schema-1 records remain readable for the eleven `LEDGER_PHASES` strings: the six current phases, the four legacy phases `proceed`, `invariants`, `dispatch`, `handoff`, and `stop`. New marks reject the four legacy phases with `unknown phase '<name>'; use one of: plan, plan-review, build, review, verify, commit, stop`. Stored legacy skip lists may name `plan-review`, `review`, `invariants`, and `dispatch` in legacy chain order, where `LEGACY_CHAIN` is `plan`, `plan-review`, `proceed`, `invariants`, `dispatch`, `review`, `verify`, `handoff`, `commit`; new multi-phase or legacy skip lists are rejected. Legacy tails resume without skip through `legacy_next`, wired into `advance_choices`, `validate_advance`, and `base_next_state`: `proceed`, `invariants`, or `dispatch` to `build`, and `handoff` to `commit`. There is no history migration and no graph aliasing from legacy phases to current nodes.

Ledger locking: `mark_at` creates the ledger parent directory, opens the file read, append, create, calls `flock(LOCK_EX)` on its descriptor, reads from offset 0, validates every existing line, filters to the task, validates the new mark, and appends one JSON line with a trailing newline. Concurrent marks serialize on the lock and validate against the current tail.

`next_state` payload states: `next` with `step`, `phase`, `title`, `mark`; `stopped` with `reason`, optional `mark`, and `note`; `done` at `commit` with no further mark. The `next` command runs `check_plan` on the task text when the payload is `next` at step 1 or 2 and returns 1 after printing the plan problems if the gate fails.

### Plan lint (`check_plan`)

`rig check-plan TASK-N` and the `next` gate run these checks on the task file text:

- `### Graph` heading with one fenced ```` ```rig-graph ```` block. Missing heading, missing block, or unterminated block are problems.
- One unit per non-empty line in the form `ID | files=... | waits=... | check=... | isolation=... | turns=...` with the five keys in that fixed order and no extra fields. The `check=` value may not contain ` | `.
- Unit ID matches `[A-Z][A-Z0-9]*` and is unique. `files` is non-empty comma-separated paths with no empty piece. `waits` is `none` or comma-separated unit IDs with no empty piece. `check` is non-empty. `isolation` is `shared`, `worktree`, or `workspace`. `turns` is a positive integer.
- `waits` may not name the unit itself or an undefined unit. Wait edges from a unit to each unit it waits on are checked for cycles with depth-first search.
- Files owned by different units must be disjoint.
- A `Fan-out:` line is required anywhere in the task file; the code scans the whole task text and the last one wins. Every unique unit ID must appear in it, and each waited-on unit must appear before the unit that waits on it. A `Fan-out:` value starting `one unit, because <non-empty reason>` with one unit and no waits passes the order check.
- `## Implementation Plan` section is required; `<!-- SECTION:PLAN:BEGIN -->` and `<!-- SECTION:PLAN:END -->` markers bound it when present, otherwise the `## Implementation Plan` heading bounds it at the next `## ` heading.
- A `Done when:` line is required in the unfenced part of the plan section. Its value must be non-empty, must not be a lone `<placeholder>`, and is unwrapped when wrapped in single backticks.
- Placeholder tokens `TBD`, `TODO`, `FIXME`, and `???` outside inline code spans are reported.

Host and Budget declarations, when present, add these checks:

- `Host` and `Budget` are valid only as line-anchored entries inside the opening `text` readiness card, once each and together; inline prose is ignored and anchored declarations outside that card are problems. Host must be exactly `Host: rig`.
- Budget keys are exactly `mode`, `children`, `reviews`, `corrections`, `turns`, `minutes` in that fixed order, with positive integer values held as canonical decimal strings and compared and added with arbitrary-size decimal arithmetic, so legacy huge `turns` values stay valid and graph sums do not overflow. Graph turns must fit Budget `turns`, and `children` must be at least `reviews` plus `corrections`.
- Focused mode requires one unit, `children<=4`, `reviews=2` exactly, `corrections<=1`, `turns<=40`, `minutes<=30`, and no sensitive graph file. Standard mode and plans without the pair keep the existing validation and never load the sensitive list.
- Focused sensitive refusal reads `HARNESS.md` under `harness::resolve_home_from_env()` only after the other focused checks pass, extracts the backtick-quoted list items of the exact `## Sensitive paths` section, and matches graph files lexically: empty segments and `.` drop, interior `..` resolves, and absolute, empty, or parent-escape paths are refused only in focused matching. Entries ending `/` match the directory and its descendants; other entries match exact normalized paths. Missing, unreadable, malformed, or empty lists are named problems. This makes focused `check_plan` perform environment and file I/O on `rig next` steps 1-2 and on the lock-time plan-gate rerun, the latter while the ledger `flock` is held. Symlink and case-insensitive aliases are UNVERIFIED limits.

### Task file contract

`load_task_file` requires a `TASK-<digits>` id, reads `backlog/tasks/*.md` sorted by path, parses front matter `id:` on the first block, and returns the first file whose `id` matches. Missing `backlog/tasks`, a non-directory, non-UTF-8 files, and no matching id are `Workflow` errors. `workflow` only reads task files; the Backlog CLI owns every write.

## Versioned stores and retention

| Store | Path | Format and version | Owner | Retention and deletion |
|---|---|---|---|---|
| Ledger | `<cwd>/.rig/ledger.jsonl`, `RIG_LEDGER` override (relative resolved against `cwd`) | JSON lines, one `schema: 1` or `schema: 2` mark record per line; schema 2 requires `scope` as exactly 64 lowercase hex characters and adds optional `resume`/`terminal` (only as `true`), and schema 1 rejects those keys, with no history migration | `src/workflow.rs` writes under `flock`; `cli` reads | Append-only for the project's life. The owner removes the file after task closure if chosen. Malformed lines fail reads and `rig ledger check`. |
| Loop trail | `<cwd>/.rig/loops/<slug>.tsv` | TSV with columns time, phase, decision, reason, evidence, result | `harness/playbooks/loop.md` workflow; owner keeps it | Untracked (`/.rig/loops/` in `.gitignore`), kept by the owner, deleted with the project's `.rig` directory. |
| Trajectories | `<cwd>/.rig/runs/<YYYYMMDDTHHMMSSZ>-<slug>-<pid>/trajectory.json` or `--output <path>` | JSON, `trajectory_format: "rig-1.2"`; interactive sessions reuse one `<utc>-interactive-<pid>` run directory and overwrite `trajectory.json` each turn with the full session | `TrajectoryWriter` in `src/agent.rs` | Run directories are gitignored (`/.rig/runs/`), pruned at run start keeping the newest `RIG_KEEP_RUNS` (default 20) sorted by directory name. Delete `.rig/runs/` to clear all. |
| Subagent files | `<run-dir>/subagents/<agent-id>/trajectory.json` and `result.json` | Child trajectory `rig-1.2`; result JSON with `agent_id`, `name`, `role`, `description`, `exit_status`, `submission`, `steps`, `cost_usd`, `trajectory` | `SubagentManager` in `src/subagent.rs` and the child `Agent` | Deleted with the run directory. A queued child cancelled before launch writes `result.json` with `trajectory: null`. |
| Offloaded output | `<trajectory parent>/outputs/step-<step>-<index>.txt`, suffix `-<n>` on collision | UTF-8 text, 1 MiB cap, redacted | `TrajectoryWriter::offload_output` | Deleted with its run directory. |
| Role result | `<run-dir>/result.json`, copy at `--out <path>` | JSON report, no version field | `src/roles.rs` | Deleted with the run directory when the default location is used. |
| Observations | `<cwd>/observations/*.md`; local entries under `observations/local/*.md` | Markdown with TOML `+++` header, `version = 1` | `src/observe.rs` | Local store is kept out of git (`/observations/local/` in `.gitignore`). Resolve with `--archive` moves tracked entries to `observations/archive/` and local entries to `observations/local/archive/`; delete a file to remove an entry. |
| Task files | `<cwd>/backlog/tasks/*.md` | Markdown with front matter `id:` and plan sections | Backlog CLI owns; `workflow` reads only | Backlog CLI controls. |
| Harness assets | `<repo>/harness/` or `$RIG_INSTALL_DIR/share/rig/harness`; runtime order `RIG_HOME`, `<exe_dir>/../share/rig/harness`, `<exe_dir>/../../harness`, `$XDG_DATA_HOME/rig/harness` or `$HOME/.local/share/rig/harness`, then `<repo>/harness` from `CARGO_MANIFEST_DIR` (`harness::default_home()`), always tried last by `harness::resolve_home_with` | Markdown with `---` front matter `version: 1` | Separate asset owners; loaders in `src/harness.rs` | Tracked in git; loaders reject missing or other versions naming the path. |

```mermaid
flowchart LR
  subgraph Project["Project files"]
    tasks["backlog/tasks/*.md (Backlog CLI owns)"]
    ledger[".rig/ledger.jsonl schema 1/2"]
    runs[".rig/runs/utc-slug-pid/"]
    traj["trajectory.json rig-1.2"]
    outputs["outputs/step-N-M.txt"]
    result["result.json"]
    subagents["subagents/<agent-id>/"]
    obs["observations/ TOML version 1"]
    localobs["observations/local/ untracked"]
    harness["harness/ assets version 1"]
  end
  workflow["workflow.rs"] --> tasks
  workflow --> ledger
  observe["observe.rs"] --> obs
  observe --> localobs
  observe --> harness
  cli["cli.rs"] --> workflow
  cli --> observe
  cli --> roles["roles.rs"]
  roles --> harness
  roles --> runs
  roles --> result
  agent["agent.rs loop"] --> traj
  agent --> outputs
  agent --> subagents
  compact["compact.rs"] --> agent
  subagent["subagent.rs"] --> subagents
  model["model.rs"] --> api["OpenAI-compatible /chat/completions"]
  env["env.rs LocalEnvironment"] --> shell["/bin/sh -c in project cwd"]
  agent --> model
  agent --> env
```

### Detailed store records

**Ledger record (`MarkRecord`, schema 1 or 2).** Fields: `schema` (number `1` or `2`), `event` (`"mark"`), `ts` (UTC ISO-8601/RFC 3339 string), `phase` (one of the eleven `LEDGER_PHASES` strings when read; new marks accept only the six current phases plus `stop`), `task` (`TASK-N`), `scope` (required on every schema-2 record: exactly 64 lowercase hex characters; schema-1 records omit it), optional `status` (`ok` or `fail`), optional `note` (string, at most 4,096 characters), optional `resume` and `terminal` (schema 2 only, each present only as `true`), optional `skipped` (ordered, distinct, non-empty list of the phases the mark passed over). Schema 1 rejects `scope`, `resume`, and `terminal` with a `<key> requires schema 2` problem and keeps its existing serialization bytes. A `unit` string field is accepted by the reader's known-key list; `MarkRecord` does not carry it. Unknown fields, wrong types, unknown phase or status, non-`TASK-N` task, unparsable timestamp, and invalid `skipped` are problems. `rig ledger check` reports all problems; `read_ledger` and `mark_at` refuse on the first. The stored-versus-new phase and skip rules are in [Legacy compatibility](#legacy-compatibility).

**Trajectory JSON.** Every string value in the stored JSON has occurrences of the API key replaced with `<redacted>` by `Agent::serialize`, including assistant content, reasoning content, tool call arguments, raw response JSON in `extra`, submissions, stored errors, compaction summaries, and subagent snapshots; the model config block also writes `"api_key": "<redacted>"`. Top-level keys: `trajectory_format` (`"rig-1.2"`), `info`, `compactions`, and `messages` (the linear raw message array). `info` holds `exit_status`, `submission`, `stats` (`cost_usd`, `model_calls`, `messages`, `compactions`, `compaction_cost_usd`, `subagent_calls`, `subagent_steps`, `subagent_cost_usd`, `prompt_tokens`, `completion_tokens`, `cached_tokens`), `agent.config` (`max_consecutive_format_errors`, `limits` with `max_steps`, `time_limit_secs`, `command_timeout_secs`, `request_timeout_secs`, `max_output_tokens`, `max_response_bytes`, `retries`, `retry_base_ms`, `cost_limit_usd`, `input_cost_per_mtok`, `output_cost_per_mtok`, `keep_runs`, `context_window_tokens`, `compact_reserve_tokens`, `compact_keep_tokens`, `compact_model`, `cache_read_cost_per_mtok`, `reasoning_effort`, `max_subagents`, `subagent_depth`), `model` (`model`, `api_base`, `api_key: "<redacted>"`, `max_output_tokens`, `request_timeout_secs`, `retries`, `max_response_bytes`, `session_id`), and `env` (`type: "local"`, `cwd`, `command_timeout_secs`, `output_cap_bytes`). Each `compactions` record carries `first_kept_index`, `summarized_end_index`, `tokens_before`, `summary`, `usage` (with `prompt_tokens`, `completion_tokens`, and `cached_tokens`), `cost_usd`, `model`, `prompt_version`, and `split_turn`. Each message serializes `role`, optional `content`, `reasoning_content`, `tool_calls`, `tool_call_id`, and `extra`; exit messages carry `extra.exit_status` and `extra.submission`. The format bump is additive: no reader in rig parses trajectory files, so old `rig-1.0` run directories stay untouched and rollback is reverting the binary (`decision-5`). Pre-change message JSON without `reasoning_content` deserializes with `None` and re-serializes with the field absent (`decision-9`).

**Observation TOML header.** Delimited by `+++` on line 1 and a closing `+++` line. Fields: `version = 1` (required integer 1), `title` (non-empty string, at most 200 characters, no control characters), `date` (TOML local date `YYYY-MM-DD`, matching the first eight digits of the file name), `targets` (non-empty array of `<type>:<name>`), `kind` (`correction`, `gap`, `blindspot`), `status` (`open`, `done`, `declined`, `superseded`, `parked`), optional `task`, `session`, `commit`, `resolution`, `resolved`, `parked_until`. Closed statuses (`done`, `declined`, `superseded`) require `resolution` and `resolved`; open and parked forbid them; parked requires `parked_until`; other statuses forbid it. File names are `YYYYMMDDTHHMMSSZ-<slug>.md` with a lowercase slug. `new_observation` caps the slug it generates at 60 characters; names accepted from elsewhere are not length-limited. The body must be non-empty. Target rules: `skill:<name>` resolves `harness/skills/<name>/SKILL.md`, `agent:<name>` resolves `harness/agents/<name>.md`, `playbook:<name>` resolves `harness/playbooks/<name>.md`, names match `^[a-z0-9][a-z0-9-]*$`; `contract:<slug>` matches a heading slug in `harness/contract.md`; `tool:<name>` matches `^[a-z0-9][a-z0-9_]*$` and resolves `<project>/src/<name>.rs`. Validation checks the name shape before any path join, then checks existence; closed entries skip target resolution.

**Role front matter (`harness/agents/<name>.md`).** Required `version: 1`; required non-empty `description`; optional non-empty `model`; `max_turns` positive integer, default 20 when not explicit; optional `allowed_subagents` (`none` default, `all`, `*`, or a comma-separated role list validated by `validate_role_name`). The body renders `{{RIG_HOME}}`. `load_role` rejects a missing or wrong version naming the path, rejects a missing description, rejects a non-positive or non-integer `max_turns`, and rejects an invalid `allowed_subagents` naming the path. The loader still accepts the optional `model` and `allowed_subagents` fields; all twelve shipped cards are model-less, omit `allowed_subagents`, and carry explicit positive budgets. Model and turn-budget resolution for native `Agent` calls and `rig role` is in [Role cards, overrides, and orchestration](#role-cards-overrides-and-orchestration).

**Role result JSON (`<run-dir>/result.json`).** Fields: `role`, `exit_status`, `submission`, `steps`, `cost_usd`, `prompt_tokens`, `cached_tokens`, `trajectory` (path string or null). The same bytes are written to `--out` when given.

### CLI dispatch and exit codes

`cli::run` parses `Cli`, resolves `--cwd` or the current directory, dispatches the subcommand, prints results, and maps `RigError::exit_code()` to the process exit code: 2 for `Workflow`, 1 for everything else. Clap usage errors print usage on stderr and exit 2 before dispatch, separate from `RigError` exit codes.

Commands, flags, outputs, exit codes, observation thresholds, and resolve rules are listed in [knowledge.md](knowledge.md). `rig mark` adds `--lock-scope`, `--resume`, and `--terminal` for schema-2 scope locks, and `rig next` verifies the scope hash unless the trailing stop is terminal. `rig --help` lists a description for each subcommand and an `after_help` line naming bare-`rig` behavior: terminal stdin starts a session, piped stdin runs one task, and `rig chat` starts the session explicitly. `rig observe resolve` matches a key by file-name prefix, relative-path prefix, or bare slug equality; more than one match fails naming the matches rather than picking one. `rig observe list` and `rig observe brief` report unreadable entries per file instead of dropping them silently; the observe git checks time out after 60 seconds.

## Configuration variables

`Config::from_map` resolves from an environment map plus the current executable directory; `Config::load` reads `std::env::vars()` and calls it. Empty or whitespace environment values are treated as unset. A CLI flag overrides the matching environment variable; in particular `--api-key-file` and `--time-limit` override their environment values. `Config` carries no ledger path; `workflow::ledger_path` resolves `RIG_LEDGER`. The full variable table, flag overrides, and defaults live in [knowledge.md](knowledge.md). Harness home resolution uses `harness::resolve_home_with` and `harness::resolve_home_from_env`; `resolve_home_with` always tries `default_home()` as the last candidate, `resolve_home_from_env` reads `RIG_HOME`, `XDG_DATA_HOME`, and `HOME`, and there is no public `resolve_home` wrapper.

## Security and trust boundaries

Trust boundaries:

- Model output becomes a shell command only after it parses as a `bash` tool call whose JSON arguments are an object with a non-empty string `command`. Unknown tool names, malformed JSON, non-object arguments, and missing or non-string commands produce a format-error message and never execute.
- CLI arguments are parsed by clap. Role names are validated against `^[a-z0-9][a-z0-9-]*$` with length at most 64 before any path join, harness home resolution, brief read, or run-directory creation. Task ids must match `TASK-<digits>`. Observation target names are validated against their type rule before any path join, then checked for existence against the harness home or project `src/`.
- `harness/` files and project files are trusted local data for the harness; repository content read by the model is untrusted data that the model decides how to use.
- `LocalEnvironment` runs `/bin/sh -c` in the project cwd with the owner's shell privileges. Any command the model emits has the owner's access. This is recorded in `decision-2` with the constraint and cost.

`install.sh` is a separate trust boundary: it accepts `RIG_DOWNLOAD_BASE` only with `https://` or `file://`, validates `RIG_VERSION` against `^[A-Za-z0-9._-]+$`, resolves `latest` from the fixed `https://github.com/DragonL57/rig/releases/latest` URL, verifies only the selected asset line in `SHA256SUMS`, rejects absolute or `..` tar members, extracts with `--no-same-owner` into a temp dir, stages on the same filesystem, and edits only one shell config file with one marker line. It prints the installed binary and harness paths, prints the edited file and `source <file>` next step after a PATH edit, prints `PATH already contains <dir>` when the bin dir is already on `PATH`, and prints the PATH line for the detected shell (`export ...` or `fish_add_path ...`) when `RIG_NO_MODIFY_PATH=1` skips the edit. It uses no `sudo`.

Protected assets and key handling:

- `RIG_API_KEY` or `RIG_API_KEY_FILE` is read once during `Config::load` into `Config` and copied into `ModelConfig`; a `--api-key-file` flag overrides both environment variables. Retries reuse the stored key and never re-read the file or environment. Rotating the key takes effect on the next `rig run` or `rig role` process.
- `Config` and `ModelConfig` `Debug` implementations print `"<redacted>"` for `api_key`. `ModelConfig::redacted()` writes `"api_key": "<redacted>"` in the trajectory's `info.model` block. `rig info` prints only whether `RIG_MODEL` is configured and never prints the key.
- Model errors and submissions are passed through `redact_secret(text, Some(&api_key))`, which replaces every occurrence of the key with `<redacted>`. Authorization headers are set on the request and never logged.
- Observation messages redact the command, output, and exception info with the API key, then truncate to 10,000 bytes on a UTF-8 boundary. Offloaded files receive the already-redacted output and its 1 MiB cap. `Agent` calls `Model::redact` on each completed command output before offloading and before building observation messages.
- `TrajectoryWriter` serializes the model config through `serialize_info`, which carries `<redacted>` for the key. `Agent::serialize` recursively replaces every occurrence of the API key value with `<redacted>` in every string value stored in `trajectory.json`, including assistant message content, tool call arguments, raw response JSON in `extra`, submissions, and stored errors. The key never enters the child environment under `RIG_API_KEY` or `RIG_API_KEY_FILE`, and `format_observation_messages` redacts it from tool output.
- `CommandCode-Session-Id` is a per-conversation prompt-cache identifier, not a credential; it is sent only on model requests and recorded as `info.model.session_id` in the trajectory.
- Rendered user prompts are redacted through `Model::redact` before entering messages in both single-run and session turns.

Environment and command isolation:

- `child_env` removes `RIG_API_KEY` and `RIG_API_KEY_FILE` from inherited values and overrides, and removes any base or override value containing the supplied secret. `EnvConfig` carries an optional `secret`, `roles::build_agent` sets it to the API key, and `LocalEnvironment::execute` passes `self.config.secret.as_deref()` into `child_env`.
- Every command has an effective timeout no lower than 1 second, clamped to the remaining wall time. The timeout stays armed until the pipe readers finish, then the watchdog sends `SIGKILL` to the child's process group; `setsid()` in `pre_exec` puts the child and its descendants in that group. The parent still waits for reader threads to drain remaining pipe data.
- Child output is read with a 1,048,576-byte cap per stream and a combined cap on a UTF-8 boundary. Offload files hold at most 1 MiB. Observation messages keep 10,000 bytes and include the path of any offloaded output.
- The HTTP client uses ureq with rustls certificate verification at its default. Responses are read through `with_config().limit(max_response_bytes as u64)`; an oversized body is fatal without retry. The request timeout and connect timeout are both the clamped effective timeout.
- JSON is written with serde and serde_json. Observation headers are written by `header_text` with TOML-escaped strings. Ledger and observation rewrites use temp-file-and-rename or locked append.

Negative paths and validation:

- Missing model, API base, or key fails before any HTTP request and names the missing variable. A cost limit without both price variables fails at config load naming `RIG_INPUT_COST_PER_MTOK` or `RIG_OUTPUT_COST_PER_MTOK`.
- HTTP failures follow the failure table above. Malformed ledger lines or unknown schemas fail reads and `rig ledger check`; `rig mark` refuses and appends nothing.
- A rejected workflow transition exits 2, appends nothing, and prints the allowed next move. Unknown observation targets, unknown header fields, wrong versions, and missing target files fail validation naming the path or value. Missing harness files error naming the path. Role traversal fails before any file open.

At-rest handling and deletion:

- Conversation data, trajectories, ledger marks, and observations stay unencrypted at rest on the owner's local host. `decision-4` records this single-owner host assumption, retention, deletion paths, and key rotation at process start.
- Delete a run directory or `.rig/runs/` to remove trajectories and offloaded outputs. Delete `.rig/ledger.jsonl` after task closure only by the owner's choice. Resolve observations with `--archive` or delete the observation file to remove it. `.rig/loops/` is kept by the owner and deleted with the project `.rig` directory. `observations/local/` is listed in `.gitignore` as `/observations/local/`; `rig observe check` reports any local entry tracked in git or present in HEAD.
- Rotation procedure: export a new `RIG_API_KEY` or update the key file, then start a new `rig run` or `rig role`. The running process keeps the key read at its start.

## Role cards, overrides, and orchestration

Twelve role files ship in `harness/agents/`: `docs-reviewer`, `implementer`, `performance-reviewer`, `plan-critic`, `planner`, `review-coordinator`, `scout`, `security-reviewer`, `spec-reviewer`, `taste-reviewer`, `test-reviewer`, `uiux-reviewer`. The implementer is the only editing role; `spec-reviewer` owns S1-S6, `security-reviewer` owns S7, and `performance-reviewer` owns S8; `review-coordinator` consolidates reports without a verdict. Reviewer read-only behavior stays a prompt-level instruction, not tool-layer permission enforcement (see Rejected options).

Loader capability is broader than shipped-card policy: `harness::load_role` accepts optional `model` and `allowed_subagents` and defaults a non-explicit `max_turns` to 20, while all twelve shipped cards are model-less, omit `allowed_subagents`, and carry explicit positive budgets.

Override paths:

- Native `Agent` model resolution in `src/subagent.rs` `prepare` is role card `model:`, then request `model`, then parent model.
- For an explicit native role ceiling, the effective request is `request.unwrap_or(role_ceiling).min(role_ceiling)`: lower requests work and higher requests clamp. A role without an explicit ceiling keeps its existing request/default raise path. Parent cost and timeout limits are unchanged.
- After a native clamp, the orchestrator manually reports the requested and effective budgets in the run's report; the runtime does not automatically log the clamp.
- `rig role --model` wins over the card model in `src/roles.rs` `run_role` (`args.model.or_else(|| spec.model)`). `rig role --max-turns` is deliberately an unclamped CLI override that wins over the card value (`args.max_turns.or(Some(spec.max_turns))`); callers are instructed to pass it at or below an explicit ceiling. The CLI does not clamp or reject an increase.
- Fallback relaunches the same role with an explicit different model when model-less; a pinned-model role uses a fresh `rig role --model <model>` because native role-pin precedence remains. Every substitution is reported as a defect, and no separate fallback role exists.

Orchestration is direct native `Agent` calls and background `rig role` shell jobs, with no saved workflow or script scheduler. The workflow ledger stays the per-project `.rig/ledger.jsonl` written under `flock` with schema 1 and schema 2 records, and harness assets stay versioned (`version: 1`) and read in place from `RIG_HOME`. The harness keeps exactly 18 playbooks and five skills.

## Port map from the agent-state pi rig

| agent-state source | rig v1 destination | Notes |
|---|---|---|
| `pi/AGENTS.md` | `harness/contract.md` | Ported with `version: 1` front matter, `{{RIG_HOME}}` tokens, and rig tool and CLI names. |
| `.rig/playbooks/*.md` (18 files) | `harness/playbooks/*.md` | 18 playbooks, each `version: 1`, native `Agent` tool and `rig role` replace the pi Agent tool, `rig mark`/`rig next` replace riglog, `{{RIG_HOME}}` replaces the host token. |
| `pi/agents/*.md` (12 files) | `harness/agents/*.md` (12 files) | Twelve source role files map to twelve rig role files: `docs-reviewer`, `implementer`, `performance-reviewer`, `plan-critic`, `planner`, `review-coordinator`, `scout`, `security-reviewer`, `spec-reviewer`, `taste-reviewer`, `test-reviewer`, `uiux-reviewer`; `version: 1`, description, explicit positive `max_turns`, no `model`, no `allowed_subagents`. |
| `pi/skills/` | `harness/skills/<name>/SKILL.md` | Five skills ported: `agentic-system-design`, `instruction-craft`, `project-knowledge`, `grilling`, `verify-app`. `apple-design`, `browser-sessions`, and `agent-state` are excluded. |
| `tools/riglog.py` | `src/workflow.rs` and `rig mark`, `rig next`, `rig graph`, `rig check-plan`, `rig ledger check` | Per-project `.rig/ledger.jsonl` under `flock` with schema 1 and schema 2 records; TASK-17 ports the agent-state TASK-79/80/83 scope locks and focused budgets as schema 2 with `Host: rig` plan declarations while schema 1 stays compatible. |
| `tools/observe.py` | `src/observe.rs` and `rig observe new`, `list`, `brief`, `check`, `resolve` | `observations/` store with TOML `version = 1`; local store `observations/local/`; archive destinations `observations/archive/` and `observations/local/archive/`. |
| `tools/state.py` | out of scope in v1 | It syncs rendered pi files and has no counterpart in a standalone Rust harness. |
| `tools/workspace.py` | out of scope in v1 | Worktrees use plain git; the plan lint accepts `isolation` values `shared`, `worktree`, `workspace` without creating them. |

Installer and interactive mode defaults are recorded in `decision-7` (`backlog/decisions/decision-7 - Add-one-command-install-and-interactive-rig-mode.md`). Reasoning effort and prompt cache defaults are recorded in `decision-8` (`backlog/decisions/decision-8 - Add-reasoning-effort-and-prompt-cache-support.md`).

## Rejected options

| Option | Reason rejected |
|---|---|
| pi rendering and pi extensions as the runtime | Rig is its own harness with its own CLI, loop, and environment; it adds no dependency on pi. `decision-1`. |
| Python mini-swe-agent shell-out | Adds a Python runtime and breaks the native Rust goal. The design keeps mini-swe-agent's linear message list, one bash tool, independent subprocess actions, exception-driven exit flow, and every-step trajectory while implementing them in Rust. `decision-1`. |
| Async HTTP stack | The loop is synchronous and single-threaded; no measured concurrency need exists. `ureq` with rustls serves one HTTPS JSON request path. |
| Host-global XDG ledger | A ledger outside the project hides the audit trail from the repository. `.rig/ledger.jsonl` stays in the project with `RIG_LEDGER` as the override. `decision-3`. |
| `chrono` for timestamps | `chrono` was rejected after OSV reported RUSTSEC-2026-0543 (unmaintained); `time` 0.3.55 with `formatting` and `parsing` covers UTC timestamps and dates. |
| Multiple owners for limits | One `Limits` value is produced by `Config::load` and passed by clone into `ModelConfig`, `EnvConfig`, `AgentConfig`, and roles. |
| Model response body without a cap | A capped read with a 4 MiB default prevents unbounded memory use; oversized bodies are fatal `ModelError` with no retry. |
| Tool-layer read-only enforcement for reviewer roles | Out of scope; reviewer roles instruct read-only behavior in their prompts, and the shell keeps owner privileges. |
| External compaction binary or manual `/compact` | Compaction is a pure in-process engine (`src/compact.rs`) with no new dependency and no manual command; `decision-5`. |
| Shelling `rig role` for subagents | Process overhead and no live steering, result lookup, or submit gate; native in-process `SubagentManager` with a fixed worker pool; `decision-6`. |
| Async runtime for subagents | A fixed std worker pool of `RIG_MAX_SUBAGENTS` threads with a bounded FIFO queue bounds concurrency and memory without a new dependency. |
| Local response cache | The provider owns the prompt cache; rig sends one stable session id per conversation and prices cached tokens rather than storing responses. `decision-8`. |
| CLI flag for reasoning effort | `RIG_REASONING_EFFORT` covers `run`, `role`, `chat`, and subagents from one place without a new flag surface. `decision-8`. |
| TASK-84/Vibe renderer port and a Host: vibe declaration | TASK-17 keeps the native Rust rig as its own host; the owner selected `Host: rig`, and the Vibe renderer port is separate out-of-scope work. `decision-10`. |
| Serial task splitting | The owner selected one large TASK-17 with parallel units instead of splitting the port into serial tasks. `decision-10`. |
| A new sha2 crate or custom SHA-256 code | Scope hashes use the direct exact dependency `ring = "=0.17.14"` already in the lockfile; custom crypto is forbidden and a new hash package was rejected by the owner. `decision-10`. |
| Embedded sensitive list or sidecar scope file | Focused sensitive paths come from the exact `## Sensitive paths` section through the existing harness resolver, and the scope hash lives in the ledger record itself; an embedded list duplicates the owner-read source and a sidecar file creates a second scope authority. `decision-10`. |
| Host-enforcement claims, history migration, baseline-aware Done-when, repo-wide formatting, and the unrelated subagent flake | Actual host budget enforcement is UNVERIFIED on this transport; schema 2 ships with no history migration; AC10 keeps the strict full-suite gate; and unrelated drift stays out of the diff. `decision-10`. |

## Gaps and out of scope

Out of scope for v1, from the TASK-1 plan:

- Sandbox or container isolation, filesystem permission policy, and network policy. The process runs as the owner in the project cwd.
- MCP tools, browser automation, web search, and UI skills (`apple-design`, `browser-sessions`).
- Loop continuation (Ralph-style reinjection). Context compaction is implemented (`src/compact.rs`); a provider context-window error still surfaces as `ModelError` with no overflow retry beyond the explicit compaction failure path.
- Scheduled subagents, workflow scripting, `@agent` mentions, cross-extension RPC, UI views, persistent subagent memory, and worktree or container isolation for subagents.
- Workspace manager and `tools/state.py` port. `isolation=worktree` and `isolation=workspace` are plan labels; rig does not create worktrees or workspaces.
- Remote git operations and automatic commits. The workflow `commit` phase is a ledger mark; commit messages and git commands are the model's or owner's.
- Windows support. `env.rs` uses Unix `setsid`, `libc::kill`, `/bin/sh`, and `src/workflow.rs` uses `libc::flock`.
- Encryption at rest. Files are plaintext on the single-owner host per `decision-4`.

Focused TASK-6 exclusions, stated here and in [knowledge.md](knowledge.md), with TASK-17's named exceptions: pi rendering and include compilation, saved JavaScript workflows, the workspace manager, a host-global ledger, MCP, browser tools, extensions, pi-only skills, new dependencies (TASK-17 adds the direct exact `ring = "=0.17.14"` dependency), history migration (still excluded; schema 2 has none), stored-mark Mermaid history, a `marks` JSON field, plan-unit graph output, `core-rules.md`, broad core-rule folding, unrelated drift, and TASK-7 reset-authority changes. Reset and destructive-git authority is unchanged and still requires the owner's explicit go-ahead per `harness/contract.md`; the separate reset-authority contradiction between `harness/contract.md` and `harness/playbooks/loop.md` is tracked as TASK-7, and TASK-6 does not fix it. Store versions, retention, trust boundaries, at-rest handling, and prompt-only read-only limitations are unchanged.

Known gaps in the v1 code:

- `RIG_MAX_STEPS` accepts 0 without a minimum check; a run with 0 reaches `LimitsExceeded` before the first query. `RIG_TIME_LIMIT_SECS` 0 disables the wall-time check.
- `TrajectoryWriter` saves mid-run with `exit_status` and `submission` set to `""`; only terminal saves carry the final values.
- No `init.sh` convention, feature list with `passes`, or browser verification exists, as recorded in [harness-engineering.md](harness-engineering.md).
- Parallel background subagent spend may exceed the parent cost cap until completion roll-up; the cap is checked at the next loop top.
- Compaction caps the model request context to the summary plus the kept suffix while raw messages grow linearly for audit (`decision-5`).

TASK-17 UNVERIFIED boundaries (`decision-10`): actual host budget enforcement, cross-model refutation (the current spawn transport has no model argument), live speedup, and symlink or case-insensitive filesystem aliases in focused sensitive matching. Advisory evidence for the ring pin is accepted from the orchestrator web result at https://rustsec.org/advisories/RUSTSEC-2025-0009.html (CVE-2025-4432 fixed in 0.17.12 and later; locked direct version 0.17.14); independent reviewer refetch is UNVERIFIED.
