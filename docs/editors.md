# Use llx in your editor

Run the same Localix CLI agent in Zed, VS Code, Neovim, Emacs or any client that can start an Agent
Client Protocol (ACP) agent. Zed and other ACP clients launch `llx acp` directly, with no daemon, port
or relay to set up; in VS Code, Localix Code starts it through localixd, which it installs
itself.

## Before connecting

1. [Install llx](install.md) 0.7.0 or later and check that `llx acp --help` works.
2. Sign in once. The editor offers it when you open the first thread (OpenRouter or ChatGPT in the
   browser, an API key in the editor's own form, or a terminal sign-in), or run `llx` and `/login` in a terminal beforehand. Editor
   sessions use the saved choice. For a local model that needs no sign-in, add provider and model
   flags to the editor's arguments: `["acp", "--provider", "ollama", "-m", "qwen3:8b"]`.
3. Get the executable path with `command -v llx`. Paste the absolute path into your editor when
   it does not share your terminal's `PATH`. Do not put credentials in project settings.

For a first run, open a project and send: “Read the README and summarize the project in two
sentences. Do not change files.” To enforce read-only operation, use
`["acp", "--mode", "plan"]`.

## Zed

1. Open **Settings → AI → General → External Agents**. Choose **Add Agent → Add Custom Agent**.
2. Set **Agent Name** to `Localix CLI`, **Command** to your `llx` path, and **Arguments** to `acp`.
   No extra environment variables are needed when you have already signed in to `llx`.
3. Open the **Agent Panel** and start a **new** thread with **Localix CLI**.

If Zed opens `settings.json`, merge this entry into your user settings (keep any existing agents):

```json
{
  "agent_servers": {
    "Localix CLI": {
      "type": "custom",
      "command": "/absolute/path/to/llx",
      "args": ["acp"]
    }
  }
}
```

Replace any previous `localixd` command and remove `--embedded` and `LOCALIXD_HOME` from that
agent's entry. ACP v1 works without an experimental feature flag.

## VS Code

Use [Localix Code for VS Code](https://github.com/localixai/localix-code/releases), the lab's own
chat for VS Code, Cursor and Windsurf. It runs agents through
[localixd](https://localixd.localix.ai), which it downloads and checks by signature on first use.

1. Take `code-<version>.vsix` from the newest `vscode-v` release and run
   **Extensions: Install from VSIX…**.
2. Open the Localix Code view and run **Localix Code: Manage Agents** from the Command Palette
   (or press its button in the view's title bar).
3. Under **Add by command**, type `Localix CLI` as the name and `llx acp` as the command, then
   press **Add** or Return.

   ![The Agents page of Localix Code for VS Code: under Add by command, the name Localix CLI and the command llx acp](assets/vscode-add-by-command.png)

   If `llx` is not on the daemon's `PATH`, type its absolute path (`command -v llx`) in place of
   `llx`.
4. **Localix CLI** joins the agents on this machine. Pick it in the chat's agent menu and send the
   first prompt.

   ![Localix CLI in the list of agents on this machine, with a button to remove it](assets/vscode-agent-added.png)

The agent is kept in `~/.localixd/harnesses.toml`, and the trash button takes it out again.

## Neovim

Two plugins start llx from a few lines of your own config; neither needs a change in the plugin.
Both were tried with llx 0.14.1 and Neovim 0.13.0.

With [agentic.nvim](https://github.com/carlos-algms/agentic.nvim), add llx to `acp_providers`:

```lua
require("agentic").setup({
  provider = "llx",
  acp_providers = {
    ["llx"] = { name = "Localix CLI", command = "llx", args = { "acp" } },
  },
})
```

With [CodeCompanion](https://github.com/olimorris/codecompanion.nvim), take a built-in ACP adapter
that leaves sign-in to the agent (`goose` does) and give it llx's command:

```lua
require("codecompanion").setup({
  adapters = {
    acp = {
      llx = function()
        return require("codecompanion.adapters").extend("goose", {
          name = "llx",
          formatted_name = "Localix CLI",
          commands = { default = { "llx", "acp" } },
        })
      end,
    },
  },
  interactions = { chat = { adapter = "llx" } },
})
```

Sign in with `llx` and `/login` in a terminal beforehand. A command that must leave the sandbox asks
in the chat, with the plugin's own keys to allow or reject it.

## Emacs

[agent-shell](https://github.com/xenodium/agent-shell) takes an agent from your init file. Tried with
llx 0.14.1 and Emacs 31.1:

```elisp
(require 'agent-shell)

(defun my-llx-agent-config ()
  (agent-shell-make-agent-config
   :identifier 'llx
   :mode-line-name "Localix CLI"
   :buffer-name "Localix CLI"
   :shell-prompt "llx> "
   :shell-prompt-regexp "llx> "
   :client-maker (lambda (buffer)
                   (acp-make-client :command "llx"
                                    :command-params '("acp")
                                    :context-buffer buffer))))

(add-to-list 'agent-shell-agent-configs #'my-llx-agent-config)
```

Sign in with `llx` and `/login` in a terminal beforehand, then run `M-x agent-shell` and pick
**Localix CLI**. If Emacs was started from the Dock and does not find `llx`, put its absolute path in
`:command`.

## Check the connection without an editor

This sends a one-shot prompt from the current directory. It checks the same ACP process,
working directory and saved model as an editor:

```sh
npx --yes acpx@0.22.0 --agent 'llx acp --mode plan' \
  exec 'Read the README and summarize the project in two sentences.'
```

For another ACP client, configure the executable as `llx` and pass `acp` as one argument.
The client and agent negotiate v1 or v2 automatically.

## In the thread

- **Mode, model and reasoning:** the thread's selectors change them from the next message on.
  `plan` is read-only, `bypass` runs everything without asking. A model chosen here is saved for
  the next `llx` session too.
- **Auto-compact:** how a [long conversation](usage.md#a-long-conversation) is made less when it
  comes to its size, `trim` or `summary`, in the same menu; the size itself with `/autocompact 200k`.
  Both are saved for every session, in the terminal too.
- **Commands:** type `/` for `/init`, `/diff`, `/status`, `/usage`, `/mode` and `/autocompact`.
- **Agents:** when the agent starts agents of its own, an editor that shows subagents lists each
  one with its task, its work and its state, and asks you on its behalf. You can stop one; it
  stays in the list.

## Local MCP tools

If the client forwards a local stdio MCP server, `llx` connects to it on the first prompt and
can list and call its tools. A remote one (Streamable HTTP) is connected at its first use, and
each use asks for network access as a command that needs it does: allowed in `bypass`, refused
in `plan`, asked otherwise. Configure the server in the client, not in `llx`. When testing a
local server, ask “Which MCP servers do you have, and what can each one's tools do?” The child runs
under [the session's normal mode and command rules](modes.md). For example, a server that needs
network access does not get it from the default sandbox just because it came from an editor.
Connection settings are not carried across sessions. See the [ACP reference](reference.md#llx-acp)
for the stdio and HTTP formats and limits.

## If it does not connect

- **Agent could not start:** use the absolute executable path and check `llx acp --help`.
- **Sign-in required:** pick a sign-in the editor offers, or run `llx` and `/login` on the machine
  that runs the editor's agent process.
- **Old agent or settings:** start a new thread after changing the command or arguments.
- **Unsupported MCP transport:** remove any SSE MCP servers (the transport MCP replaced with
  Streamable HTTP) from the servers forwarded to this agent. The editor can still use them.
