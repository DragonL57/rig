---
id: TASK-3
title: Add one-command installer and interactive rig mode
status: Done
assignee:
  - '@thelong'
created_date: '2026-12-25T02:49:21Z'
updated_date: '2026-12-25T03:53:30Z'
labels: []
dependencies: []
priority: high
ordinal: 3000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Rig currently needs a source checkout and cargo build, and bare rig prints clap help instead of starting a session. Add a one-line install script backed by GitHub Release artifacts, runtime harness-home resolution for installed binaries, and an interactive mode so typing rig in a project starts a session like pi.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 install.sh installs the release tarball for linux and macos x86_64/aarch64 into RIG_INSTALL_DIR/bin/rig and RIG_INSTALL_DIR/share/rig/harness, verifies SHA256SUMS, supports RIG_VERSION, RIG_INSTALL_DIR, RIG_DOWNLOAD_BASE, and RIG_NO_MODIFY_PATH, and adds the bin dir to the shell config when absent
- [x] #2 .github/workflows/release.yml builds the four targets on v* tags, packages rig-<version>-<target>.tar.gz with rig and harness/, writes SHA256SUMS, and publishes the GitHub Release
- [x] #3 harness::resolve_home resolves RIG_HOME, installed share/rig/harness, repo harness/, and XDG data dir in that order; tests/harness_home.rs covers each path and the error
- [x] #4 Bare rig with a terminal starts the interactive REPL; bare rig with piped stdin runs one task; rig chat always starts the REPL; /help, /clear, /exit, /quit and EOF work; Agent::run_turn keeps session messages and compaction, accumulates cost, and resets per-turn steps
- [x] #5 tests/cli.rs covers rig chat two-turn session, /clear, bare rig piped stdin, empty stdin error, and rig --help; tests/install.rs covers local-tarball install, bad checksum, and unsupported platform
- [x] #6 README, docs/knowledge.md, docs/design.md, and CHANGELOG Unreleased document install, interactive mode, harness home resolution, and TASK-3; cargo test and cargo build --release pass; target/release/rig check-plan TASK-3 exits 0
<!-- AC:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
## Goal and scope

Add a one-command installer for rig and make bare `rig` start an interactive session like `pi`, so the owner can install with one curl line and then type `rig` in any project directory.

### Interpretation and defaults

