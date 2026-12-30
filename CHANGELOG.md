# Changelog

## Unreleased

- Fix the selection review findings: a drag over blank cells or a lone click no longer hijacks Ctrl-C, Ctrl+G keeps the transcript instead of wiping it, and a width resize clears an active selection so its coordinates stay aligned (ARCHITECTURE.md L7, K2).
- A single click (including on a wide character's second cell) or a click on the live area is no longer a selection and no longer hijacks Ctrl-C: with no real selection, Ctrl-C clears a draft first and a second Ctrl-C confirms quit; Ctrl-C with a real visible selection still copies (ARCHITECTURE.md L7, K2).
- Own transcript selection in the interface instead of leaving it to the terminal's scrollback (ARCHITECTURE.md L7, K2): an alternate-screen viewport captures SGR mouse events, highlights content rows in reverse video, and copies clean plain text plus optional rich HTML through the system clipboard with OSC 52 as fallback. Ctrl-C, Ctrl-Shift-C and Ctrl-Y copy the selection without stopping a running task; with no selection Ctrl-C still stops it.
- Show how full the model's context window is in the session footer as a whole percent over its
  compact size (`2%/1M`, `14%/983k`): the last request's `input_tokens + output_tokens` over the
  model's `limit.input`, updated after every model turn, replacing the old task-end `context left`
  indicator (ARCHITECTURE.md W1, W2, R2, R6).
- Allow `web_search` without asking in read-only modes (`plan`): it sends a query off the machine
  and changes nothing here, while commands stay in the read-only sandbox and `--deny` rules still
  refuse it (ARCHITECTURE.md K5, B1a, B6, A1, C5).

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
