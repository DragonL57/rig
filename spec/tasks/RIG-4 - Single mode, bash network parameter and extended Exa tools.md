---
id: RIG-4
title: Single mode, bash network parameter and extended Exa tools
status: Done
created_date: 2026-12-31T10:20:00Z
updated_date: 2026-12-31T18:00:00Z
---

## Description
Replace rig's modes, rules and approval prompts with one allow-everything mode while keeping the
OS sandbox for `bash`. Add a `network: true` parameter to `bash` (default `false`) so the model
opts into internet access only when needed, running outside the sandbox with normal access on
Linux and macOS. Add `web_fetch` (`POST /contents`) and `find_similar` (`POST /find_similar`) beside
`web_search` on `EXA_API_KEY`. Remove mode text from the context and `--help`, leaving the full
prompt, tool specs and instruction loading unchanged.

## Acceptance Criteria
- [x] #1 No `--mode`, `-y`, `--yes`, `--allow`, `--deny`, `/mode`, Shift+Tab mode cycling or approval prompts; no mode text in the context or `--help`. Check: `RIG_MODEL=hy4-flash RIG_REASONING_EFFORT=max scripts/check`
- [x] #2 `bash` runs confined with no network by default; `network: true` runs outside the sandbox with network access on Linux and macOS. Check: `cargo test -p tools shell::sandbox` and `RIG_MODEL=hy4-flash RIG_REASONING_EFFORT=max scripts/check`
- [x] #3 `web_search`, `web_fetch` and `find_similar` are offered in the full tool set, hide `EXA_API_KEY`, strip control/bidi characters, drop non-http(s) URLs and keep the 20 s / 1 MB / 12,000-char bounds. Check: `cargo test -p tools websearch`
- [x] #4 The full prompt, tool specs and instruction loading are unchanged; only mode text is dropped. Check: `RIG_MODEL=hy4-flash RIG_REASONING_EFFORT=max scripts/check`

## Decisions
- Keep the OS sandbox with `network: true` instead of retiring the sandbox: decided | user

## Touched rules
- L4-ARCH
- L5-TEST
- M1-SINGLE
- M2-SANDBOX
- M3-EXA

## Evidence
- #1 `RIG_MODEL=hy4-flash RIG_REASONING_EFFORT=max scripts/check`: 13 passed in 161s (fmt, clippy, test, windows, mcp, site, action, shellcheck, actionlint, examples, skill, mdlinks, secrets).
- #1 `cargo test -p rig-cli --test all`: 506 passed, 0 failed, 19 ignored.
- #2 `cargo test -p tools mcp::engine`: `a_command_can_ask_for_the_network` passed.
- #3 `cargo test -p tools websearch`: 19 passed, 0 failed.
- #4 `cargo test -p rig-cli --test all suite::gallery:: -- --ignored`: 18 passed, 0 failed.

## Final Summary
One allow-all mode with no approval prompts, rules or mode switching. `bash` stays in the OS
sandbox without network by default and takes `network: true` to run outside it, including from an
`mcp` program's `sh`. Exa's `web_search`, `web_fetch` and `find_similar` share one gated exchange
with key hiding, untrusted-data cleaning and the 20 s / 1 MB / 12,000-character bounds. Mode text
is gone from the context, `--help`, docs, examples and the GitHub Action; the full system prompt,
tool specs and instruction loading are unchanged. Tests and docs were updated across the
workspace, with every test passing under ambient `RIG_*` settings.
