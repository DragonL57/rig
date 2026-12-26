# Rig knowledge

Rig is a standalone Rust agent harness. It drives an OpenAI-compatible chat model through bash and subagent tool calls in a project directory, compacts long sessions automatically, and persists the run. Its modules are described in [design.md](design.md); the external harness-engineering sources are in [harness-engineering.md](harness-engineering.md).

## Layout

- `src/`: Rust modules (`main`, `cli`, `roles`, `interactive`, `config`, `harness`, `agent`, `model`, `env`, `compact`, `subagent`, `transcript`, `workflow`, `observe`, `message`, `render`, `error`).
- `install.sh`: one-command installer for the release tarball and harness assets.
- `.github/workflows/release.yml`: release build and publish workflow for `v*` tags.
- `harness/`: contract, `HARNESS.md`, `templates/task.md`, 18 playbooks in `playbooks/`, 12 role definitions in `agents/`, 5 skills in `skills/`.
- `tests/`: integration tests and shared helpers under `tests/support/`.
- `backlog/`: Backlog task files, decisions, and docs; the Backlog CLI owns writes, with the documented decision-body exception in `harness/playbooks/docs.md`.
- `docs/`: `design.md`, `harness-engineering.md`, `knowledge.md`.
- `.rig/ledger.jsonl`, `.rig/runs/`, `.rig/loops/`: per-project runtime stores.
- `observations/`: observation store; `observations/local/` stays untracked.

## Install

Install with one command:

```sh
curl -fsSL https://raw.githubusercontent.com/DragonL57/rig/main/install.sh | sh
```

The installer detects Linux or macOS on x86_64 or aarch64 and fetches two release assets from `<RIG_DOWNLOAD_BASE>/<tag>/`: `rig-<version>-<target>.tar.gz` and `SHA256SUMS`. Each tarball contains `rig` and `harness/` under a top-level `rig-<version>-<target>/` directory. `SHA256SUMS` has one `<sha256>  <asset>` line per tarball, and the installer verifies only the selected asset line before extracting. `RIG_VERSION` defaults to `latest`, which follows the fixed `https://github.com/DragonL57/rig/releases/latest` URL to a `v<version>` tag; `RIG_DOWNLOAD_BASE` defaults to `https://github.com/DragonL57/rig/releases/download` and must start with `https://` or `file://`.

The four targets are `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, `x86_64-apple-darwin`, and `aarch64-apple-darwin`. `RIG_INSTALL_DIR` defaults to `$HOME/.local`; the installer writes the binary to `$RIG_INSTALL_DIR/bin/rig` and the harness assets to `$RIG_INSTALL_DIR/share/rig/harness`, then prints both installed paths. It adds `$RIG_INSTALL_DIR/bin` to `PATH` by appending one `# rig` marker and one PATH line to one shell config file when the line is absent: zsh uses `$HOME/.zshrc`, fish uses `$HOME/.config/fish/config.fish` with `fish_add_path`, all other shells use `$HOME/.bashrc` when it exists else `$HOME/.profile`. After editing a shell config it prints the edited file and a `source <file>` next step, and a re-install whose PATH line is already present prints `PATH entry already in <config_file>`; when the bin dir is already on `PATH` it prints `PATH already contains <dir>`. `RIG_NO_MODIFY_PATH=1` skips the edit and prints the PATH line for the detected shell (`export ...` or `fish_add_path ...`).

## Build and test

Build and test commands live in [README.md](../README.md). `rust-toolchain.toml` pins Rust 1.101.0; the release binary is `target/release/rig`.

## Configuration variables and defaults

`Config::from_map` resolves from an environment map plus the current executable directory; `Config::load` reads `std::env::vars()` and calls it. Empty or whitespace environment values count as unset. A CLI flag overrides the matching environment variable.

