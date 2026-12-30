# Installing rig

rig is one binary for Linux x64 and Windows x64, distributed as GitHub release archives.
For the short version see the [README](../README.md#quick-start).

- [The install script](#the-install-script)
- [Windows](#windows)
- [Updating](#updating)
- [Other ways](#other-ways)
- [Signing in](#signing-in)

## The install script

On Linux x64:

```bash
curl -fsSL https://raw.githubusercontent.com/DragonL57/rig/main/scripts/install.sh | sh
```

It puts `rig` in `~/.local/bin` (or `RIG_INSTALL_DIR`), says so when that
directory is not on your `PATH`, and checks the archive against the release's `SHA256SUMS`.
It is [scripts/install.sh](../scripts/install.sh) as `main` has it; read it before you run it. To pin a release:

```bash
curl -fsSL https://raw.githubusercontent.com/DragonL57/rig/main/scripts/install.sh | RIG_VERSION=0.2.3 sh
```

Both [scripts/install.sh](../scripts/install.sh) and [scripts/install.ps1](../scripts/install.ps1)
ship as assets of the GitHub release as well as at those addresses.

## Windows

On Windows x64, in PowerShell:

```powershell
irm https://raw.githubusercontent.com/DragonL57/rig/main/scripts/install.ps1 | iex
```

It downloads `rig-cli-x86_64-pc-windows-msvc.tar.gz` from the [latest release](https://github.com/DragonL57/rig/releases/latest),
checks it against `SHA256SUMS`, installs `rig.exe` in `%USERPROFILE%\.local\bin` (or `RIG_INSTALL_DIR`),
and adds that folder to your user `PATH`. To pin a release, set `$env:RIG_VERSION = '0.2.3'` first.

Install [Git for Windows](https://gitforwindows.org) (`winget install Git.Git`): rig runs its
commands in the bash that comes with it. Without it rig starts, and each command says what is
missing.

Use Windows Terminal, or any window that gives programs a console; in Git's own window start it as
`winpty rig`. Windows has no sandbox rig could run commands in, so in the `default` mode you are asked
about each one, and in `plan` none runs: [Modes and trust](modes.md#where-there-is-no-sandbox).
rig's files are where they are on other systems, `.config\rig` and `.rig` in your user folder.

## Updating

rig checks for a newer stable release in the background when you open a terminal session.
It shows a note if one is available; it never downloads or installs a binary without a
command. Set `RIG_UPDATE_CHECK=0` to turn off the notice.

If you installed with either installer, run `rig --update` from a shell outside the session.
It checks the downloaded archive before replacing the binary. If you used a custom
`RIG_INSTALL_DIR`, set it again for the update. On versions without `--update`, run the
installer again.

## Other ways

| Way | Command |
| :-- | :-- |
| [mise](https://mise.jdx.dev), the same archive | `mise use -g github:DragonL57/rig` |
| [cargo-binstall](https://github.com/cargo-bins/cargo-binstall), the same archive | `cargo binstall --git https://github.com/DragonL57/rig rig-cli` |
| Built with Rust 1.89 or later | `cargo install --locked --git https://github.com/DragonL57/rig rig-cli` |
| An image, for a CI job that runs in one | `ghcr.io/DragonL57/rig:<version>`, rig with `git`, `jq` and `curl` |

## Signing in

Run `rig` in a project and type `/login`: a ChatGPT sign-in in the browser, an OpenRouter key, or a
key for any other provider of the catalog. A provider's key in its variable (`OPENROUTER_API_KEY`)
works too, and is what CI uses. A model on your own machine (Ollama, LM Studio,
llama.cpp's `llama-server`) needs no sign-in, and any other host that speaks OpenAI's chat completions can be
added: [Signing in and choosing a model](usage.md#signing-in-and-choosing-a-model).

`rig doctor` checks the sign-ins, the models and the shell, and says what is missing.
