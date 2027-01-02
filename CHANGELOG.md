# Changelog

## Unreleased

## 0.3.2

- Capture intent, criteria, decisions and evidence with each spec task, require Scope, Provenance and Owner on every rule in `spec/ARCHITECTURE.md`, carry the whole `## Rules` section in the `<spec_data>` pointer, and run `rig spec validate` from `scripts/check --only spec` and CI, so a reviewer can read why a change exists, how it was proved and which standing rule owns it (ARCHITECTURE.md C4, H2-CONTEXT, H4-PHASES, H5-VERIFY, H6-STAGES, H7-MAP, H8-CTX, H9-GUARD, K10, K14, L5-TEST, M1-SINGLE). No tool, mode, approval prompt, exit code or `--json` event changed.

## 0.3.1

- Keep all four prompt-cache breakpoints on the shared prefix when the compaction summary question is appended, so cloud hosts read the summary request from cache; `rig spend` charges a cache miss for the uncached input only, and the README explains how to keep model, effort and tools steady and tune `--autocompact` (ARCHITECTURE.md C4, C10, K6).
- `scripts/check` keeps its stamp, logs and check-test samples beside `CARGO_TARGET_DIR`, so checks run inside the Linux sandbox where only `$TMPDIR` is writable; `mdlinks.sh` resolves relative links in files given by an absolute path.
- Name the context and artifact of each workflow stage in the standing instructions, so each state gets a self-contained brief without nudges or a changing prefix (ARCHITECTURE.md C4, C5, K14).
- Guard `bash` before a command reaches the gate: complex inline scripts are refused with the remedy to write a script file with `apply_patch`, review it, then run the file as one short command; a destructive delete is refused once with a necessity and backup note, and running the exact same command in the same directory confirms it (ARCHITECTURE.md B14).

## 0.3.0

