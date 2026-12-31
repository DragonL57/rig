---
id: DECISION-2
title: Single allow-all mode, bash network parameter and extended Exa tools
date: 2026-12-31
---

## Context
Rig had three built-in modes (`default`, `plan`, `bypass`), custom modes from `settings.json`,
`--allow`/`--deny` rules, terminal and ACP approval prompts, and a `bash` `escalate` parameter
that asked the person to lift the sandbox. `web_search` was the only Exa capability exposed,
even though Exa offers `/contents` (`web_fetch`) and `/find_similar` (`find_similar`), and `bash`
ran with no network unless escalated. The owner asked for pi's simpler posture: one mode, no
approvals, more capable tools, and lean context that still fits the five-job harness.

## Decision
Remove modes, mode switching, allow/deny rules and approval prompts (spec/ARCHITECTURE.md
M1-SINGLE). Keep the operating system's sandbox (M2-SANDBOX): `bash` defaults to confined
commands with no network so ordinary runs and tests stay safe, and takes `network: true` when the
model needs internet access, which runs it outside the sandbox with your normal access on systems
that have one (M2-SANDBOX). Expose three Exa tools on `EXA_API_KEY` through the `web` port:
`web_search` (`POST /search`), `web_fetch` (`POST /contents`) and `find_similar`
(`POST /find_similar`), sharing key hiding, untrusted-data stripping, the 20 s deadline, the
1 MB answer cap and the 12,000-character output bound (M3-EXA). Keep the full prompt, tool specs
and instruction loading; remove only mode text from the context and `--help`.

## Alternatives
- Retire the sandbox and let `bash` run unrestricted by default (the first proposal): rejected
  by the owner, who wants the sandbox kept for safe runs and tests.
- Keep modes and add a `--deny` escape hatch: rejected, because the owner wants one mode and no
  approval prompts.
- Add a separate `web_fetch` tool without `/find_similar`: rejected, because the Exa API's
  other endpoints are useful and `bash` can reach Exa directly with `network: true`.

## Consequences
No approval UI, `/mode`, Shift+Tab cycling, `<mode_change>` notes or rule parsing remain. The
model chooses `network: true` on `bash` when needed; confined commands still cannot open sockets.
Commands on Windows, where there is no OS sandbox, run with the person's normal access. Existing
mode and approval tests are retired; new failing-first tests cover the network parameter, the
three Exa tools and the absence of mode text.

## Touched rules
- L4-ARCH
- L5-TEST
- M1-SINGLE
- M2-SANDBOX
- M3-EXA
