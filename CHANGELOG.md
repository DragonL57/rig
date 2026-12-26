# Changelog

## [Unreleased]

### TASK-18 chore: release rig 0.3.2

- Package metadata advances from `0.3.1` to `0.3.2` for the TASK-17 scope-lock and focused-budget release.

### TASK-17 feat: port scope locks and focused budgets

- Schema 2 adds `scope`, `resume`, and `terminal` to the native per-project flock JSONL ledger: `scope` is exactly 64 lowercase hex characters and `resume`/`terminal` appear only as `true`. Schema 1 rejects those keys and keeps byte and behavior compatibility, including legacy phases, per-phase caps, skips, verify branches, and stop read-through; there is no history migration.
- `rig mark plan-review --status ok --lock-scope` reruns `rig check-plan` and hashes the canonical Implementation Plan plus AC numbers and text with the direct exact dependency `ring = "=0.17.14"`; checkbox and finalization state are excluded, and later marks or `rig next` reject scope drift without append except `stop --terminal`.
- One global two-fail correction budget spans plan-review, build, review, and verify including pre-lock history. Locked fail returns for build, review, and verify go only to build; post-lock plan-review fail and all locked skips are rejected; commit is terminal. A generic stop needs the pending phase, `--resume`, and an `Owner resume: <reason>` note; terminal, cap, and commit states cannot resume.
- The CLI adds `--lock-scope`, `--resume`, and `--terminal`, and `NextPayload` adds skip-serialized `scoped`, `corrections`, `resume`, and `terminal`; legacy JSON keeps the new fields absent.
- `rig check-plan` accepts exactly `Host: rig` and Budget keys `mode,children,reviews,corrections,turns,minutes` in that order, with arbitrary-size decimal comparison so legacy huge turns stay valid and graph sums do not overflow. Focused caps are one unit, children<=4, reviews=2, corrections<=1, turns<=40, minutes<=30, and no sensitive graph file; focused sensitive paths come from the exact `## Sensitive paths` section through the existing harness resolver with lexical normalization. Standard or absent declarations preserve legacy validation and never load the sensitive list.
- Focused dispatch is one non-sensitive behavior up to 400 lines with main-session default, at most one implementer, no planning swarm, earned 1-4 child fan-out, plan and whole-diff spec reviews, one delta correction, no automatic tasks or upgrades, and notes-only closeout; standard, security, owner-read, and Git gates remain. Actual host budget enforcement, cross-model refutation, live speedup, and symlink or case-insensitive aliases are UNVERIFIED.
- Documentation: `docs/knowledge.md`, `docs/design.md`, `README.md`, `AGENTS.md`, and `decision-10` record the schema-2 shape, the ring dependency, focused limits, rejected alternatives, and UNVERIFIED boundaries.

### TASK-15 chore: release rig 0.3.1

- Package metadata advances from `0.3.0` to `0.3.1` for the TASK-16 reasoning-content protocol fix.

### TASK-16 fix: replay reasoning content in model history

- Assistant `reasoning_content` is validated at the provider boundary, stored when returned as a string (including an empty string), and replayed on later Chat Completions requests. Missing or null values stay absent; other types produce a format error naming the field.
- Per-message fallback, trailing-window, and compaction keep-budget estimates include reasoning characters without changing provider usage baselines. Kept-message projection preserves the field, and trajectory and inherited-subagent copies redact it.
- Trajectory output advances to `rig-1.2`. Pre-change message JSON without `reasoning_content` still deserializes with `None` and re-serializes with the field absent; endpoint transport, other reasoning fields, temperature, submission semantics, and loop guards are unchanged.

### TASK-14 chore: release rig 0.3.0

- Package metadata advances from `0.2.0` to `0.3.0` for the TASK-13 interactive rendering feature release.

### TASK-13 feat: match mini-swe-agent interactive rendering

- Interactive sessions now use the original mini-swe-agent rendering concept: partial bold-red step fields, bold-green section labels with plain colons, bright-green U+2500 rules, and bold-yellow prompts. Prose, actions, observations, and a new `Run info` stats section have explicit separators, and multiline submissions indent continuations. Plain piped output keeps ASCII rules and no ANSI; XML tags, six-decimal costs, `rig info`, one-shot and role output, and model JSON are unchanged.

### TASK-11 chore: release rig 0.2.0

- Package metadata advances from `0.1.0` to `0.2.0` for the native Linux `x86_64-unknown-linux-gnu` package and its `install.sh` checksum flow.

### TASK-6 feat: six-stage workflow, twelve roles, and bounded native role overrides