| Variable | Flag override | Default | Rule |
|---|---|---|---|
| `RIG_MODEL` | `--model`; role front matter `model` | none | Required; missing fails naming `RIG_MODEL`; `--model` wins over the role `model` when given |
| `RIG_API_BASE` | `--api-base` | none | Required; trailing `/` trimmed; must start `https://` or `http://` |
| `RIG_API_KEY` | `--api-key-file` | none | Read once; `--api-key-file` overrides it and `RIG_API_KEY_FILE`; when no flag is given it takes precedence over `RIG_API_KEY_FILE` |
| `RIG_API_KEY_FILE` | `--api-key-file` | none | Read once as UTF-8, trimmed; `--api-key-file` overrides it and `RIG_API_KEY`; missing or empty fails naming the path |
| `RIG_MAX_STEPS` | `--max-steps`; role `--max-turns` or role `max_turns` | 100 | Non-negative integer; `rig role` uses `--max-turns` (which wins over role front matter), or role `max_turns` (default 20) |
| `RIG_TIME_LIMIT_SECS` | `--time-limit` | 3600 | Non-negative integer; `--time-limit` overrides the env value; 0 disables wall-time checks |
| `RIG_COMMAND_TIMEOUT_SECS` | none | 120 | Integer above 0 |
| `RIG_REQUEST_TIMEOUT_SECS` | none | 120 | Integer above 0 |
| `RIG_MAX_OUTPUT_TOKENS` | none | 4096 | Non-negative integer |
| `RIG_MAX_RESPONSE_BYTES` | none | 4194304 | Non-negative integer; an oversized body is a fatal `ModelError` with no retry |
| `RIG_RETRIES` | none | 3 | Non-negative integer |
| `RIG_RETRY_BASE_MS` | none | 1000 | Non-negative integer |
| `RIG_KEEP_RUNS` | none | 20 | Non-negative integer |
| `RIG_CONTEXT_WINDOW_TOKENS` | none | 200000 | Non-negative integer; 0 disables compaction and skips window/reserve/keep validation |
| `RIG_COMPACT_RESERVE_TOKENS` | none | 16384 | Non-negative integer; compaction triggers when estimated tokens exceed window minus reserve |
| `RIG_COMPACT_KEEP_TOKENS` | none | 20000 | Integer above 0 when compaction is enabled; kept suffix budget |
| `RIG_COMPACT_MODEL` | none | none | Optional model id for summarization; blank counts as unset |
| `RIG_MAX_SUBAGENTS` | none | 8 | Integer 1..=32; fixed background worker pool size; FIFO queue cap is four times this value |
| `RIG_SUBAGENT_DEPTH` | none | 2 | Integer 1..=32; root depth is 0 and a spawn is allowed when parent depth is below the cap |
| `RIG_INPUT_COST_PER_MTOK` | none | none | Finite non-negative number |
| `RIG_OUTPUT_COST_PER_MTOK` | none | none | Finite non-negative number |
| `RIG_CACHE_READ_COST_PER_MTOK` | none | none | Optional finite non-negative number; cached prompt tokens are billed at this price and default to `RIG_INPUT_COST_PER_MTOK` when unset |
| `RIG_REASONING_EFFORT` | none | none | Optional; blank counts as unset; trimmed and lowercased value must be `off`, `low`, `medium`, `high`, `xhigh`, or `max`; sent as `reasoning_effort` on query and summarize requests |
| `RIG_COST_LIMIT` | `--cost-limit` | none | Finite number above 0; requires both price variables and fails naming `RIG_INPUT_COST_PER_MTOK` or `RIG_OUTPUT_COST_PER_MTOK` when one is missing |
| `RIG_HOME` | none | Resolved at runtime by `harness::resolve_home_with` in order `RIG_HOME`, `<exe_dir>/../share/rig/harness`, `<exe_dir>/../../harness`, `$XDG_DATA_HOME/rig/harness` or `$HOME/.local/share/rig/harness`, then `<repo>/harness` from `CARGO_MANIFEST_DIR` (`harness::default_home()`), always tried last | When `RIG_HOME` is set it must be a directory and errors name `RIG_HOME` and the path; when no candidate exists the error names the tried paths; `Config::from_map` passes the map values for `RIG_HOME`, `XDG_DATA_HOME`, and `HOME` plus the executable directory; `harness::resolve_home_from_env` reads `RIG_HOME`, `XDG_DATA_HOME`, and `HOME`, and there is no public `resolve_home` wrapper |
| `RIG_LEDGER` | none | `<cwd>/.rig/ledger.jsonl` | Path; relative resolved against `cwd` by `workflow::ledger_path` |
| `RIG_VERSION` | none | `latest` | Installer variable read by `install.sh`, not `Config`; release tag to install; `0.1.0` and `v0.1.0` both select tag `v0.1.0`; must match `^[A-Za-z0-9._-]+$`; `latest` follows the fixed `https://github.com/DragonL57/rig/releases/latest` URL |
| `RIG_INSTALL_DIR` | none | `$HOME/.local` | Installer variable, not `Config`; install prefix; writes `$RIG_INSTALL_DIR/bin/rig` and `$RIG_INSTALL_DIR/share/rig/harness` |
| `RIG_DOWNLOAD_BASE` | none | `https://github.com/DragonL57/rig/releases/download` | Installer variable, not `Config`; base URL for `<tag>/<asset>` and `<tag>/SHA256SUMS`; must start with `https://` or `file://` |
| `RIG_NO_MODIFY_PATH` | none | unset | Installer variable, not `Config`; set to 1 to skip the shell config PATH edit and print the path line |

