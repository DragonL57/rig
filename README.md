<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="site/public/logo.svg">
    <img src="site/public/logo-light.svg" width="72" height="72" alt="Localix CLI">
  </picture>
</p>

<h1 align="center">Localix CLI</h1>

<p align="center">
  <strong>A lightweight, high-performance coding agent for your terminal, editor and CI</strong>
</p>

<p align="center">
  One Rust binary of 5 to 7 MB, and no background daemon. Ready to type in 7.1 ms, with 14 MB of memory at rest.<br>
  It runs any model you pick, in your terminal, in Zed or VS Code over ACP, or in CI to review pull and merge requests.
</p>

<p align="center">
  <a href="https://github.com/localixai/localix-cli/actions/workflows/ci.yml"><img src="https://github.com/localixai/localix-cli/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI status"></a>
  <a href="https://github.com/localixai/localix-cli/releases/latest"><img src="https://img.shields.io/github/v/release/localixai/localix-cli?color=black&label=release" alt="Latest release"></a>
  <a href="https://github.com/localixai/localix-cli/stargazers"><img src="https://img.shields.io/github/stars/localixai/localix-cli?color=black&label=stars" alt="GitHub stars"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-black" alt="MIT License"></a>
  <img src="https://img.shields.io/badge/macOS%20%C2%B7%20Linux%20%C2%B7%20Windows%20beta-black" alt="macOS, Linux and Windows in beta">
</p>

<p align="center">
  <a href="#quick-start">Quick start</a> ·
  <a href="#in-ci-and-code-review">In CI</a> ·
  <a href="#at-your-terminal">At your terminal</a> ·
  <a href="#in-your-editor">In your editor</a> ·
  <a href="#in-other-agents">Other agents</a> ·
  <a href="#documentation">Docs</a> ·
  <a href="https://cli.localix.ai">cli.localix.ai</a> ·
  <a href="README.zh-CN.md">简体中文</a>
</p>

<p align="center">
  <a href="https://cli.localix.ai">
    <img src="docs/assets/benchmarks.png" alt="llx beside seven other coding agents: ready to type in after 7.1 ms with 14 MB of memory and 4.7 MB on disk, and three jobs done in 41 s for 2.2 cents. The tables below have every figure" width="880">
  </a>
</p>

## The same jobs on one model

Eight agents did three jobs on DeepSeek V4.1 Flash (the December 14 release), on DeepSeek's own host and at low effort. The median time of a run, 2026-12-25 (Freehand and jcode 2026-12-29):

| Agent | 74 calls to an MCP server | Nine bugs to mend | Six modules to write | Price of the three |
| :-- | --: | --: | --: | --: |
| **llx 0.16.0** | **8.0 s** | **18 s** | **14 s** | **2.2¢** |
| OpenCode 2.6.7 | 10 s · 1.3× | 33 s · 1.8× | 48 s · 3.4× | 2.8¢ · 1.3× |
| Claude Code 2.1.358 | 23 s · 2.8× | 39 s · 2.1× | 45 s · 3.1× | 3.3¢ · 1.5× |
| jcode 1.12.0 | 21 s · 2.6× | 44 s · 2.4× | 42 s · 2.9× | 2.9¢ · 1.3× |
| pi 1.11.0 | 30 s · 3.7× | 29 s · 1.6× | 51 s · 3.6× | 2.3¢ · 1.0× |
| Freehand 0.2.1 | 46 s · 5.8× | 37 s · 2.0× | 38 s · 2.6× | **2.2¢** · 1.0× |
| Copilot CLI 1.0.129 | 24 s · 3.0× | 64 s · 3.5× | 55 s · 3.8× | 3.9¢ · 1.8× |
| Codex CLI 0.180.0 | 20 s · 2.5× | 48 s · 2.6× | 122 s · 8.5× | 4.7¢ · 2.1× |