- Installer: `install.sh` at the repo root, run as `curl -fsSL https://raw.githubusercontent.com/DragonL57/rig/main/install.sh | sh`. `RIG_INSTALL_DIR` defaults to `$HOME/.local`; it installs the binary to `$RIG_INSTALL_DIR/bin/rig` and the harness assets to `$RIG_INSTALL_DIR/share/rig/harness`.
- Version and asset rule: `RIG_VERSION` defaults to `latest`; a value `v0.1.0` or `0.1.0` normalizes to version `0.1.0` and tag `v0.1.0`; the value matches `^[A-Za-z0-9._-]+$`. `latest` resolves by following `https://github.com/DragonL57/rig/releases/latest` and taking the trailing `v<version>` segment of the final URL, failing naming the URL when no tag is present. The asset URL is `<RIG_DOWNLOAD_BASE>/<tag>/rig-<version>-<target>.tar.gz` and the checksum URL is `<RIG_DOWNLOAD_BASE>/<tag>/SHA256SUMS`; `RIG_DOWNLOAD_BASE` defaults to `https://github.com/DragonL57/rig/releases/download` and must start with `https://` or `file://`.
- Checksum and extraction: the installer reads only the `SHA256SUMS` line whose file name equals the selected asset, verifies that hash with `sha256sum` or `shasum -a 256`, lists the tarball members and rejects absolute paths or `..` segments, extracts with `--no-same-owner` into a fresh `mktemp -d`, and requires `rig` plus `harness/contract.md`. Missing `curl`, `tar`, or a checksum tool fails naming the tool.
- Install staging: the installer stages under `$RIG_INSTALL_DIR/.rig-install.XXXXXX` on the same filesystem, moves `rig` into `$RIG_INSTALL_DIR/bin/rig`, and swaps `$RIG_INSTALL_DIR/share/rig/harness` through a `harness.old` backup so a failed download or verification leaves the current install untouched.
- PATH edit: when `$RIG_INSTALL_DIR/bin` is not on `PATH` and `RIG_NO_MODIFY_PATH` is not `1`, the installer appends one `# rig` marker plus the path line to `$HOME/.zshrc` for zsh, `$HOME/.config/fish/config.fish` with `fish_add_path` for fish, and `$HOME/.bashrc` when it exists or `$HOME/.profile` for bash and other shells. A rerun is idempotent because the exact line already present is not appended again. When the edit is skipped, the installer prints the export line.
- Platform detection: `uname -s` allows Linux and Darwin; `uname -m` allows x86_64 or amd64 and aarch64 or arm64; any other value exits non-zero naming the platform. Targets are `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, `x86_64-apple-darwin`, and `aarch64-apple-darwin`.
- Release build: `.github/workflows/release.yml` runs on `v*` tags with a `test` job (`cargo test --locked`, `cargo build --release --locked`), a four-target build matrix on `ubuntu-latest`, `ubuntu-24.04-arm`, `macos-15-intel`, and `macos-latest`, each packaging `rig-<version>-<target>.tar.gz` containing `rig` and `harness/`, and a `publish` job that downloads the tarballs, writes `SHA256SUMS`, and creates or updates the GitHub Release with `gh release create` or `gh release upload --clobber`.
- Harness home: `harness::resolve_home_with(rig_home, xdg_data_home, home, exe_dir)` takes pure inputs and checks in order: explicit `RIG_HOME` (validated as a directory, error naming `RIG_HOME` and the path), `<exe_dir>/../share/rig/harness` (installed layout), `<exe_dir>/../../harness` (repo `target/<profile>/rig` layout), `$XDG_DATA_HOME/rig/harness` or `$HOME/.local/share/rig/harness`, then `default_home()` (`CARGO_MANIFEST_DIR/harness`). `Config::from_map` passes the `RIG_HOME`, `XDG_DATA_HOME`, and `HOME` map values plus the executable directory; `resolve_home_from_env` reads process env and calls it. `default_home()` stays the compile-time repo path for tests.
- Interactive mode: bare `rig` with terminal stdin starts a REPL in the cwd; bare `rig` with piped stdin reads one task from stdin and runs it like `rig run --task`; `rig chat` starts the REPL even when stdin is not a terminal. `rig chat` accepts the same run options as `rig run` through one flattened `RunOptions` struct (`--model`, `--api-base`, `--api-key-file`, `--max-steps`, `--time-limit`, `--cost-limit`, `--output`).
- Session semantics: `roles::Session::open(RunArgs)` owns config load, the run directory `<utc>-interactive-<pid>`, agent build, subagent attach, run metadata, and template vars; it exposes `run_turn`, `reset`, `trajectory_path`, and `close`. `Agent::run_with_control` and `Agent::run_turn` share one private `run_loop`; `run_with_control` resets all stats, renders the task template, initializes messages, and calls `run_loop`; `run_turn` strips prior `exit` messages, resets `n_calls` and `started`, keeps messages, compaction state, cumulative `cost_usd`, subagent stats, and `total_calls`, appends the rendered user message, and calls `run_loop`. Trajectory `info.stats.model_calls` uses `total_calls`; `RunOutcome.steps` is the per-turn `n_calls`. `reset_session` restores `[system]` and clears compaction and all stats. One run directory and one `trajectory.json` are used per session and overwritten each turn with the full session; `/clear` keeps the same run directory and trajectory path.
- Subagent lifecycle across turns: `Agent` gains a session-mode flag set by `Session::open`. In session mode, a Submitted or fatal finish cancels and joins pending children on fatal, accounts their cost, and keeps worker threads alive for the next turn; `close_session` cancels and joins pending children and shuts down workers at session end. Single-run `rig run` and `rig role` keep the current shutdown-on-finish behavior.
- REPL commands: `/help`, `/clear`, `/exit`, `/quit`; EOF exits 0. Each turn prints `exit:`, submission when non-empty, `steps:` (per-turn), `cost_usd:` (session total), and `trajectory: <path>`. Piped `rig chat` returns 1 when any turn ends non-Submitted and 0 otherwise; bare `rig` with empty piped stdin errors naming `rig run --task`.
- Out of scope: Windows installer, `rig update`, an uninstall command, streaming output, TUI, extra slash commands, model/provider login flow, and new dependencies.

### Product sketch

- User and job: the owner installs rig on a machine with one command and starts working in a project by typing `rig`, like `pi`.
- Current workaround: clone the repository, install Rust, run `cargo build --release`, set `RIG_HOME`, and invoke `target/release/rig run --task ...`; bare `rig` prints clap help.
- Smallest end-to-end outcome: `curl ... | sh` installs `rig` and the harness assets; `rig` in a project opens the REPL and answers a task; `rig run` and every existing subcommand stay unchanged.
- Success signal: `tests/install.rs` installs from a local tarball and runs the installed binary; `tests/cli.rs` drives `rig chat` against a fake server for two turns; `cargo test` passes.
- Failure path: the installer exits non-zero naming the unsupported platform, missing download, missing checksum entry, checksum mismatch, unsafe tarball path, or missing required tool; `rig` with empty piped stdin errors naming `rig run --task`; a missing harness home errors naming `RIG_HOME`; a model or limit failure ends the turn with its exit status and the REPL continues.

### Architecture sketch

| Component | Owner files | Public surface | Must not cross |
| --- | --- | --- | --- |
| Installer | `install.sh`, `.github/workflows/release.yml` | POSIX sh installer, release workflow | no Rust code |
| Harness home | `src/harness.rs`, `src/config.rs` | `default_home`, `resolve_home_with`, `resolve_home_from_env` | no model, agent, env, roles, cli |
| Agent turn | `src/agent.rs` | `Agent::run_turn`, `Agent::reset_session`, `Agent::close_session`, `Agent::set_session_mode` | no HTTP or process code |
| Session and CLI | `src/interactive.rs`, `src/cli.rs`, `src/roles.rs`, `src/lib.rs` | `roles::Session`, `RunOptions`, optional subcommand dispatch, `interactive::run_repl` | `roles` owns wiring; `interactive` reads lines, handles commands, prints; `cli` dispatches and prints one-shot output |
| Docs | `README.md`, `docs/knowledge.md`, `docs/design.md`, `CHANGELOG.md`, `backlog/decisions/decision-7 - Add-one-command-install-and-interactive-rig-mode.md` | install, CLI, harness home, design, change log, decision record | no runtime behavior |

Dependency direction: `interactive` -> `roles`, `error`; `cli` -> `interactive`, `roles`, `workflow`, `observe`, `harness`, `error`; `roles` -> `agent`, `model`, `env`, `config`, `harness`, `subagent`, `message`, `render`, `error`; `config` -> `harness`, `error`; `harness` keeps `render`, `error`; `agent` keeps its existing imports. No new dependency.

### Security sketch

- Trust boundaries: installer input is the release URL, tag, checksum file, and tarball; the download base scheme is limited to `https://` or `file://`; the tag is validated against `^[A-Za-z0-9._-]+$`; the selected asset checksum is verified before extraction; tar entries with absolute paths or `..` are rejected before extraction with `--no-same-owner`; the install stays under `$RIG_INSTALL_DIR` and the one shell config file; no `sudo`.
- Protected assets: the release tarball and checksum; the installed binary and harness assets; the shell config file (append one marker plus path line only when absent). Model API keys stay in `Config` and `ModelConfig` and follow the existing redaction rules; the installer never handles model credentials.
- Sinks: `curl` URLs built from the fixed GitHub host, repo, validated tag, and target, or from an operator-supplied `file://` base in tests; `tar -tzf` validation then `tar --no-same-owner -xzf` into a fresh `mktemp -d`; same-filesystem `mv` into the prefix; the shell config append is one fixed line.
- Negative path: unsupported OS or arch, HTTP failure on download, missing checksum entry, checksum mismatch, unsafe tar member, missing `curl`/`tar`/`sha256sum`/`shasum`, unwritable prefix, and `RIG_NO_MODIFY_PATH=1` each exit non-zero or skip the edit with a named message while leaving the existing install intact.
- New dependencies: none.

