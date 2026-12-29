# Weight

What an agent costs before it does any work, and what each more agent costs llx. No model is
called and no key is needed; the numbers in the [README](../../README.md#measured) come from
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

## Each more agent

```bash
python3 benchmark/weight/agents_memory.py --llx target/release/llx
```

A stand-in model on 127.0.0.1 tells `llx exec` to start N agents, each running a 12-second
command, and llx's resident memory is read while all of them work; N = 0 is the same task with
no agent. llx keeps six agents open at most. The stand-in's conversations are a few lines; a real
agent adds what its conversation holds.