Every run was solved. A model writes one word after another, so six modules written in one reply take as long as all six together. llx has the model name the parts that need nothing of each other and does them [at the same time](docs/tools.md#split). Each part reads its own files at the full price, but a session starts [from the cache](docs/usage.md#the-prompt-cache) of the one before it, so llx did the three jobs for what Freehand did, the cheapest of the others. `"split": false` in `settings.json` turns the parts off.

llx ran nine hours after the others, and Freehand and jcode four days after llx, with no llx beside them to tell how fast the host was then. An older build of llx, which had run beside the first five, was run again beside 0.16.0 and took 82 s for the three jobs, where it had taken 78 s: the six modules went faster (42 s after 47 s), the other two jobs slower (8.1 s after 6.7 s, 31 s after 24 s).

<sub>Ten runs of each job for llx, three for the others, but two of the MCP job for OpenCode and five for pi, which took 9 to 38 s. Every agent had a clean home with the settings it comes with. The MCP server took 200 ms a call, as one across the network does. The price is the host's. Freehand has one tool, bash: there the model wrote a script that made the calls one after another, each starting the server anew ([its runs](benchmark/compare/2026-12-29-freehand.json), and [jcode's](benchmark/compare/2026-12-29-jcode.json)). On its own GPT models Codex calls MCP servers from a program, as llx, OpenCode and pi do here; on this one it does not. Every run: [benchmark/compare](benchmark/compare/2026-12-25.json), and the older llx's [beside the others](benchmark/compare/2026-12-25-before-split-0530.json) and [beside 0.16.0](benchmark/compare/2026-12-25-before-split-1448.json); the script and how it is kept fair: [benchmark](benchmark/README.md#popular-agents-one-model).</sub>

## Measured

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

<sub>¹ Plus its `app-server` daemon, which was already running and is not counted. ² Plus Node.js. ³ In four processes, its background server started again at each launch; 48 ms with the server already up. ⁴ Measured 2026-12-19. ⁵ Plus Python. Raw runs and script (`uv run --with pyte benchmark/weight/footprint.py`): [benchmark/weight](benchmark/weight/README.md).</sub>

These are eight agents out of many: at least one smaller one, not in the table, starts faster and uses less memory than llx.

<p align="center">
  <a href="https://cli.localix.ai">
    <img src="docs/assets/demo.gif" alt="llx fixing a failing test, switching models, running two parallel agents, and rendering formatted terminal answers" width="880">
  </a>
</p>

## Quick start