### Performance sketch

No throughput or latency claim. The installer downloads one tarball and one checksum file. Interactive mode reuses one process and one agent instance across turns; raw messages grow across turns until `/clear`, context compaction bounds model input by the configured window, and the per-session trajectory is overwritten each turn.

### Test invariants (when X then Y)

- Harness home (`tests/harness_home.rs`): explicit `RIG_HOME` wins; installed layout `<exe>/../share/rig/harness` resolves; repo layout `<exe>/../../harness` resolves; XDG data dir resolves; home `.local/share` resolves; fallback `default_home()` resolves; missing explicit path errors naming `RIG_HOME` and the path; no candidate errors naming `RIG_HOME` and the tried paths. `Config::from_map` passes map values, not process env, for `RIG_HOME`, `XDG_DATA_HOME`, and `HOME`.
- Agent turn (`tests/agent_loop.rs`): `run_turn` appends a user message to the existing session, strips prior `exit` messages, keeps prior messages in the next request, accumulates cost, resets per-turn `n_calls`, and keeps trajectory `model_calls` cumulative; `reset_session` restores `[system]` and clears compaction and stats; a session-mode agent survives a Submitted turn and runs a second turn with a background subagent.
- CLI (`tests/cli.rs`): `rig chat` with piped `first\nsecond\n/exit\n` runs two turns against the fake server, prints both submissions, and the second request contains the first turn's messages; `/clear` resets the conversation; `/help` lists commands; bare `rig` with piped stdin runs one task; bare `rig` with empty stdin exits non-zero naming `rig run --task`; `rig --help` still lists subcommands and `chat`.
- Installer (`tests/install.rs`): `sh install.sh` with `RIG_DOWNLOAD_BASE=file://<tmp>`, `RIG_VERSION=0.1.0`, `RIG_INSTALL_DIR=<tmp>/prefix`, `RIG_NO_MODIFY_PATH=1` installs `<prefix>/bin/rig` and `<prefix>/share/rig/harness/contract.md`, verifies only the selected asset line while a decoy target line is present, and the installed `rig --version` prints `rig 0.1.0`; a bad checksum exits non-zero naming the checksum; an unsupported platform exits non-zero naming the platform through a fake `uname` on `PATH`; with a temp `HOME`, `SHELL=/bin/bash`, and the bin dir off `PATH`, the installer appends one PATH line to `$HOME/.bashrc` and a rerun appends none.
- Docs read-back: README carries the install one-liner and `rig` interactive usage; `docs/knowledge.md` carries the install layout, harness home resolution, `resolve_home`, `rig chat`, and `RIG_VERSION`/`RIG_INSTALL_DIR`/`RIG_DOWNLOAD_BASE`/`RIG_NO_MODIFY_PATH`; `docs/design.md` carries `src/interactive.rs`, `run_turn`, and the interactive flow; `CHANGELOG.md` `[Unreleased]` carries TASK-3; the decision file carries `rig chat` and `resolve_home_with`; no non-ASCII in edited files.

