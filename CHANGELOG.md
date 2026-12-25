# Changelog

## [Unreleased]

### TASK-5 feat: show a mini-swe-agent style live transcript in interactive sessions and diagnose invalid UTF-8 input bytes

- Session-mode turns (`rig` in a terminal, `rig chat`) print a live transcript through the new `src/transcript.rs` before each turn's unchanged stats block: per assistant step a rule line (terminal width via `libc::ioctl`, 80 columns when piped), a `rig (step N, $cost):` header (red bold when stdout is a terminal, plain when piped; per-turn step number, session-cumulative cost at six decimals), the assistant text and one line per action (`$ <command>`, `Agent(<type>) <description>`, `get_subagent_result(<id>)`, `steer_subagent(<id>)`), then one `Observation:` block per executed action with the 10,000-byte head-capped output plus `[... N chars elided]`, `[full output: <path>]`, `[exit code: N]` (nonzero only), and `[exception: <info>]` notes; background subagent results print under `Background:` and format-error feedback prints verbatim. `rig run` and subagent children print no transcript.
- Every printed string is redacted through `Model::redact` in `agent` and sanitized in `transcript` (ESC renders as the visible marker `^[`, `\n` and `\t` are kept, other C0/DEL/C1 control bytes drop), so command output cannot inject escape sequences into the terminal.
- The invalid-UTF-8 stdin warning now names the evidence: `rig: input contained invalid UTF-8 at byte <offset> (0x<hex>); invalid bytes replaced`, with the 0-based offset and first invalid byte; lossy decoding and session-continue behavior are unchanged.
- Module graph gains `agent -> transcript -> model, message, subagent` (acyclic); `docs/knowledge.md` and `docs/design.md` document the transcript, the color gate, and the new warning format.

### TASK-4 feat: add reasoning effort, prompt cache support, and resilient REPL input

- `RIG_REASONING_EFFORT` (blank unset; `off`, `low`, `medium`, `high`, `xhigh`, `max`) adds `reasoning_effort` to query and summarize request bodies, is recorded in `Limits` and trajectory limits, and is inherited by subagents.
- `OpenAiModel` generates one 36-character UUID v4 `CommandCode-Session-Id` per conversation, sends it as a header on every query and summarize request, records it in `info.model.session_id`, and rotates it on `/clear` through `Model::rotate_session_id`.
- `usage.prompt_tokens_details.cached_tokens` is validated and tracked as `Usage.cached_tokens`, priced with optional `RIG_CACHE_READ_COST_PER_MTOK` (defaulting to the input price), accumulated in `Agent`, reported in trajectory stats and `RunOutcome`, and printed as `cache_hit: <pct>% (<cached>/<prompt> prompt tokens)`; `RoleReport` and `result.json` add `prompt_tokens` and `cached_tokens`.
- Interactive stdin is decoded lossily: invalid UTF-8 prints `rig: input contained invalid UTF-8 at byte <offset> (0x<hex>); invalid bytes replaced` (the offset and hex were added by TASK-5, which ships in the same release) and runs the lossy line as a task instead of ending the session; real read errors still fail with `cannot read stdin`.
- Decision `decision-8` records the request controls, session-id lifecycle, cache pricing, and lossy REPL input.

### TASK-3 feat: add one-command installer and interactive rig mode