- Remove `README.zh-CN.md` and its language-bar link from `README.md`; the English-only rule in `AGENTS.md` now has no exception.
- Condense `LAYOUT.md` from a 108 KB per-file symbol inventory to a short map of packages, apps and modules, and update the rule wording in `AGENTS.md`, `ARCHITECTURE.md`, `CLAUDE.md` and `CONTRIBUTING.md` to match (ARCHITECTURE.md H7-MAP).
- Make the strict loop explicit in the working rules: `apps/server/src/context/workflow.md`, `ARCHITECTURE.md` (K13, F5), `AGENTS.md`, `spec/ARCHITECTURE.md` (H6-STAGES) and `spec/decisions/4` now order parallel research, main-agent plan, independent plan review, split implementation with failing checks, bounded review and a user-commanded finalize that re-checks the plan, spec and checks before commit or push. A message with no tool call still ends the model's turn, one allow-all mode stays, and no tool, exit code or `--json` event changed (ARCHITECTURE.md C9, K5, K9-K12, B1).
- State the harness design explicitly in the working rules: the standing five-job workflow (`apps/server/src/context/workflow.md`), `ARCHITECTURE.md` (C11, C12, F1-F5), `AGENTS.md` and `spec/ARCHITECTURE.md` (H1-H5) now name the outer and inner loops, one tool result per call with descriptive refusals, bounded tool results with shelf pointers and compaction before the price step, enforced budgets, fresh-context phase briefs with short checked notes, and verification of actual outcomes. One allow-all mode, the OS sandbox and the tool set are unchanged (ARCHITECTURE.md A1, B3, B6, K5, C4, C9, C10, F1-F5).
- Bump the `--json` event `schema` from 8 to 9: approval events are no longer emitted, since there are no approval prompts (ARCHITECTURE.md A1, K5, P1).
- One mode with no approval prompts, allow/deny rules or mode switching; `--mode`, `-y`, `--allow`, `--deny`, `/mode`, Shift+Tab cycling and `<mode_change>` notes are retired, and no mode text enters the context (ARCHITECTURE.md A1, B6, K3, K5, W3). Keep the OS sandbox: `bash` runs confined with no network by default and takes `network: true` to run outside the sandbox with network access (ARCHITECTURE.md B3, B6). Add Exa's `web_fetch` (`POST /contents`) and `find_similar` (`POST /find_similar`) beside `web_search` (`POST /search`), sharing key hiding, untrusted-data stripping and the 20 s / 1 MB / 12,000-character bounds (ARCHITECTURE.md B1a).
- Keep legacy `TASK-<n>` spec files visible during migration to project-derived codes: `file_id` reads the id prefix from each filename, frontmatter ids and commit subjects are scanned by shape, and validation checks each file's id against its own prefix instead of skipping old tasks or duplicating numbers (ARCHITECTURE.md C5, B3, B5).
- Ctrl+V on Linux now captures a clipboard picture through `wl-paste` on Wayland or `xclip` on X11, saves it under `~/.rig/pasted` (up to 8 MB, recognized by its bytes), shows `[image: …]` in the composer and sends the picture inline to the model; macOS keeps AppleScript and Windows keeps PowerShell (ARCHITECTURE.md L7, B13, R10).
- Derive the spec task code from each project's name, up to four ASCII alphanumeric characters uppercased (`RIG-<n>` in this repository, `FLOW-<n>` in `flowdown`), for frontmatter ids, filenames `spec/tasks/<CODE>-<n> - <Title>.md`, INDEX.md task entries, the fixed templates, and spec validation (ARCHITECTURE.md C5, B3, B5). `DECISION-<n>` and `RESEARCH-<n>` are unchanged.
- Parallel work inside every phase, with no new tools or extra stages: a standing five-job workflow block and a bounded `<spec_data>` pointer in the context keep the current task, architecture rules and next check in the prompt even when validation is clean; `agents` now defaults to fanning out independent reads, checks, reviews and disjoint file changes (one writer per file), `--plan` waves may split disjoint steps, and `--review` runs three fresh-context lenses in parallel and merges their grounded findings in the same two rounds (ARCHITECTURE.md C4, C5, K10, B3).
- Strengthen the spec templates and creation path: `rig spec new decision|research "<title>"` writes the next numbered file from its fixed template, `rig spec -C DIR` selects the project, init checks every target before creating anything, the architecture template documents contracts, non-goals and the rule-change trigger, INDEX.md carries task and decision backlog sections, and validation checks substantive content as well as headings (ARCHITECTURE.md C5, B3, B5).
- Template-backed project spec (ARCHITECTURE.md C5, K10, B3, B5): `spec/told/` holds five fixed skeletons (`index.md`, `architecture.md`, `task.md`, `decision.md`, `research.md`); `rig spec init|validate` creates or checks `spec/INDEX.md`, `spec/ARCHITECTURE.md` and the numbered `tasks/`, `decisions/`, `research/` files with no model call. `--spec auto|on|off` triages a plain goal without a model call, asks the gate before initializing `spec/` on a real task, appends validation problems as `<spec_data>`, and lets `rig spec validate` count as a check under `--control`. No new tool and no change to the exit codes or `--json` events.
- Raise the release binary's hard cap from 7 MiB to 10 MiB; `scripts/check --only size` still warns past 6 MiB (owner decision, 2026-12-30).
- `--plan` drafts a two-level plan in a fresh context, validates it before execution (one repair call on problems), runs each ready wave from the dependency graph (reads batched, changes serial through the gate, `DONE:` step ids confirmed against the wave, plan text in `<plan_data>`), writes a working file in the session directory for the person (its path is private to rig, so the model reads the plan in the wave data), and replans on control stagnation (at most two replans, then `AwaitPerson`); no new tool (ARCHITECTURE.md F1, K9, K11, C10).
- First incremental revision toward the five-part architecture (ARCHITECTURE.md F1-F5, K11, K12): `--control` enforces a state machine on tool calls and appends its transitions to the session journal so a resumed run rebuilds its state; `--review` asks a fresh-context model to check finished work and feeds grounded findings back once; `rig plan` validates, lists ready steps, shows a milestone's detail and computes a replan; `rig memory` loads rules, searches scoped lessons, writes one lesson and maintains expiry; session events are appended as JSON Lines. No new tool, no change to the exit codes or `--json` events.
- Fix the selection review findings: a drag over blank cells or a lone click no longer hijacks Ctrl-C, Ctrl+G keeps the transcript instead of wiping it, and a width resize clears an active selection so its coordinates stay aligned (ARCHITECTURE.md L7, K2).
- A single click (including on a wide character's second cell) or a click on the live area is no longer a selection and no longer hijacks Ctrl-C: with no real selection, Ctrl-C clears a draft first and a second Ctrl-C confirms quit; Ctrl-C with a real visible selection still copies (ARCHITECTURE.md L7, K2).
- Own transcript selection in the interface instead of leaving it to the terminal's scrollback (ARCHITECTURE.md L7, K2): an alternate-screen viewport captures SGR mouse events, highlights content rows in reverse video, and copies clean plain text plus optional rich HTML through the system clipboard with OSC 52 as fallback. Ctrl-C, Ctrl-Shift-C and Ctrl-Y copy the selection without stopping a running task; with no selection Ctrl-C still stops it.
- Show how full the model's context window is in the session footer as a whole percent over its
  compact size (`2%/1M`, `14%/983k`): the last request's `input_tokens + output_tokens` over the
  model's `limit.input`, updated after every model turn, replacing the old task-end `context left`
  indicator (ARCHITECTURE.md W1, W2, R2, R6).

## 0.2.3

- Ship one install command per supported system: `curl -fsSL https://raw.githubusercontent.com/DragonL57/rig/main/scripts/install.sh | sh` on Linux x64 and `irm https://raw.githubusercontent.com/DragonL57/rig/main/scripts/install.ps1 | iex` on Windows x64, both checking the release's `SHA256SUMS` and shipped as release assets. Builds, release archives and the container image are Linux x64 and Windows x64 only; the npm channel and macOS and ARM builds are removed.

## 0.2.2

- Write replies in the plain Human Writing style by default: answer first, short active sentences,
  exact facts, paths and commands, no filler (ARCHITECTURE.md C7). Where the interface draws an
  answer, `<answer_format>` now carries `context/human.md`, which maps that structure onto
  flowdown's native forms so steps, choices, callouts, figures, code and sources render without
  markup on screen (ARCHITECTURE.md C4, L7; lean runs keep their short core rules, K10).

## 0.2.1

- A choice saved with `/login` or `/model` inherits into every new session and is no longer
  displaced by an ambient `RIG_PROVIDER`, `RIG_MODEL` or `RIG_REASONING` exported by the surrounding
  shell or agent; explicit flags and ambient values in one-task runs (`rig exec`, `-p`, CI) still
  override it (A4, K5).
- Add `"mode"` in `~/.config/rig/settings.json` to choose the mode a run starts in (e.g.
  `"bypass"`), overridden for one run by `--mode` or `-y` (ARCHITECTURE.md K5).

## 0.2.0

- Add native `web_search` (Exa Search API) on `EXA_API_KEY` (ARCHITECTURE.md B1a, B6): gated
  `Needs::Open` effect sharing `--allow bash` / `-y` with HTTP MCP, summary naming the address and
  query, 20 s deadline, 1 MB response and 12,000 character output caps, key redaction from output
  and errors, control/bidi stripping, and non-http(s) URL dropping; `EXA_API_KEY` is hidden from
  commands and MCP programs.

## 0.1.0

- **rig, from scratch.** The agent, its terminal interface, ACP server, npm launcher, GitHub Action,
  installer, documentation and website are now named `rig` (version `0.1.0`), with no `llx` or
  `localix` product naming left in the tree. The binary is `rig`, the library is `rig`, the package
  is `rig-cli`, configuration and sessions live in `~/.config/rig` and `~/.rig`, environment
  variables start with `RIG_`, and ACP and ATIF report the name `rig`.
- **Old traces removed.** The retired `rig` 0.3.4 binary and its rendered harness home, old `llx`
  binaries, configuration, sessions and historical benchmark results are gone. The demo film and
  README figure were regenerated from the rebranded terminal recording.