**1. Install** on macOS or Linux (`llx.sh` is this project's short install link; the script verifies the binary against `SHA256SUMS`):

```bash
curl -fsSL https://llx.sh/install | sh
```

Or with npm (Node 18+): `npm i -g @localix-ai/llx` (or try via `npx @localix-ai/llx`). Update with `llx --update` or `npm i -g @localix-ai/llx@latest`. On Windows, in beta: unpack `llx.exe` from the [latest release](https://github.com/localixai/localix-cli/releases/latest) next to [Git for Windows](https://gitforwindows.org), whose bash runs its commands ([Windows](docs/install.md#windows)). More ways (mise, cargo-binstall, cargo, Docker): [Installing llx](docs/install.md).

**2. Run and sign in:**

```bash
cd your-project && llx
```

Run `/login` for a ChatGPT sign-in, OpenRouter, or a compatible provider from the `models.dev` catalog (local servers like Ollama, LM Studio, and `llama-server` need no key), then ask: `the median test fails, fix it`. `llx doctor` checks what is missing.

## Why llx

llx is a model in a loop over five tools: `bash`, `apply_patch`, `ask`, `agents` and `jobs`, and a sixth, `mcp`, where it has MCP servers to call. It reads, searches and runs your checks through the shell, and changes files with patches.

- **Independent pieces at the same time.** A model writes one word after another. When a job is several modules, failing test files or pages, llx has copies of the conversation do them all at once, each held to its own test, then checks the whole ([split](docs/tools.md#split)).
- **Fast and small.** One Rust binary, under 4 MB compressed, with no runtime to install. Each agent it starts is a thread of the same process and adds about 1 MB ([measured](#what-each-more-agent-costs)).
- **Built from the ground up.** The core pieces run on Rust libraries built specifically for agents: [flowdown](https://github.com/localixai/flowdown) streams Markdown and terminal widgets with zero parser dependencies, [flowschema](https://github.com/localixai/flowschema) validates JSON Schema without allocating, and [flowapi](https://github.com/localixai/flowapi) generates typed ACP and MCP schemas. CI fails if the release binary for macOS or Linux grows past its limit.
- **A long session goes on, whatever the window.** As a conversation nears its size, llx takes out what is needed least and keeps it in a file the model can search, with no model asked. Or have the model sum the work up instead: `/autocompact` shows both ([how each works](docs/usage.md#a-long-conversation)).
- **It sees what its tools give.** A screenshot an MCP server takes, a chart in the project, a PDF: the model sees the picture itself, in the size it reads best, a page's long screenshot in parts and many pictures on one sheet ([pictures](docs/tools.md#pictures-and-pdfs)).
- **Sandboxed by default.** Commands run in the OS sandbox with no network. On macOS they write only inside the project (never `.git`); on Linux commands only read while file changes go through patches; on Windows, which has no sandbox for them, each command asks first. Anything outside asks first ([modes and trust](docs/modes.md)).
- **Models from `models.dev` + local servers.** Use a ChatGPT sign-in, OpenRouter, your own key for compatible `models.dev` providers, or Ollama / LM Studio / `llama-server` ([models](MODELS.md)). A model on your machine is asked [the lean way](docs/usage.md#the-lean-way): a quarter of the prompt, and the session says how fast it reads and writes.
- **Made for CI.** The same binary reviews pull and merge requests, answers `@llx` in a thread, returns JSON Schema output with CI exit codes, and strips your model key from every command it runs ([in CI](#in-ci-and-code-review)).

## In CI and code review

`llx exec` runs one task and prints the answer (or JSON matching `--schema`), returning exit codes your pipeline can branch on (0 done, 1 no data, 2 out of turns/time/budget, 3 error). It works through `bash` with `gh`, `git` and your project's tools, with no built-in prompt, so the same task runs anywhere there is a shell.

- **Where it runs:** GitHub Action `localixai/localix-cli@v0`, image `ghcr.io/localixai/localix-cli` (Linux x86_64 and arm64), or the install script (under 4 MB compressed).
- **What it does:** PR/MR review with inline comments, `@llx` replies, issue triage, failed-run explanations, release notes ([examples](examples/README.md)).
- **Key isolation:** your key is stripped from every command's environment, and the posting job holds no model key ([two-job pattern](docs/ci.md#the-two-job-pattern)).

```yaml
- uses: localixai/localix-cli@v0
  id: llx
  env:
    OPENROUTER_API_KEY: ${{ secrets.OPENROUTER_API_KEY }}
    GH_TOKEN: ${{ github.token }} # read-only; a second job posts the answer
    PR: ${{ github.event.pull_request.number }}
  with:
    model: anthropic/claude-haiku-5.5
    allow: bash
    schema: '{"type":"object","properties":{"summary":{"type":"string"}},"required":["summary"]}'
    prompt: |
      Review pull request #$PR with gh and git. Run something to confirm a problem
      before you report it.
```

[CI guide](docs/ci.md) · [Reference](docs/reference.md) · [Compared](docs/compare.md)

## At your terminal

Finished output goes to your terminal's scrollback. Up to eight agents work at once as threads of one `llx` process, and up to eight sessions run side by side in a project (`←` to switch). Answers stream through [flowdown](https://github.com/localixai/flowdown) with diffs, tables, code under file names, and optional keyboard widgets.

<p align="center">
  <img src="docs/assets/files-dark.svg" alt="An answer as llx draws it in a terminal: a file tree, code under its file's name, a diff, a formula, a quote with its source and a footnote" width="49%">
  <img src="docs/assets/report-dark.svg" alt="An answer as llx draws it in a terminal: figures side by side, a table, a task list, the case for and against, and sources by number" width="49%">
</p>

Every key, command, session, and `agents` detail: [Using llx](docs/usage.md#in-a-session) · [Tools](docs/tools.md#agents).

## In your editor

Point any ACP v1/v2 client (Zed, Localix Code for VS Code, Neovim, Emacs, or `acpx`) at **`llx acp`**, with no daemon or editor-specific build needed. Supports sign-in from the editor, child agent sessions, and local/remote MCP servers. [Editor setup](docs/editors.md) · [ACP reference](docs/reference.md#llx-acp).

## Plugins llx loads

Apart from the Claude Code plugin below, llx itself loads [Agent Plugins](https://github.com/agentplugins/agent-plugins-spec) 1.1.0 (`plugin.json` with `skills/`, `mcp.json`, and `hooks.json`) via `--plugin-dir` or `plugins` in `~/.config/llx/settings.json`; a repository never loads its own. A plugin's hooks and local servers run with your rights, outside the sandbox ([more](docs/usage.md#plugins)). MCP servers (stdio and Streamable HTTP) are called by short programs the model writes, many calls in one step ([`mcp`](docs/tools.md#mcp)).

## In other agents

Other coding agents (Claude Code, Codex, Cursor, Gemini CLI, OpenCode) or scripts can also call `llx` as a helper to offload reading tasks to another model or run quick judgments (`llx decide`). First install the `llx` binary above and configure a provider (or local server); `llx decide` calls `~typesafe/jev-latest` on OpenRouter.

In **Claude Code**:

```text
/plugin install llx --marketplace localixai/localix-cli
```

On an older Claude Code: `/plugin marketplace add localixai/localix-cli`, then `/plugin install llx@llx`. For other agents: `npx skills add localixai/localix-cli`. Calls that send code to a model go through the host agent's normal permission prompt. [Details →](docs/agents.md)

## What each more agent costs

An agent llx starts is a thread of the same process. A stand-in model told `llx exec` to start agents, each running a command, and the memory of llx 0.16.0 while they all worked was (2026-12-26):

| Agents working | llx's memory | Each agent |
| --: | --: | --: |
| 0 | 9.8 MB | |
| 1 | 10.8 MB | 1.0 MB |
| 3 | 12.2 MB | 0.8 MB |
| 6 | 14.0 MB | 0.7 MB |

<sub>Medians of three runs, in which one agent cost between 0.7 and 1.0 MB. The stand-in's conversations are a few lines long, and a real agent adds what its conversation holds. `python3 benchmark/weight/agents_memory.py` repeats it, with no key.</sub>

## When not to use llx

- You want one polished desktop/IDE ecosystem with built-in browser/computer control: larger agents ship more tooling out of the box.
- You want a sandbox on Windows: there is none llx can use there, so it asks about each command instead of confining it.

## Documentation

All of it is also on [cli.localix.ai/docs](https://cli.localix.ai/docs).

| Guide | What it holds |
| :-- | :-- |
| [Installing llx](docs/install.md) | The install script, other ways, pinning a release, signing in |
| [Using llx](docs/usage.md) | The command line, a session key by key, models and local hosts, sessions, project instructions |
| [Modes and trust](docs/modes.md) | Modes, rules, approvals, the sandbox and its boundaries |
| [Tools](docs/tools.md) | The tools: `bash`, `apply_patch`, `ask`, `agents`, `jobs`, and `mcp` with MCP servers |
| [Editor setup](docs/editors.md) | Connect Zed, VS Code, Neovim, Emacs or another ACP client directly to `llx` |
| [CI](docs/ci.md) · [Recipes](docs/recipes.md) · [Examples](examples/README.md) | The GitHub Action, the two-job pattern, shell recipes, ready-made workflows |
| [In other agents](docs/agents.md) | Helpers on any model, `llx decide`, the skill |
| [Reference](docs/reference.md) · [Compared](docs/compare.md) | Exit codes, `--json` events, `llx decide`, `llx acp`; the action beside other agents' actions |
| [Architecture](ARCHITECTURE.md) · [Models](MODELS.md) · [Changelog](CHANGELOG.md) | The layers and their rules, the model catalog, what changed |

## Support

llx is free and made by a small lab without investors. If it saves you time, you can [buy us a coffee](https://buymeacoffee.com/localix).

Questions, ideas and what you built are welcome on Reddit, in [r/LocalixLab](https://www.reddit.com/r/LocalixLab/).

## Contributing

Start with [CONTRIBUTING.md](CONTRIBUTING.md) and [ARCHITECTURE.md](ARCHITECTURE.md). Report vulnerabilities as [SECURITY.md](SECURITY.md) describes.

## License

llx is open source under the [MIT License](LICENSE), made by [Localix Lab](https://localix.ai).
