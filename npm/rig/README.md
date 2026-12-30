# rig

rig is a lightweight, high-performance coding agent for the terminal, ACP editors and CI. It works with any
compatible model: a ChatGPT sign-in, OpenRouter, a key from the `models.dev` catalog, or a server
on your own machine.

```sh
npx @dragonl57/rig --version
npm i -g @dragonl57/rig
cd your-project
rig
```

Type `/login` in the session to sign in, then ask. `rig doctor` says what is missing.

The package runs the release's own executable for macOS or Linux (glibc) on arm64 or x64. npm
installs it from the one platform package that fits (`@dragonl57/rig-<os>-<arch>`), and no
install script runs. Leaving out optional dependencies (`--omit=optional`) leaves the executable
out too. Update with `npm i -g @dragonl57/rig@latest`.

The same release installs without Node:

```sh
curl -fsSL https://raw.githubusercontent.com/DragonL57/rig/main/scripts/install.sh | sh
```

Documentation: https://github.com/DragonL57/rig · Source: https://github.com/DragonL57/rig
