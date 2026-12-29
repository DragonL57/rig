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
  One Rust binary of 5 to 7 MB, with no background daemon. It runs any model you pick.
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
  <a href="#benchmarks">Benchmarks</a> ·
  <a href="#in-ci">CI</a> ·
  <a href="#in-your-editor">Editors</a> ·
  <a href="https://cli.localix.ai/docs">Docs</a> ·
  <a href="README.zh-CN.md">简体中文</a>
</p>

<p align="center">
  <a href="https://cli.localix.ai">
    <img src="docs/assets/demo.gif" alt="llx in a terminal: six agents write six modules at once, a card with a slider and a live chart made from 253 calls to an MCP server changes the project at a press, then a summary with a formula and a table, and llx exec answering in JSON" width="880">
  </a>
</p>

<p align="center">
  <sub>One real session of llx 0.18.0 on gpt-6.1-terra, the model's waits sped up</sub>
</p>

## Quick start

```bash
curl -fsSL https://llx.sh/install | sh   # macOS and Linux; or: npm i -g @localix-ai/llx
cd your-project && llx
```

Type `/login` to pick a model, then ask: `the median test fails, fix it`. [Windows (beta) and other ways to install](docs/install.md).

## What it does

- **Works on independent pieces at once.** Several modules, failing test files or pages are each done by a copy of the conversation and held to their own test ([split](docs/tools.md#split)).
- **Runs any model.** A ChatGPT sign-in, OpenRouter, your key for a provider from `models.dev`, or Ollama, LM Studio and `llama-server` on your machine, which are asked [the lean way](docs/usage.md#the-lean-way) ([models](MODELS.md)).
- **Keeps commands in a sandbox.** They have no network and cannot write outside the project; anything further asks first. Windows has no sandbox, so there each command asks ([modes and trust](docs/modes.md)).
- **Goes on when the window is full.** What is needed least moves to a file the model can search ([long conversations](docs/usage.md#a-long-conversation)).
- **Sees pictures and PDFs.** A screenshot from an MCP server, a chart in the project ([pictures](docs/tools.md#pictures-and-pdfs)).
- **Takes MCP servers and plugins.** The model calls servers from short programs, many calls in one step ([`mcp`](docs/tools.md#mcp)), and [Agent Plugins](docs/usage.md#plugins) add skills and hooks.

## Benchmarks

<p align="center">
  <a href="benchmark/README.md#popular-agents-one-model">
    <img src="docs/assets/benchmarks.png" alt="llx beside seven other coding agents: ready to type in after 7.1 ms with 14 MB of memory and 4.7 MB on disk, and three jobs done in 41 s for 2.2 cents" width="880">
  </a>
</p>

<p align="center">
  <sub>Versions, runs and how it was measured: <a href="benchmark/weight/README.md#what-it-came-to">start, memory and disk</a> · <a href="benchmark/README.md#what-it-came-to">the three jobs</a></sub>
</p>

## At your terminal

Up to eight agents work at once, and up to eight sessions stand side by side in a project. Answers are drawn as they are written, formulas, charts and tables included. With `"widgets": true` in `~/.config/llx/settings.json` an answer can also hold sliders, switches and buttons you work from the keyboard, as in the film above.

<p align="center">
  <img src="docs/assets/files-dark.svg" alt="An answer as llx draws it in a terminal: a file tree, code under its file's name, a diff, a formula, a quote with its source and a footnote" width="49%">
  <img src="docs/assets/report-dark.svg" alt="An answer as llx draws it in a terminal: figures side by side, a table, a task list, the case for and against, and sources by number" width="49%">
</p>

[Every key and command](docs/usage.md#in-a-session)

## In CI

`llx exec` runs one task, prints the answer or JSON matching your schema, and ends with an exit code the pipeline can branch on. The prompt is yours: review a pull request, triage an issue, explain a failed run. Your model key is stripped from every command it runs.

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

[CI guide](docs/ci.md) · [Ready-made workflows](examples/README.md) · [Beside other agents' actions](docs/compare.md)

## In your editor

Zed, VS Code, Neovim, Emacs and other ACP clients run llx as their agent with the command `llx acp`. [Editor setup](docs/editors.md)

## In other agents

Claude Code, Codex, Cursor and others can hand llx a task on another model, or a quick yes or no (`llx decide`). With `llx` installed, in Claude Code:

```text
/plugin install llx --marketplace localixai/localix-cli
```

Elsewhere: `npx skills add localixai/localix-cli`. [Details](docs/agents.md)

## When not to use llx

- You want browser and computer control or a desktop app out of the box: larger agents ship more.
- You want a sandbox on Windows.
- You want the very lightest: at least one smaller agent starts faster and uses less memory.

## Documentation

- **Use:** [Install](docs/install.md) · [Using llx](docs/usage.md) · [Modes and trust](docs/modes.md) · [Tools](docs/tools.md) · [Editors](docs/editors.md) · [Other agents](docs/agents.md)
- **Automate:** [CI](docs/ci.md) · [Recipes](docs/recipes.md) · [Examples](examples/README.md) · [Reference](docs/reference.md)
- **Look inside:** [Architecture](ARCHITECTURE.md) · [Models](MODELS.md) · [Benchmark](benchmark/README.md) · [Changelog](CHANGELOG.md)

llx is built on the lab's own Rust libraries: [flowdown](https://github.com/localixai/flowdown) for Markdown, [flowschema](https://github.com/localixai/flowschema) for JSON Schema, [flowapi](https://github.com/localixai/flowapi) for protocol types.

## Community

Questions and ideas: [r/LocalixLab](https://www.reddit.com/r/LocalixLab/). Code: [CONTRIBUTING.md](CONTRIBUTING.md). Vulnerabilities: [SECURITY.md](SECURITY.md). llx is free and made by a small lab without investors; you can [buy us a coffee](https://buymeacoffee.com/localix).

[MIT License](LICENSE), by [Localix Lab](https://localix.ai).