- `install.sh` downloads `rig-<version>-<target>.tar.gz` and `SHA256SUMS` from GitHub Releases, verifies the selected asset checksum, rejects unsafe tar members, and installs `rig` to `$RIG_INSTALL_DIR/bin/rig` and the harness to `$RIG_INSTALL_DIR/share/rig/harness` (default `$HOME/.local`); `RIG_VERSION`, `RIG_INSTALL_DIR`, `RIG_DOWNLOAD_BASE`, and `RIG_NO_MODIFY_PATH` control it, `latest` follows the fixed `https://github.com/DragonL57/rig/releases/latest` URL, the shell PATH edit is idempotent, success output names the binary and harness paths, an edited shell config prints the file and `source <file>` next step, an already-on-PATH bin dir prints `PATH already contains <dir>`, and a skipped edit prints the PATH line for the detected shell (`export ...` or `fish_add_path ...`).
- `.github/workflows/release.yml` builds Linux and macOS x86_64/aarch64 tarballs on `v*` tags and publishes the GitHub Release with `SHA256SUMS`.
- `harness::resolve_home_with` resolves `RIG_HOME`, the installed `share/rig/harness`, the repo `harness/`, the XDG data dir, then always tries the compile-time repo harness as the last candidate; `Config::from_map` passes map values and `resolve_home_from_env` reads `RIG_HOME`, `XDG_DATA_HOME`, and `HOME`.
- Bare `rig` starts an interactive session in a terminal and runs one task from piped stdin; `rig chat` always starts the session; the banner is `rig interactive session (one line is one task); /help for commands, /exit to quit`, terminal mode prints the `rig> ` prompt and `working...` before each turn, and piped mode suppresses the prompt and per-turn start line; `/help`, `/clear` (prints `session cleared`), `/exit`, `/quit` and EOF work; `rig --help` describes every subcommand and names bare-`rig` behavior.
- `Agent::run_turn`, `Agent::reset_session`, `Agent::close_session`, and session mode keep messages, compaction, and cost across turns, reset per-turn steps, strip the prior turn's `exit` message before the next prompt (while `Agent::finish` always pushes an `exit` message), redact rendered user prompts through the model before entering messages in single-run and session turns, and keep subagent workers alive across turns; a session-mode `Submitted` turn does not wait for pending background subagents (results arrive on a later turn), `reset_session` cancels/joins pending children and restores the system message while clearing compaction and stats, and `close_session` cancels pending children and shuts down workers; `roles::Session` owns the interactive wiring.
- Decision `decision-7` records the installer and interactive defaults.

### TASK-2 feat: add native context compaction and subagent tools

- Automatic threshold compaction in `src/compact.rs` with structured `compaction-1` summaries, split-turn handling, summary projection, and `Model::summarize` in `src/model.rs`; settings `RIG_CONTEXT_WINDOW_TOKENS`, `RIG_COMPACT_RESERVE_TOKENS`, `RIG_COMPACT_KEEP_TOKENS`, and `RIG_COMPACT_MODEL`; a summarization failure ends the run with `ModelError` and content `compaction failed: ...`.
- Native in-process subagents in `src/subagent.rs`: `Agent`, `get_subagent_result`, and `steer_subagent` tools alongside `bash`; foreground and background execution on a fixed worker pool of `RIG_MAX_SUBAGENTS` threads with a FIFO queue cap; role front matter `allowed_subagents`; depth cap `RIG_SUBAGENT_DEPTH`; steering, resume, inherited context, background notifications, submit gate with skipped observations, cancellation, and per-launch accounting.
- Trajectory format `rig-1.1` with additive top-level `compactions` records and `info.stats` counters (`compactions`, `compaction_cost_usd`, `subagent_calls`, `subagent_steps`, `subagent_cost_usd`); subagent files under `<run-dir>/subagents/<agent-id>/`.
- Harness contract, playbooks, and role bodies updated to the native tools; decisions `decision-5` and `decision-6`; docs updated with compaction and subagent architecture, settings, stores, and limits.

### TASK-1 feat: build the native Rust rig harness

- Native Rust `rig` CLI with `run`, `role`, `mark`, `next`, `graph`, `check-plan`, `ledger check`, `observe new|list|brief|check|resolve`, and `info`.
- Agent loop on the mini-swe-agent design: linear message list, one `bash` tool, independent `/bin/sh -c` subprocess actions, exception-driven exit flow, trajectory saved every step.
- OpenAI-compatible synchronous HTTP adapter (`ureq` with rustls) with timeout clamping, bounded retries, `Retry-After` handling, response body cap (`RIG_MAX_RESPONSE_BYTES`), format-error cap of 3, and secret redaction.
- Limits for steps, wall time, cost (with per-MTok prices), command timeout, and request timeout, owned by `Config::load`.
- Role runner with `version: 1` role front matter, contract plus role body, `<run-dir>/result.json`, and optional `--out` copy.
- Run-graph workflow with nine linear phases plus `stop`, skip rules, owning fail returns, two-round caps, plan-graph lint (unit fields, disjoint files, waits, cycles, Fan-out order, `Done when`, placeholders), and an exclusive-`flock` per-project ledger with `schema: 1`.
- Observation store with TOML `version = 1` headers, target validation, untracked local store, due threshold, archive moves, and git tracked-local checks.
- Harness asset home (`harness/`) with `version: 1` front matter: contract, `HARNESS.md`, task template, 18 playbooks, 7 role definitions, and 5 skills; `RIG_HOME` override.
- Documentation: `docs/harness-engineering.md`, `docs/design.md`, `docs/knowledge.md`, `README.md`, `AGENTS.md`, and Backlog decisions `decision-1` through `decision-4`.