`Config` does not carry a ledger path; `workflow::ledger_path(cwd)` is the single resolver. `RIG_VERSION`, `RIG_INSTALL_DIR`, `RIG_DOWNLOAD_BASE`, and `RIG_NO_MODIFY_PATH` are read by `install.sh`, not by `Config`.

Exit statuses from `RunOutcome`: `Submitted`, `LimitsExceeded`, `TimeExceeded`, `RepeatedFormatError`, `ModelError`, `EnvError`, `Cancelled`.

## Stores and paths

- Ledger: `<cwd>/.rig/ledger.jsonl` (or `RIG_LEDGER`), JSON lines with `schema: 1` or `schema: 2`, written under `flock` by `rig mark`. Schema 2 requires `scope` as exactly 64 lowercase hex characters and adds optional `resume` and `terminal` fields (each present only as `true`); schema 1 rejects those keys and keeps byte and behavior compatibility. There is no history migration.
- Loop trail: `<cwd>/.rig/loops/<slug>.tsv`, untracked (`/.rig/loops/` in `.gitignore`), owned by `harness/playbooks/loop.md`, kept by the owner, and deleted with the project's `.rig` directory.
- Trajectory: `<cwd>/.rig/runs/<YYYYMMDDTHHMMSSZ>-<slug>-<pid>/trajectory.json` (or `--output <path>`), JSON with `trajectory_format: "rig-1.2"`, saved after every step. Every string in the stored JSON has occurrences of the API key replaced with `<redacted>`. Offloaded outputs go to `<trajectory parent>/outputs/step-<step>-<index>.txt`. Run directories are pruned to `RIG_KEEP_RUNS` (default 20) and gitignored as `/.rig/runs/`. Top-level `compactions` records each compaction (`first_kept_index`, `summarized_end_index`, `tokens_before`, `summary`, `usage`, `cost_usd`, `model`, `prompt_version`, `split_turn`); `info.stats` adds `compactions`, `compaction_cost_usd`, `subagent_calls`, `subagent_steps`, `subagent_cost_usd`, `prompt_tokens`, `completion_tokens`, and `cached_tokens`; `info.model` includes `session_id`, the `CommandCode-Session-Id` sent on requests. A malformed `usage` (non-object `prompt_tokens_details`, non-integer or negative `cached_tokens`, or `cached_tokens > prompt_tokens`) is a format error and counts toward `RepeatedFormatError`. Raw `messages` stay complete; the model sees the summary plus the kept suffix. An interactive session uses one run directory `<utc>-interactive-<pid>` (UTC timestamp `YYYYMMDDTHHMMSSZ`) and overwrites `trajectory.json` each turn with the full session; `info.stats.model_calls` is cumulative across turns.
- Model history: assistant `reasoning_content` is accepted only as a string or null. Strings, including empty strings, are stored and replayed on later Chat Completions requests; missing or null values stay absent, and other types produce a format error naming `reasoning_content`. Per-message fallback, trailing-window, and keep-budget estimates add `ceil_div4` of its character count without increasing a provider usage baseline. Kept-message projection preserves it, and trajectory and inherited-subagent copies apply the existing redactor. Pre-change message JSON without the field deserializes with `None` and re-serializes with it absent.
- Subagent files: `<run-dir>/subagents/<agent-id>/trajectory.json` (child Agent) and `<run-dir>/subagents/<agent-id>/result.json` (`agent_id`, `name`, `role`, `description`, `exit_status`, `submission`, `steps`, `cost_usd`, `trajectory`, with `trajectory: null` when a queued child was cancelled before launch). Agent ids are `<role>-<n>` with one run-wide monotonic counter; optional names are unique across the run.
- Role result: `<run-dir>/result.json` with fields `role`, `exit_status`, `submission`, `steps`, `cost_usd`, `prompt_tokens`, `cached_tokens`, `trajectory`; copied to `--out <path>` when given.
- Compaction settings and subagent limits live in `Limits` (`src/config.rs`); the compaction engine is `src/compact.rs` and the subagent manager is `src/subagent.rs`. A summarization failure ends the run with `ModelError` and content `compaction failed: ...`. Parallel background subagent spend may exceed the parent cost cap until completion roll-up; the cap is checked at the next loop top. The parent cost cap is a snapshot passed to each child at spawn, so parallel background children can spend past it before their deltas roll up.
- Observations: `<cwd>/observations/<YYYYMMDDTHHMMSSZ>-<slug>.md` with TOML `+++` header `version = 1`; local entries under `observations/local/`; archive destinations `observations/archive/` and `observations/local/archive/`; due review at 10 open entries or 14 days. `.gitignore` lists `/observations/local/`. `new_observation` caps generated slugs at 60 characters; accepted names from elsewhere are not length-limited.
- Task files: `<cwd>/backlog/tasks/*.md` with frontmatter `id: TASK-N`, `## Implementation Plan`, `### Graph`, and `Done when:`. `workflow` reads these files; the Backlog CLI owns them.
- Harness assets: `<repo>/harness/` or `RIG_HOME`, with runtime resolution by `harness::resolve_home_with`; `resolve_home_with` always tries `default_home()` as the last candidate, `resolve_home_from_env` reads `RIG_HOME`, `XDG_DATA_HOME`, and `HOME`, and there is no public `resolve_home` wrapper; `contract.md`, `HARNESS.md`, `templates/task.md`, `playbooks/`, `agents/`, `skills/`.