- Runtime: `src/workflow.rs` replaces the nine-phase chain with six current phases, `plan` -> `plan-review` -> `build` -> `review` -> `verify` -> `commit`, titled Write the plan, Review the plan, Build units with tests first, Review, Verify and stop, and Hand off and commit once. `stop` stays a control phase outside the six graph nodes, legal after any phase except `commit` and never as a second consecutive stop. New marks allow only the single-phase skips `plan` -> `build` over `plan-review` and `build` -> `verify` over `review`, each with a note; statuses `ok`/`fail` apply only to `plan-review`, `review`, and `verify`; fail returns are `plan-review` -> `plan`, `review` -> `build`, and `verify` -> `plan` or `build` with branches exactly `step 1 plan defect` and `step 3 build defect`, and review runs again before verify after a fix. `rig graph` JSON and Mermaid emit exactly six nodes and five linear edges, and `reached` and `status` use exact stored phase-string equality with no legacy aliasing, so a legacy-only history leaves every current node `reached=false`, `status=null`, and emits no reached class.
- Legacy reads: stored schema-1 records stay readable for the eleven `LEDGER_PHASES` strings (six current phases, `proceed`, `invariants`, `dispatch`, `handoff`, and `stop`); stored legacy skip lists stay readable in legacy chain order; and legacy tails resume without skip, `proceed`, `invariants`, or `dispatch` to `build` and `handoff` to `commit`. New marks accept only the six current phases plus `stop` and reject the four legacy phases and multi-phase or legacy skip lists. No history migration or graph aliasing was added.
- Roles, review, and orchestration: twelve shipped role cards now exist (`docs-reviewer`, `implementer`, `performance-reviewer`, `plan-critic`, `planner`, `review-coordinator`, `scout`, `security-reviewer`, `spec-reviewer`, `taste-reviewer`, `test-reviewer`, `uiux-reviewer`), all model-less with explicit positive `max_turns` budgets and no `allowed_subagents`; the former separate fallback role is deleted. Contract and playbooks route spec-reviewer S1-S6, security-reviewer S7, and performance-reviewer S8, direct native scout/planner/plan-critic and implementer/reviewer waves, and a review-coordinator that consolidates without a verdict, with no saved workflow or script scheduler. Fallback relaunches the same role with an explicit different model when model-less, or a fresh `rig role --model <model>` for a pinned-model role, and every substitution is reported as a defect.
- Bounded native overrides: a native `Agent` call resolves the model from role card `model:`, then request `model`, then parent model, and for an explicit role ceiling computes `request.unwrap_or(role_ceiling).min(role_ceiling)`, so lower requests work and higher requests clamp; a role without an explicit ceiling keeps its existing request/default raise path, and parent cost and timeout limits are unchanged. The runtime does not log a clamp, so the orchestrator manually reports the requested and effective budgets in the run's report. `rig role --model` still wins over the card model and `rig role --max-turns` stays a deliberately unclamped CLI override that wins over the card value, with callers instructed to pass it at or below an explicit ceiling.
- Documentation: `docs/knowledge.md`, `docs/design.md`, `README.md`, and this entry document the six stages, legacy reads, twelve roles, direct orchestration, and bounded overrides. Store versions, retention, trust boundaries, at-rest handling, and the reset gate are unchanged; the separate reset-authority contradiction remains tracked as TASK-7 and is not fixed here.

### TASK-10 feat: label interactive bash output with XML-style tags

- Session-mode bash observations now wrap the source command in `<command>`, the head-capped body in `<output>`, and every result code in `<returncode>N</returncode>`, including zero and negative codes. Tags sit on separate lines, empty and multiline bodies have explicit boundaries, and elision, offload, and exception notes keep their existing wording outside the output body. `<returncode>` replaces the conditional `[exit code: N]` line.
- Each result uses the same positional action mapping as the model formatter, so multi-action steps keep the command attached to its own output. Missing or non-bash actions and skipped or subagent results keep the legacy untagged rendering. The tags are human-readable boundaries, model-facing tool messages remain JSON, and `rig run` still prints no transcript. Unit and CLI tests cover the layout, redaction, sanitization, metadata, and action association; `docs/knowledge.md` records the contract.

### TASK-5 feat: show a mini-swe-agent style live transcript in interactive sessions and diagnose invalid UTF-8 input bytes

- Session-mode turns (`rig` in a terminal, `rig chat`) print a live transcript through the new `src/transcript.rs` before each turn's unchanged stats block: per assistant step a rule line (terminal width via `libc::ioctl`, 80 columns when piped), a `rig (step N, $cost):` header (red bold when stdout is a terminal, plain when piped; per-turn step number, session-cumulative cost at six decimals), the assistant text and one line per action (`$ <command>`, `Agent(<type>) <description>`, `get_subagent_result(<id>)`, `steer_subagent(<id>)`), then one `Observation:` block per executed action with the 10,000-byte head-capped output plus `[... N chars elided]`, `[full output: <path>]`, `[exit code: N]` (nonzero only; replaced by `<returncode>N</returncode>` in TASK-10, which ships in the same release), and `[exception: <info>]` notes; background subagent results print under `Background:` and format-error feedback prints verbatim. `rig run` and subagent children print no transcript.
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
