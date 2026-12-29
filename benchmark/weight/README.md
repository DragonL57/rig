# Weight

What an agent costs before it does any work, and what each more agent costs llx. No model is
called and no key is needed; the numbers in the [README](../../README.md) come from
here, and every run of them is in [2026-12-26.json](2026-12-26.json) for llx, in
[2026-12-29.json](2026-12-29.json) for Freehand and in [2026-12-21.json](2026-12-21.json) for the others (the runs before it in
[2026-12-19.json](2026-12-19.json)).

## Start, memory, size

```bash
uv run --with pyte benchmark/weight/footprint.py --runs 10 --json /tmp/footprint.json
uv run --with pyte benchmark/weight/footprint.py --agent llx=target/release/llx --agent claude
```

Each agent on the `PATH` (`llx`, `claude`, `codex`, `opencode`, `pi`, `gemini`, `copilot`, `freehand`,
or the ones you name) is started ten times in a pseudo-terminal of 100×30, as you start it, with no
prompt, and measured:

- **ready to type**: from the start until a probe typed once the first text shows (again every
  250 ms, for an agent that drops what was typed too early) is drawn back on the screen. The
  terminal's own echo is off, so only the agent can draw it;
- **memory at rest**: three seconds later, the resident memory of every process the start left:
  the agent, its children, and any process it detached whose executable is its own. A daemon
  that was already running before the start is not counted (Codex's `app-server`, say);
- **on disk**: the agent's binary, or its npm or Python package with its dependencies (Node.js and
  Python not counted).

The screen is read with `pyte`. Run it in a directory every agent already trusts: one that asks
whether to trust the folder never shows the probe, and is reported with no ready time.

### What it came to

Median of ten launches on Apple M5 (macOS 26), no model call: llx on 2026-12-26, Freehand on 2026-12-29, the others on 2026-12-21. Linux isn't measured yet.

| Agent | Ready to type | Memory at rest | On disk |
| :-- | --: | --: | --: |
| **llx 0.16.0** | **7.1 ms** | **14 MB** | **4.7 MB** |
| Codex CLI 0.179.0 | 68 ms · 9.6× | 74 MB¹ · 5.3× | 385 MB · 82× |
| jcode 1.11.7 | 154 ms³ · 22× | 98 MB³ · 7.1× | 182 MB · 39× |
| Claude Code 2.1.353 | 180 ms · 25× | 187 MB · 13× | 337 MB · 72× |
| Freehand 0.2.1 | 186 ms · 26× | 75 MB · 5.4× | 44 MB⁵ · 9.4× |
| pi 1.10.0 | 193 ms · 27× | 185 MB · 13× | 125 MB² · 26× |
| GitHub Copilot CLI 1.0.129 | 461 ms⁴ · 65× | 325 MB · 23× | 192 MB · 41× |
| OpenCode 1.19.5 | 2,159 ms · 304× | 873 MB · 63× | 361 MB · 77× |

<sub>¹ Plus its `app-server` daemon, which was already running and is not counted. ² Plus Node.js. ³ In four processes, its background server started again at each launch; 48 ms with the server already up. ⁴ Measured 2026-12-19. ⁵ Plus Python.</sub>

These are eight agents out of many: at least one smaller one, not in the table, starts faster and uses less memory than llx.

## Each more agent

```bash
python3 benchmark/weight/agents_memory.py --llx target/release/llx
```

A stand-in model on 127.0.0.1 tells `llx exec` to start N agents, each running a 12-second
command, and llx's resident memory is read while all of them work; N = 0 is the same task with
no agent. llx keeps six agents open at most. The stand-in's conversations are a few lines; a real
agent adds what its conversation holds.

An agent llx starts is a thread of the same process. llx 0.16.0, 2026-12-26:

| Agents working | llx's memory | Each agent |
| --: | --: | --: |
| 0 | 9.8 MB | |
| 1 | 10.8 MB | 1.0 MB |
| 3 | 12.2 MB | 0.8 MB |
| 6 | 14.0 MB | 0.7 MB |

<sub>Medians of three runs, in which one agent cost between 0.7 and 1.0 MB.</sub>
