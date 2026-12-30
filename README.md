<h1 align="center">Rig CLI</h1>

<p align="center">
  <strong>A lightweight, high-performance coding agent for your terminal, editor and CI</strong>
</p>

<p align="center">
  One Rust binary of 5 to 7 MB, with no background daemon. It runs any model you pick.
</p>

<p align="center">
  <a href="https://github.com/DragonL57/rig/actions/workflows/ci.yml"><img src="https://github.com/DragonL57/rig/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI status"></a>
  <a href="https://github.com/DragonL57/rig/releases/latest"><img src="https://img.shields.io/github/v/release/DragonL57/rig?color=black&label=release" alt="Latest release"></a>
  <a href="https://github.com/DragonL57/rig/stargazers"><img src="https://img.shields.io/github/stars/DragonL57/rig?color=black&label=stars" alt="GitHub stars"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-black" alt="MIT License"></a>
  <img src="https://img.shields.io/badge/Linux%20x64%20%C2%B7%20Windows%20x64-black" alt="Linux x64 and Windows x64">
</p>

<p align="center">
  <a href="#quick-start">Quick start</a> ·
  <a href="#benchmarks">Benchmarks</a> ·
  <a href="#in-ci">CI</a> ·
  <a href="#in-your-editor">Editors</a> ·
  <a href="https://github.com/DragonL57/rig/tree/main/docs">Docs</a> ·
  <a href="README.zh-CN.md">简体中文</a>
</p>

<p align="center">
  <a href="https://github.com/DragonL57/rig">
    <img src="docs/assets/demo.gif" alt="rig in a terminal: six agents write six modules at once, a card with a slider and a live chart made from 253 calls to an MCP server changes the project at a press, then a summary with a formula and a table, and rig exec answering in JSON" width="880">
  </a>
</p>

<p align="center">
  <sub>One real session of rig 0.1.0 on gpt-6.1-terra, the model's waits sped up</sub>
</p>

## Quick start

```bash
# Linux x64
curl -fsSL https://raw.githubusercontent.com/DragonL57/rig/main/scripts/install.sh | sh
```

```powershell
# Windows x64 (PowerShell)
irm https://raw.githubusercontent.com/DragonL57/rig/main/scripts/install.ps1 | iex
```

```bash
cd your-project && rig
```

Type `/login` to pick a model, then ask: `the median test fails, fix it`. Your choice of model and
reasoning is saved in `~/.config/rig/settings.json` and every new session inherits it, even when
the surrounding shell exports `RIG_MODEL`; `--model` or `RIG_MODEL` in `rig exec` still overrides
it for one run. [Install guide and other ways to install](docs/install.md).

## What it does