### Units and graph

- **U1 installer and release workflow** (`install.sh`, `.github/workflows/release.yml`, `tests/install.rs`): POSIX sh installer with platform detection, version and URL rule, selected-line checksum verification, tar safety, same-filesystem staging swap, idempotent PATH edit; release workflow matrix and `gh release`; integration tests for install, decoy checksum line, bad checksum, unsupported platform, and PATH append rerun. Check: `sh -n install.sh && cargo test --test install`.
- **U2 harness home and agent turn** (`src/harness.rs`, `src/config.rs`, `src/agent.rs`, `tests/harness_home.rs`, `tests/agent_loop.rs`): pure-input `resolve_home_with` and config wiring; one shared `run_loop`, `run_turn`, `reset_session`, `close_session`, session-mode subagent lifecycle, cumulative `total_calls`; tests. Check: `cargo test --test harness_home --test agent_loop --test config`.
- **U3 session and interactive CLI** (`src/cli.rs`, `src/interactive.rs`, `src/lib.rs`, `src/roles.rs`, `tests/cli.rs`; waits U2): `roles::Session::open`, `RunOptions` flatten, optional subcommand dispatch, bare `rig` tty and piped behavior, `rig chat`, REPL loop, CLI tests. Check: `cargo test --test cli`.
- **U4 docs** (`README.md`, `docs/knowledge.md`, `docs/design.md`, `CHANGELOG.md`, `backlog/decisions/decision-7 - Add-one-command-install-and-interactive-rig-mode.md`; waits U3): install section, CLI table, harness home rule, design component and flow, changelog entry, decision record. Check: python read-back.

