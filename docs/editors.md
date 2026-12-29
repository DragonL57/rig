# Use rig in your editor

Run the same Rig CLI agent in Zed, Neovim, Emacs or any client that can start an Agent
Client Protocol (ACP) agent. They launch `rig acp` directly, with no daemon, port or relay to set up.

## Before connecting

1. [Install rig](install.md) 0.1.0 or later and check that `rig acp --help` works.
2. Sign in once. The editor offers it when you open the first thread (OpenRouter or ChatGPT in the
   browser, an API key in the editor's own form, or a terminal sign-in), or run `rig` and `/login` in a terminal beforehand. Editor
   sessions use the saved choice. For a local model that needs no sign-in, add provider and model
   flags to the editor's arguments: `["acp", "--provider", "ollama", "-m", "qwen3:8b"]`.
3. Get the executable path with `command -v rig`. Paste the absolute path into your editor when
   it does not share your terminal's `PATH`. Do not put credentials in project settings.

For a first run, open a project and send: “Read the README and summarize the project in two
sentences. Do not change files.” To enforce read-only operation, use
`["acp", "--mode", "plan"]`.

## Zed

1. Open **Settings → AI → General → External Agents**. Choose **Add Agent → Add Custom Agent**.
2. Set **Agent Name** to `Rig CLI`, **Command** to your `rig` path, and **Arguments** to `acp`.
   No extra environment variables are needed when you have already signed in to `rig`.
3. Open the **Agent Panel** and start a **new** thread with **Rig CLI**.

If Zed opens `settings.json`, merge this entry into your user settings (keep any existing agents):

```json
{
  "agent_servers": {
    "Rig CLI": {
      "type": "custom",
      "command": "/absolute/path/to/rig",
      "args": ["acp"]
    }
  }
}
```

ACP v1 works without an experimental feature flag.

## VS Code

VS Code clients that speak ACP can start `rig acp` as an external agent by its absolute path
(`command -v rig`). Add `["acp"]` as the arguments and sign in with `rig` and `/login` in a
terminal beforehand.

## Neovim

Two plugins start rig from a few lines of your own config; neither needs a change in the plugin.
Both were tried with rig 0.1.0 and Neovim 0.13.0.

With [agentic.nvim](https://github.com/carlos-algms/agentic.nvim), add rig to `acp_providers`:

```lua
require("agentic").setup({
  provider = "rig",
  acp_providers = {
    ["rig"] = { name = "Rig CLI", command = "rig", args = { "acp" } },
  },
})
```

With [CodeCompanion](https://github.com/olimorris/codecompanion.nvim), take a built-in ACP adapter
that leaves sign-in to the agent (`goose` does) and give it rig's command:

```lua
require("codecompanion").setup({
  adapters = {
    acp = {
      rig = function()
        return require("codecompanion.adapters").extend("goose", {
          name = "rig",
          formatted_name = "Rig CLI",
          commands = { default = { "rig", "acp" } },
        })
      end,
    },
  },
  interactions = { chat = { adapter = "rig" } },
})
```

Sign in with `rig` and `/login` in a terminal beforehand. A command that must leave the sandbox asks
in the chat, with the plugin's own keys to allow or reject it.

## Emacs

[agent-shell](https://github.com/xenodium/agent-shell) takes an agent from your init file. Tried with
rig 0.1.0 and Emacs 31.1:

```elisp
(require 'agent-shell)

(defun my-rig-agent-config ()
  (agent-shell-make-agent-config
   :identifier 'rig
   :mode-line-name "Rig CLI"
   :buffer-name "Rig CLI"
   :shell-prompt "rig> "
   :shell-prompt-regexp "rig> "
   :client-maker (lambda (buffer)
                   (acp-make-client :command "rig"
                                    :command-params '("acp")
                                    :context-buffer buffer))))

(add-to-list 'agent-shell-agent-configs #'my-rig-agent-config)
```

Sign in with `rig` and `/login` in a terminal beforehand, then run `M-x agent-shell` and pick
**Rig CLI**. If Emacs was started from the Dock and does not find `rig`, put its absolute path in
`:command`.

## Check the connection without an editor

This sends a one-shot prompt from the current directory. It checks the same ACP process,
working directory and saved model as an editor:

```sh
npx --yes acpx@0.22.0 --agent 'rig acp --mode plan' \
  exec 'Read the README and summarize the project in two sentences.'
```

For another ACP client, configure the executable as `rig` and pass `acp` as one argument.
The client and agent negotiate v1 or v2 automatically.

## In the thread

- **Mode, model and reasoning:** the thread's selectors change them from the next message on.
  `plan` is read-only, `bypass` runs everything without asking. A model chosen here is saved for
  the next `rig` session too.
- **Auto-compact:** how a [long conversation](usage.md#a-long-conversation) is made less when it
  comes to its size, `trim` or `summary`, in the same menu; the size itself with `/autocompact 200k`.
  Both are saved for every session, in the terminal too.
- **Commands:** type `/` for `/init`, `/diff`, `/status`, `/usage`, `/mode` and `/autocompact`.
- **Agents:** when the agent starts agents of its own, an editor that shows subagents lists each
  one with its task, its work and its state, and asks you on its behalf. You can stop one; it
  stays in the list.

## Local MCP tools

If the client forwards a local stdio MCP server, `rig` connects to it on the first prompt and
can list and call its tools. A remote one (Streamable HTTP) is connected at its first use, and
each use asks for network access as a command that needs it does: allowed in `bypass`, refused
in `plan`, asked otherwise. Configure the server in the client, not in `rig`. When testing a
local server, ask “Which MCP servers do you have, and what can each one's tools do?” The child runs
under [the session's normal mode and command rules](modes.md). For example, a server that needs
network access does not get it from the default sandbox just because it came from an editor.
Connection settings are not carried across sessions. See the [ACP reference](reference.md#rig-acp)
for the stdio and HTTP formats and limits.

## If it does not connect

- **Agent could not start:** use the absolute executable path and check `rig acp --help`.
- **Sign-in required:** pick a sign-in the editor offers, or run `rig` and `/login` on the machine
  that runs the editor's agent process.
- **Old agent or settings:** start a new thread after changing the command or arguments.
- **Unsupported MCP transport:** remove any SSE MCP servers (the transport MCP replaced with
  Streamable HTTP) from the servers forwarded to this agent. The editor can still use them.