## CLI commands

Global option `--cwd <path>`; default is the current directory. Clap usage errors print usage on stderr and exit 2 before any subcommand runs, separate from `RigError` exit codes. `RigError::exit_code()` returns 2 for `Workflow` errors and 1 for everything else. `rig --help` lists a description for every subcommand and an `after_help` line naming bare-`rig` behavior: terminal stdin starts a session, piped stdin runs one task, and `rig chat` starts the session explicitly.

| Command | Flags and arguments | Output | Exit codes |
|---|---|---|---|
| `rig` (no subcommand) | global `--cwd <path>` only | Terminal stdin: starts a session with the same per-turn output as `rig chat`. Piped stdin: runs one task from stdin like `rig run --task <text>` and prints the `rig run` fields. Empty piped stdin errors naming `rig run --task`. | 0 when `Submitted` or every session turn submitted; 1 otherwise or on empty piped stdin |
| `rig run` | `--task <text>`, optional `--task-id <id>`, `--output <path>`, `--model <m>`, `--api-base <url>`, `--api-key-file <path>`, `--max-steps <n>`, `--time-limit <secs>`, `--cost-limit <usd>` | `exit: <status>`, `submission:` line when non-empty, `steps:`, `cost_usd: %.6`, `cache_hit: <pct>% (<cached>/<prompt> prompt tokens)` when prompt tokens are nonzero, `trajectory: <path>` | 0 when `Submitted`, 1 otherwise |
| `rig role` | positional `<name>`, `--brief <path or ->`, optional `--out <path>`, `--task-id <id>`, `--model <m>`, `--api-base <url>`, `--api-key-file <path>`, `--max-turns <n>`, `--time-limit <secs>`, `--cost-limit <usd>`, `--output <path>` | `role:`, `exit:`, `steps:`, `cost_usd: %.6`, `cache_hit: <pct>% (<cached>/<prompt> prompt tokens)` when prompt tokens are nonzero, `trajectory:` | 0 when `Submitted`, 1 otherwise |
| `rig chat` | `--model <m>`, `--api-base <url>`, `--api-key-file <path>`, `--max-steps <n>`, `--time-limit <secs>`, `--cost-limit <usd>`, `--output <path>` (same as `rig run` minus `--task` and `--task-id`) | Starts the session even when stdin is not a terminal; per turn a live transcript (described below) then a full rule and `Run info:` label before `exit: <status>`, `submission:` when non-empty with continuation lines indented two spaces, `steps:`, `cost_usd: %.6` session total, `cache_hit: <pct>% (<cached>/<prompt> prompt tokens)` cumulative session hit rate when prompt tokens are nonzero, `trajectory: <path>` | 0 when every turn ends `Submitted`; 1 otherwise or when a turn errors |
| `rig mark` | positional `<phase>`, `--task <TASK-N>`, optional `--status <ok or fail>`, `--note <text>`, `--skip <phases>`, `--lock-scope`, `--resume`, `--terminal` | The appended record as one JSON line | 0 success; 2 workflow rejection or error |
| `rig next` | `--task <TASK-N>`, optional `--json` | Text line or JSON `NextPayload` with skip-serialized `scoped`, `corrections`, `resume`, and `terminal` on scoped tasks (absent in legacy JSON); step 1 or 2 plan gate failures print to stderr | 0; 1 when the plan gate fails; 2 workflow error |
| `rig graph` | `--task <TASK-N>`, optional `--json` | Mermaid `flowchart LR` text or JSON `{task, nodes, edges, mermaid}` | 0; 2 workflow error |
| `rig check-plan` | positional `<TASK-N>` | `TASK-N: plan gate passes` or problems on stderr | 0 pass; 1 problems; 2 workflow error |
| `rig ledger check` | none | `ledger ok: <N> records at <path>` or problems on stderr | 0 ok; 1 problems; 2 workflow error |
| `rig observe new` | `--kind`, `--title`, `--target <type:name>` (repeatable, required), `--body-file <path or ->`, optional `--task`, `--session`, `--commit`, `--local`; body from stdin when `--body-file` is omitted | Path relative to `cwd` | 0; 1 observe error |
| `rig observe list` | optional `--open`, `--target <type:name>` | One line per entry: `status date targets title (path)`, with unreadable entries reported per file on stderr | 0 when all entries are readable; 1 when an unreadable entry exists; 2 when files exist and none are readable |
| `rig observe brief` | none | `observations: <N> open, <N> parked, <N> unreadable; review due: <yes or no>`, with unreadable entries reported per file on stderr | 0; 1 when unreadable entries exist; 2 when the scan is broken (files exist, none readable) |
| `rig observe check` | none | `observations ok: <N> files` or problems on stderr | 0 ok; 1 problems or missing directory |
| `rig observe resolve` | positional `<key>`, `--status <status>`, optional `--note`, `--commit`, `--until`, `--archive` | Destination path relative to `cwd` | 0; 1 observe error |
| `rig info` | none | `rig <version>`, harness home, ledger path, `model: configured` or `unconfigured` from `RIG_MODEL` | 0; 1 config/IO error |