- **Works on independent pieces at once.** Several modules, failing test files or pages are each done by a copy of the conversation and held to their own test ([split](docs/tools.md#split)).
- **Runs any model.** A ChatGPT sign-in, OpenRouter, your key for a provider from `models.dev`, or Ollama, LM Studio and `llama-server` on your machine, which are asked [the lean way](docs/usage.md#the-lean-way) ([models](MODELS.md)).
- **Keeps commands in a sandbox.** They have no network and cannot write outside the project; anything further asks first. Windows has no sandbox, so there each command asks ([modes and trust](docs/modes.md)).
- **Goes on when the window is full.** What is needed least moves to a file the model can search ([long conversations](docs/usage.md#a-long-conversation)).
- **Sees pictures and PDFs.** A screenshot from an MCP server, a chart in the project ([pictures](docs/tools.md#pictures-and-pdfs)).
- **Takes MCP servers and plugins.** The model calls servers from short programs, many calls in one step ([`mcp`](docs/tools.md#mcp)), and [Agent Plugins](docs/usage.md#plugins) add skills and hooks.

## Benchmarks

No benchmarks are recorded yet for rig 0.2.3; see [Benchmark](benchmark/README.md) to run them.

## At your terminal

Up to eight agents work at once, and up to eight sessions stand side by side in a project. Answers are drawn as they are written, formulas, charts and tables included. With `"widgets": true` in `~/.config/rig/settings.json` an answer can also hold sliders, switches and buttons you work from the keyboard, as in the film above. Set `"mode": "bypass"` in the same file to start every run without approvals; `--mode` and `-y` override it for one run ([modes and trust](docs/modes.md)). In `plan`, commands stay in the read-only sandbox while a read-only `web_search` runs without asking ([tools](docs/tools.md#web_search)).

Rig writes in plain words. It gives you the answer first, uses short sentences, and keeps every fact, path, and command exact. Steps, choices, callouts, figures, code, and sources are drawn with native terminal rendering, so no markup characters show on screen.

Select text in the transcript with the mouse as you would in a document; a lone click is not a selection. With a real selection, press Ctrl-C, Ctrl-Shift-C or Ctrl-Y to copy clean text with its formatting without stopping a running task: soft wraps are joined, hard line breaks, indentation and code stay as they were written, and pasting into a rich editor keeps the formatting. With no selection, Ctrl-C clears what you typed first (↑ brings the discarded draft back, `↑ brings it back · ctrl-c again to quit`) and a second Ctrl-C quits, or stops a running task (a second Ctrl-C then quits).

<p align="center">
  <img src="docs/assets/files-dark.svg" alt="An answer as rig draws it in a terminal: a file tree, code under its file's name, a diff, a formula, a quote with its source and a footnote" width="49%">
  <img src="docs/assets/report-dark.svg" alt="An answer as rig draws it in a terminal: figures side by side, a table, a task list, the case for and against, and sources by number" width="49%">
</p>

[Every key and command](docs/usage.md#in-a-session)

## In CI

`rig exec` runs one task, prints the answer or JSON matching your schema, and ends with an exit code the pipeline can branch on. The prompt is yours: review a pull request, triage an issue, explain a failed run. Your model key is stripped from every command it runs.

```yaml
- uses: DragonL57/rig@v0
  id: rig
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

[CI guide](docs/ci.md) · [Ready-made workflows](examples/README.md) · [Beside other agents' actions](docs/compare.md)

## In your editor

Zed, VS Code, Neovim, Emacs and other ACP clients run rig as their agent with the command `rig acp`. [Editor setup](docs/editors.md)

## In other agents

Claude Code, Codex, Cursor and others can hand rig a task on another model, or a quick yes or no (`rig decide`). With `rig` installed, in Claude Code:

```text
/plugin install rig --marketplace DragonL57/rig
```

Elsewhere: `npx skills add DragonL57/rig`. [Details](docs/agents.md)

## When not to use rig

- You want browser and computer control or a desktop app out of the box: larger agents ship more.
- You want a sandbox on Windows.
- You want the very lightest: at least one smaller agent starts faster and uses less memory.

## Documentation

- **Use:** [Install](docs/install.md) · [Using rig](docs/usage.md) · [Modes and trust](docs/modes.md) · [Tools](docs/tools.md) · [Editors](docs/editors.md) · [Other agents](docs/agents.md)
- **Automate:** [CI](docs/ci.md) · [Recipes](docs/recipes.md) · [Examples](examples/README.md) · [Reference](docs/reference.md)
- **Look inside:** [Architecture](ARCHITECTURE.md) · [Models](MODELS.md) · [Benchmark](benchmark/README.md) · [Changelog](CHANGELOG.md)

rig is built on these Rust libraries: [flowdown](https://github.com/localixai/flowdown) for Markdown, [flowschema](https://github.com/localixai/flowschema) for JSON Schema, [flowapi](https://github.com/localixai/flowapi) for protocol types.

## Contributing

Questions and ideas: [open an issue](https://github.com/DragonL57/rig/issues/new/choose). Code: [CONTRIBUTING.md](CONTRIBUTING.md). Vulnerabilities: [SECURITY.md](SECURITY.md).

[MIT License](LICENSE).