### Graph

```rig-graph
U1 | files=install.sh,.github/workflows/release.yml,tests/install.rs | waits=none | check=sh -n install.sh && cargo test --test install | isolation=shared | turns=50
U2 | files=src/harness.rs,src/config.rs,src/agent.rs,tests/harness_home.rs,tests/agent_loop.rs | waits=none | check=cargo test --test harness_home --test agent_loop --test config | isolation=shared | turns=60
U3 | files=src/cli.rs,src/interactive.rs,src/lib.rs,src/roles.rs,tests/cli.rs | waits=U2 | check=cargo test --test cli | isolation=shared | turns=60
U4 | files=README.md,docs/knowledge.md,docs/design.md,CHANGELOG.md,backlog/decisions/decision-7 - Add-one-command-install-and-interactive-rig-mode.md | waits=U3 | check=python3 -I -c "from pathlib import Path; req={'README.md':['install.sh','rig chat'],'docs/knowledge.md':['RIG_VERSION','RIG_INSTALL_DIR','RIG_DOWNLOAD_BASE','RIG_NO_MODIFY_PATH','resolve_home','rig chat'],'docs/design.md':['src/interactive.rs','run_turn'],'CHANGELOG.md':['TASK-3'],'backlog/decisions/decision-7 - Add-one-command-install-and-interactive-rig-mode.md':['rig chat','resolve_home_with']}; texts={f:Path(f).read_text() for f in req}; assert all(all(s in texts[f] for s in ss) for f,ss in req.items()); assert all(all(ord(c)<128 for c in t) for t in texts.values()); print('docs readback ok')" | isolation=shared | turns=30
```

Fan-out: U1, U2 in one message; U3 after U2; U4 after U3.

Done when: `cargo test` passes, `cargo build --release` succeeds, `target/release/rig check-plan TASK-3` exits 0, `sh -n install.sh` exits 0, and the docs read-back passes.

Note: U2 touches `src/config.rs`; U3 touches the sensitive paths `src/cli.rs` and `src/roles.rs`; U4 touches `docs/design.md`; the commit waits for the owner's own read of those diffs per `harness/HARNESS.md`.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
## TASK-3 handoff notes