Interactive sessions in `rig` (terminal) and `rig chat` print the banner `rig interactive session (one line is one task); /help for commands, /exit to quit`. Terminal mode prints the `rig> ` prompt and `working...` before each turn; piped mode suppresses the prompt and per-turn start line. Session commands: `/help` lists `/help`, `/clear`, `/exit`, and `/quit`; `/clear` calls `reset_session`, which cancels and joins pending children while keeping workers alive, restores the system message, clears compaction and stats, keeps the session run directory and trajectory path, and prints `session cleared`; `/exit` and `/quit` end the session; EOF ends the session, and `/exit` or EOF cancels pending children and shuts down subagent workers through `close_session`. In session mode a `Submitted` turn does not wait for pending background subagents; they keep running and their results arrive on a later turn. Rendered user prompts are redacted through the model before entering messages in both single-run and session turns. Blank lines are skipped, and an unknown slash command prints `unknown command <name>; /help lists commands` and keeps the session open. Input is read as bytes and decoded with `String::from_utf8_lossy`; a line containing invalid UTF-8 prints `rig: input contained invalid UTF-8 at byte <offset> (0x<hex>); invalid bytes replaced` to stderr (0-based offset of the first invalid byte in the raw line) and runs as a task without ending the session, while real read errors still end it with `cannot read stdin`. In session mode each turn prints a live transcript before the stats block: per assistant step a rule line (terminal width via `libc::ioctl`, 80 columns when piped; bright-green U+2500 when colored and ASCII hyphens when plain), a `rig (step N, $cost):` header (the name, step number, and cost are bold red and the punctuation is red when stdout is a terminal, plain when piped; step numbers are per-turn and cost is session-cumulative at six decimals), the assistant text, one blank line before actions when prose is present, and one line per action (`$ <command>` for bash, `Agent(<type>) <description>`, `get_subagent_result(<id>)`, `steer_subagent(<id>)`), then one `Observation:` block per executed action, with the label in bold green and its colon plain when colored. A bash action paired with a bash result prints `<command>` around the redacted and sanitized source command, `<output>` around the 10,000-byte head-capped body, and `<returncode>N</returncode>` for every result, including zero and negative codes. Opening and closing tags sit on separate lines, empty output has adjacent opening and closing lines, and a missing trailing newline gains one structural newline before `</output>`. Elision (`[... N chars elided]`) and offload (`[full output: <path>]`) notes stay outside `<output>` in that order, `<returncode>` replaces the old conditional `[exit code: N]` line, and a nonempty `[exception: <info>]` note follows the return code. If the positional action is missing or non-bash, or the result is skipped or from a subagent, the legacy untagged rendering remains. The tags are human-readable boundaries rather than machine-parseable XML, and model-facing tool messages remain JSON. Background subagent results print under `Background:` with the same bold-green label and plain colon. In the interactive banner, only the `rig interactive session` segment uses the green section style and the rest stays plain; help command names and clear status use the same green section style. The `>` prompt and `working...` use bold yellow. Each turn ends with a full rule and a `Run info:` label before the stats fields; in colored sessions the stats field labels (`exit`, `submission`, `steps`, `cost_usd`, `cache_hit`, and `trajectory`) are bold green with plain colons. Multiline submission continuation lines gain two-space indentation. One-shot `print_outcome` and role output keep their existing bytes. Format-error feedback prints verbatim. Every printed string is redacted through the model and sanitized (ESC renders as the visible marker `^[`, `\n` and `\t` are kept, other control bytes are dropped). `rig run` and subagent children print no transcript.

