# Changelog

## Unreleased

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