### Plan defaults and judgment calls applied
- Installer: RIG_INSTALL_DIR default $HOME/.local; RIG_VERSION default latest (fixed URL https://github.com/DragonL57/rig/releases/latest); RIG_DOWNLOAD_BASE restricted to https:// or file://; selected-line SHA256SUMS check; tar member safety (absolute and .. rejected, --no-same-owner); same-filesystem staging with harness.old swap and rollback; shell mapping zsh .zshrc, fish .config/fish/config.fish, all other shells .bashrc when present else .profile. RIG_INSTALL_DIR is escaped for the config line (double-quote escapes for POSIX shells, single-quote escapes for fish) and PATH membership uses fixed-string matching.
- Release workflow: v* tag trigger only, top-level permissions contents: read, publish job contents: write, pinned Rust 1.101.0, four targets, tarball rig-<version>-<target>/ containing rig and harness/, SHA256SUMS, gh release create/upload --clobber.
- Harness home: resolve_home_with(rig_home, xdg_data_home, home, exe_dir) always tries RIG_HOME, exe/../share/rig/harness, exe/../../harness, XDG data dir, HOME .local/share, then default_home() last; resolve_home_from_env reads RIG_HOME, XDG_DATA_HOME, HOME; the single-use public resolve_home wrapper was deleted; executable_dir() propagates current_exe failures. The no-candidate error is covered by a private unit test because the compile-time repo harness exists in the test checkout.
- Agent: shared task_prompt renders and redacts once; run_with_control resets stats then loops; run_turn strips prior exit messages, resets per-turn n_calls, keeps messages, compaction, cost, subagent stats and cumulative total_calls; finish always pushes exit; reset_session cancels/joins pending session children and clears state; close_session cancels/joins, applies accounting and shuts down workers; session-mode submit does not wait for pending background children (recorded in decision-7); prompt redaction applies to single-run and session turns (recorded in decision-7).
- Interactive: bare rig tty starts REPL; bare rig piped stdin runs one task; empty stdin errors naming rig run --task; rig chat starts REPL with shared RunOptions; /help /clear /exit /quit and EOF; terminal-only rig> prompt and working... line; shared print_outcome.
- Review round 1 findings: all must-fix resolved (installer escaping, harness home fallback, exit-message mechanism, REPL close/prompt, docs design/decision-7, missing tests). All 9 reviewers and 7 correction checks returned clean at the end.
- Minor findings applied: workflow token permissions, executable_dir errors, config doc, run_loop shape, resolve_home wrapper removal, reset_session pending cancel, outcome print helper, Session/run_main shared open_agent, prompt/help copy, shell config mapping docs, AGENTS.md and docs/harness-engineering.md decision-7 index, fish escaping and PATH-already-in-config message, test additions (compaction across turns, reset compaction, session turn-2 subagent, close_session cancel, Config::from_map map values, precedence, tar safety, missing checksum, reinstall/rollback, metachar prefix, v-prefix version, fish).
- Minors waived: tests/install.rs exact copy/escape assertions kept intentionally; two extra test-reviewer minor coverage gaps (close_session accounting assertion, reset_session pending-child cancel test) left as described in the correction check; test-loop stale test name fixed.
- Reviewers: spec-reviewer (installer, core, CLI), taste-reviewer (core, CLI), test-reviewer (install/harness, loop/CLI), docs-reviewer, uiux-reviewer. Round 1 verdicts: spec-core/spec-installer/taste-core/test-install/test-loop/docs/uiux changes needed; spec-cli/taste-cli clean; totals turns 10/20, 18/20, 15/20, 14/20, 9/20, 10/20, 15/20, 20/20, 12/30; correction checks 7-8 turns of 8 each, all clean.
- Verification: cargo test all suites 0 failures (lib 2, agent_loop 39, config 13, harness_home 10, install 13, cli 23, others unchanged); cargo build --release ok; rig check-plan TASK-3 exits 0; sh -n install.sh exits 0; workflow YAML parses; docs readback ok; non-ASCII only pre-existing tests/agent_loop.rs UTF-8 fixture. Not covered: live GitHub Actions run, live latest redirect, fish runtime.
- Sensitive paths touched and awaiting the owner's own read before commit: src/cli.rs, src/roles.rs, docs/design.md, docs/harness-engineering.md (also docs/harness-engineering.md only for the decision index line).

Phases: plan -> plan-review -> proceed -> invariants -> dispatch -> review -> verify -> handoff

Stopped: commit waits for the owner's own read of the sensitive-path diffs src/cli.rs, src/roles.rs, docs/design.md, docs/harness-engineering.md (harness/HARNESS.md). Options: owner reads and approves the commit, or requests edits. Next: read the diffs, then run rig mark commit --task TASK-3 and commit as TASK-3 feat: add one-command installer and interactive rig mode.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Implemented install.sh + .github/workflows/release.yml (four-target v* release tarballs, escaped PATH edit, selected-line checksum, tar safety), runtime harness-home resolution (resolve_home_with/resolve_home_from_env), Agent::run_turn/reset_session/close_session session mode, and bare rig / rig chat interactive REPL. cargo test, cargo build --release, rig check-plan TASK-3, sh -n install.sh, and the docs readback all pass. Commit is gated on the owner's read of the sensitive-path diffs src/cli.rs, src/roles.rs, docs/design.md, docs/harness-engineering.md.
<!-- SECTION:FINAL_SUMMARY:END -->