Observation counts and rules: the brief due threshold is 10 open entries or an oldest open entry at least 14 days old (`DUE_COUNT = 10`, `DUE_DAYS = 14`). `observations` discovery lists direct `.md` files in `observations/` and `observations/local/`, skipping `readme.md` case-insensitively. `check` walks `observations/` recursively, validates every entry, and reports entries under `observations/local/` found by `git ls-files -z` or `git ls-tree -r -z --name-only HEAD`; git calls time out after 60 seconds; a non-git directory returns no tracked paths, and when git cannot be run the check reports a problem naming the failure.

Resolve rules: `--status open` reopens a parked entry and takes no other flags; `--status parked` needs `--until` and takes no note, commit, or archive; `--status done`, `--declined`, or `--superseded` needs `--note` and records `resolution` (with ` (commit <id>)` appended when `--commit` is given) and `resolved` set to the UTC date. A resolve key matches when it is a prefix of the file name, a prefix of the path relative to `cwd`, equal to the entry's bare slug, or equal to `<slug>.md`; more than one match fails naming the matches. Resolve writes the new content through a temp file and rename, moves the file to `observations/archive/` or `observations/local/archive/` when `--archive` is given, and removes the old file after a move.

## Workflow phases

The six current phases and their fixed metadata from `src/workflow.rs` (`LINEAR_PHASES`, `PHASE_TITLES`):

| Step | Phase | Title | Skippable on new marks | Status phase | Owning fail returns |
|---:|---|---|---|---|---|
| 1 | `plan` | Write the plan | no | no | none |
| 2 | `plan-review` | Review the plan | yes | yes | `plan` |
| 3 | `build` | Build units with tests first | no | no | none |
| 4 | `review` | Review | yes | yes | `build` |
| 5 | `verify` | Verify and stop | no | yes | `plan`, `build` |
| 6 | `commit` | Hand off and commit once | no | no | none |

The normal chain is `plan` -> `plan-review` -> `build` -> `review` -> `verify` -> `commit`, and `commit` has no successor. `stop` is a control phase outside the six graph nodes and outside the table above: it is legal after any phase except `commit`, is not legal as a second consecutive stop, and takes no `--skip`. Only `plan-review` and `review` are skippable on new marks, each as a single-phase skip with a non-empty `--note`: `plan` -> `build` with `--skip plan-review` and `build` -> `verify` with `--skip review`. Statuses `ok`/`fail` apply only to `plan-review`, `review`, and `verify`, except that a locked task or a `--lock-scope` mark also accepts a status on `build` (see [Schema 2 scope locks and focused budgets](#schema-2-scope-locks-and-focused-budgets)). On schema-1-only tasks, fail returns are exactly `plan-review` -> `plan`, `review` -> `build`, and `verify` -> `plan` or `build`; the verify branches are exactly `step 1 plan defect` and `step 3 build defect`, and after a fix the run reaches `verify` again through `review`. When the latest mark is a failed `plan-review` or `review` and that phase has at least two fail marks, `rig next` reports a stopped state (`plan-review must-fix cap reached` or `review must-fix cap reached`).

Mark rules in `validate_mark` and `mark_at`:

- The first mark is `plan` or `stop` with no note; any other phase as a first mark, including `commit`, requires a non-empty `--note` naming the task's recorded phase chain, and `--skip` is rejected on a first mark.
- A direct next phase takes no `--skip`; a skip names exactly the passed-over phase with a non-empty `--note`, stored in `skipped`.
- `--skip` is rejected from a stopped state, on a first mark, on `stop`, on a fail return, and while any `plan-review`, `review`, or `verify` fail return is unresolved. A fail return is unresolved from a `fail` mark until that same phase records without `fail`.
- Trailing `stop` marks read through to the marks before them: a stopped task resumes at the mark its pre-stop state reaches, and a stop after a fail cap keeps the cap's stopped payload and adds the stop note.
- A rejected mark exits 2, appends nothing, and prints the allowed next move; new marks name only the six current phases plus `stop`.

`rig next --task <TASK-N>` prints the next node and writes no ledger line. `rig graph --task <TASK-N> --json` emits `{task, nodes, edges, mermaid}` with exactly six nodes and five linear edges; the Mermaid output is a `flowchart LR` with the same six nodes and five edges. `reached` and `status` compare stored phase strings by exact equality with no legacy aliasing, so a legacy-only history leaves every current node `reached=false` and `status=null` and emits no reached class. The graph has no stored-mark history nodes, no `marks` JSON field, and no plan-unit output. The detailed mark rules live in `harness/playbooks/workflow.md`.

### Legacy compatibility

Stored schema-1 records remain readable for the eleven `LEDGER_PHASES` strings: the six current phases, the four legacy phases `proceed`, `invariants`, `dispatch`, `handoff`, and `stop`. New marks accept only the six current phases plus `stop` and reject the four legacy phases with `unknown phase '<name>'`. Stored legacy skip lists may name `plan-review`, `review`, `invariants`, and `dispatch` in legacy chain order, where the legacy chain is `plan`, `plan-review`, `proceed`, `invariants`, `dispatch`, `review`, `verify`, `handoff`, `commit`; new multi-phase or legacy skip lists are rejected. Legacy tails resume without skip: `proceed`, `invariants`, or `dispatch` to `build`, and `handoff` to `commit`. There is no history migration and no graph aliasing from legacy phases to current nodes.

### Schema 2 scope locks and focused budgets

Schema 2 requires `scope` on every schema-2 record as exactly 64 lowercase hex characters and adds optional `resume` and `terminal` fields (each present only as `true`). Schema 1 rejects each of those keys with a `<key> requires schema 2` problem, so schema-1-only tasks keep the legacy phases, per-phase caps, skips, verify branches, and stop read-through described above; legacy JSON also keeps the new `NextPayload` fields absent.

`rig mark plan-review --status ok --lock-scope` reruns the plan gate and stores a SHA-256 scope hash over the canonical Implementation Plan plus the AC numbers and text, computed with the direct exact dependency `ring = "=0.17.14"`. Canonicalization strips per-line trailing whitespace, drops trailing blank lines, and keeps one final newline; checkbox state, frontmatter, notes, and finalization state are excluded. Later marks and `rig next` recompute the hash and reject drift without appending, except `stop --terminal`.

One global correction budget of two fail marks spans `plan-review`, `build`, `review`, and `verify`, including pre-lock history. The second fail is recorded and stops `rig next`; later non-stop marks are rejected. On a locked task, fail returns for `build`, `review`, and `verify` go only to `build`, a post-lock `plan-review` fail is rejected, all skips are disabled, and `commit` is terminal. A generic locked `stop` resumes only with a new mark of the pending phase carrying `--resume` and a note of the form `Owner resume: <reason>`; terminal stops, cap stops, and `commit` cannot resume. `NextPayload` carries skip-serialized `scoped`, `corrections`, `resume`, and `terminal` fields on scoped tasks.

`rig check-plan` also reads the opening readiness card's `Host` and `Budget` lines. Host must be exactly `Host: rig`; any other value is a problem. Budget keys are exactly `mode`, `children`, `reviews`, `corrections`, `turns`, `minutes` in that order, with positive integer values compared and added as arbitrary-size decimals, so legacy huge `turns` values stay valid and graph sums do not overflow. Graph turns must fit Budget `turns`, and `children` must be at least `reviews` plus `corrections`. Focused mode requires one unit, `children<=4`, `reviews=2`, `corrections<=1`, `turns<=40`, `minutes<=30`, and no sensitive graph file. Standard mode and plans without the pair keep the legacy validation and never load the sensitive list.

Focused sensitive paths come from the exact `## Sensitive paths` section of `harness/HARNESS.md`, resolved through the existing `harness::resolve_home_from_env` resolver only after the other focused checks pass. Matching is lexical: empty segments and `.` drop, interior `..` resolves, and absolute, empty, or parent-escape paths are refused only in focused matching. A directory entry matches itself and its descendants. Symlink and case-insensitive filesystem aliases are UNVERIFIED limits. A missing, unreadable, malformed, or empty sensitive list is a named check-plan problem and never silently passes.

Focused dispatch is one non-sensitive behavior up to 400 lines with the main session as default, at most one implementer, no planning swarm, earned 1-4 child fan-out, plan and whole-diff spec reviews, one delta correction, no automatic tasks or upgrades, and notes-only closeout. Standard, security, owner-read, and Git gates remain. Actual host budget enforcement, cross-model refutation, and live speedup are UNVERIFIED.

## Roles and orchestration

Twelve role files ship in `harness/agents/`: `docs-reviewer`, `implementer`, `performance-reviewer`, `plan-critic`, `planner`, `review-coordinator`, `scout`, `security-reviewer`, `spec-reviewer`, `taste-reviewer`, `test-reviewer`, `uiux-reviewer`. The implementer is the only editing role; `spec-reviewer` owns S1-S6, `security-reviewer` owns S7, and `performance-reviewer` owns S8. Reviewer read-only behavior is a prompt-level instruction, not tool-layer permission enforcement.

Loader capability is broader than shipped-card policy. `harness::load_role` still accepts optional `model` and `allowed_subagents` and defaults a non-explicit `max_turns` to 20; all twelve shipped cards are model-less, omit `allowed_subagents`, and carry explicit positive `max_turns` budgets, so the shipped policy never uses those optional fields.

Override paths:

- A native `Agent` call resolves the model from the role card `model:`, then the request `model`, then the parent model.
- For an explicit native role ceiling, the effective request is `request.unwrap_or(role_ceiling).min(role_ceiling)` (`src/subagent.rs` `prepare`): lower requests work and higher requests clamp. A role without an explicit ceiling keeps its existing request/default raise path. Parent cost and timeout limits are unchanged.
- After a native clamp, the orchestrator manually reports the requested and effective budgets in the run's report; the runtime does not automatically log the clamp.
- `rig role --model` wins over the card model (`src/roles.rs` `run_role`). `rig role --max-turns` is deliberately an unclamped CLI override that wins over the card value; callers are instructed to pass it at or below an explicit ceiling. The CLI does not clamp or reject an increase.
- Fallback relaunches the same role with an explicit different model when the role is model-less; a pinned-model role uses a fresh `rig role --model <model>` because native role-pin precedence remains. Every substitution is reported as a defect, and no separate fallback role exists.

Orchestration is direct: native `Agent` calls and background `rig role` shell jobs, with no saved workflow or script scheduler. The workflow ledger stays the per-project `.rig/ledger.jsonl` written under `flock` with schema 1 and schema 2 records, and harness assets stay versioned (`version: 1`) and read in place from `RIG_HOME` with no rendering or sync. The harness keeps exactly 18 playbooks and five skills.

Focused TASK-6 exclusions in these docs, with TASK-17's named exceptions: pi rendering and include compilation, saved JavaScript workflows, the workspace manager, a host-global ledger, MCP, browser tools, extensions, pi-only skills, new dependencies (TASK-17 adds the direct exact `ring = "=0.17.14"` dependency for scope hashes), history migration (still excluded; schema 2 has none), stored-mark Mermaid history, a `marks` JSON field, plan-unit graph output, `core-rules.md`, broad core-rule folding, unrelated drift, and TASK-7 reset-authority changes. Reset and destructive-git authority is unchanged and still needs the owner's explicit go-ahead; the separate reset-authority contradiction between `harness/contract.md` and `harness/playbooks/loop.md` is tracked as TASK-7, and TASK-6 does not fix it.

## Harness asset layout and version rule

```text
harness/
  contract.md
  HARNESS.md
  templates/task.md
  playbooks/<name>.md        18 files
  agents/<name>.md           12 files
  skills/<name>/             5 skills, each with SKILL.md: agentic-system-design, instruction-craft, project-knowledge, grilling, verify-app
```

Every markdown asset starts with front matter carrying `version: 1`. `harness::contract`, `harness::task_template`, and `harness::load_role` reject a missing or other version and name the path. Contract and role bodies render `{{RIG_HOME}}`. Role front matter also carries `description`, optional `model`, `max_turns` (default 20 when not explicit), and optional `allowed_subagents` (`none` default, `all`, `*`, or a comma-separated role list); the loader accepts those optional fields, while all twelve shipped cards are model-less, omit `allowed_subagents`, and carry explicit positive budgets (see [Roles and orchestration](#roles-and-orchestration)). Assets carry no `{{AGENT_STATE}}` token and no pi host tool names. `harness/HARNESS.md` lists sensitive paths and open gaps. The installed copy lives at `$RIG_INSTALL_DIR/share/rig/harness` and is one of the candidates resolved by `harness::resolve_home_with`.

## Smoke run

Build the release binary as [README.md](../README.md) describes, then run:

```sh
export RIG_MODEL="<model-id>"
export RIG_API_BASE="https://<endpoint>/v1"
export RIG_API_KEY="<key>"        # or export RIG_API_KEY_FILE=/path/to/key
target/release/rig --cwd . run --task "Respond by running echo COMPLETE_TASK_AND_SUBMIT_FINAL_OUTPUT followed by a one-line answer." --task-id TASK-1
```

On success the command prints `exit: Submitted`, `submission:`, `steps:`, `cost_usd:`, and `trajectory:` and saves `trajectory.json` under `.rig/runs/` with `"trajectory_format": "rig-1.2"` and `exit_status: Submitted`.
