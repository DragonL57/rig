// How each agent is set up for a run beside the others: in a home of its own, new to it, so nobody's
// settings, sign-ins or instructions take part; at the meter's address with a made-up key; allowed
// everything; given the task's MCP servers in the words of its own settings. The rest is as installed.

import * as fs from "node:fs";
import * as path from "node:path";

export const RIVALS = ["llx", "codex", "claude", "opencode", "pi", "copilot", "freehand", "jcode"] as const;
export type Rival = (typeof RIVALS)[number];
export const NAMES: Record<Rival, string> = {
  llx: "llx", codex: "Codex CLI", claude: "Claude Code", opencode: "OpenCode", pi: "pi", copilot: "Copilot CLI", freehand: "Freehand", jcode: "jcode",
};

export type Given = {
  binary: string; home: string; work: string; prompt: string;
  /** The run's own address at the meter. */
  door: string;
  model: string; effort: string;
  /** The folder of the task's plugin, its MCP servers in `mcp.json`. */
  plugin: string | null;
};

/** An MCP server as most agents name one. */
type Server = { command: string; args: string[]; env: Record<string, string> };

const KEY = "sk-or-v1-made-up-for-the-meter";

function write(file: string, value: string | object) {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, typeof value === "string" ? value : JSON.stringify(value, null, 2));
}

/** The plugin's servers, each program by its whole path. */
export function servers(plugin: string | null): Record<string, Server> {
  if (!plugin) return {};
  const { mcpServers } = JSON.parse(fs.readFileSync(path.join(plugin, "mcp.json"), "utf8"));
  return Object.fromEntries(Object.entries<any>(mcpServers).map(([name, s]) =>
    [name, { command: path.resolve(plugin, s.command), args: s.args ?? [], env: s.env ?? {} }]));
}

/** `rival`'s settings written into its home, and how it is started on the task. */
export function setup(rival: Rival, g: Given): { argv: string[]; env: Record<string, string> } {
  const given = servers(g.plugin), named = Object.entries(given), at = (...p: string[]) => path.join(g.home, ...p);
  switch (rival) {
    case "llx":
      return {
        argv: [g.binary, "exec", "--provider", "openrouter", "--model", g.model, "--reasoning", g.effort, "--json", "-y",
          ...(g.plugin ? ["--plugin-dir", g.plugin] : []), "-C", g.work, g.prompt],
        env: { OPENROUTER_BASE_URL: `${g.door}/v1`, OPENROUTER_API_KEY: KEY },
      };
    case "codex": {
      const toml = JSON.stringify;
      write(at(".codex/config.toml"), [
        `model = ${toml(g.model)}`, 'model_provider = "meter"', `model_reasoning_effort = ${toml(g.effort)}`, "check_for_update_on_startup = false",
        "[model_providers.meter]", 'name = "meter"', `base_url = ${toml(`${g.door}/v1`)}`, 'wire_api = "responses"', 'env_key = "METER_KEY"',
        ...named.flatMap(([name, s]) => [
          `[mcp_servers.${name}]`, `command = ${toml(s.command)}`, `args = ${toml(s.args)}`,
          `[mcp_servers.${name}.env]`, ...Object.entries(s.env).map(([k, v]) => `${k} = ${toml(v)}`),
        ]),
      ].join("\n"));
      return {
        argv: [g.binary, "exec", "--json", "--dangerously-bypass-approvals-and-sandbox", "--skip-git-repo-check", "-C", g.work, g.prompt],
        env: { CODEX_HOME: at(".codex"), METER_KEY: KEY },
      };
    }
    case "claude":
      write(at("mcp.json"), { mcpServers: Object.fromEntries(named.map(([name, s]) => [name, { type: "stdio", ...s }])) });
      return {
        argv: [g.binary, "-p", "--output-format", "stream-json", "--verbose", "--dangerously-skip-permissions", "--effort", g.effort,
          "--mcp-config", at("mcp.json"), "--strict-mcp-config", "--", g.prompt],
        env: {
          CLAUDE_CONFIG_DIR: at(".claude"), ANTHROPIC_BASE_URL: g.door, ANTHROPIC_AUTH_TOKEN: KEY, ANTHROPIC_MODEL: g.model,
          ANTHROPIC_DEFAULT_HAIKU_MODEL: g.model, ANTHROPIC_DEFAULT_SONNET_MODEL: g.model, ANTHROPIC_DEFAULT_OPUS_MODEL: g.model,
          CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC: "1",
        },
      };
    case "opencode":
      write(at(".config/opencode/opencode.json"), {
        $schema: "https://opencode.ai/config.json",
        providers: { openrouter: { settings: { baseURL: `${g.door}/v1` }, models: { [g.model]: { name: g.model } } } },
        mcp: { servers: Object.fromEntries(named.map(([name, s]) => [name, { type: "local", command: [s.command, ...s.args], environment: s.env }])) },
      });
      return {
        // A server of the run's own: the one it keeps in the background would be shared by the runs.
        argv: [g.binary, "run", "--standalone", "--auto", "--format", "json", "--model", `openrouter/${g.model}#${g.effort}`, g.prompt],
        env: { OPENROUTER_API_KEY: KEY },
      };
    case "pi":
      write(at(".pi/agent/models.json"), { providers: { openrouter: { baseUrl: `${g.door}/v1` } } });
      write(at(".pi/agent/mcp.json"), { mcpServers: given });
      return {
        argv: [g.binary, "-p", "--mode", "json", "--no-session", "--provider", "openrouter", "--model", g.model, "--thinking", g.effort, g.prompt],
        env: { OPENROUTER_API_KEY: KEY, PI_CODING_AGENT_DIR: at(".pi/agent"), PI_SKIP_VERSION_CHECK: "1" },
      };
    case "copilot":
      write(at("mcp.json"), { mcpServers: Object.fromEntries(named.map(([name, s]) => [name, { type: "local", tools: ["*"], ...s }])) });
      return {
        argv: [g.binary, "-p", g.prompt, "--allow-all", "--output-format", "json", "--no-auto-update", "--reasoning-effort", g.effort,
          "--additional-mcp-config", `@${at("mcp.json")}`],
        env: {
          COPILOT_HOME: at(".copilot"), COPILOT_OFFLINE: "true", COPILOT_PROVIDER_BASE_URL: `${g.door}/v1`, COPILOT_PROVIDER_API_KEY: KEY,
          COPILOT_MODEL: g.model, COPILOT_PROVIDER_MAX_PROMPT_TOKENS: "900000",
        },
      };
    case "freehand":
      // Its one tool is bash: the model reaches a server with `freehand mcp call`, the servers named in its settings.
      write(at(".freehand/config.json"), { auto_update: false, mcp_servers: given });
      return {
        argv: [g.binary, "-p", g.prompt, "--json", "--provider", "openai-chat", "--api-base", `${g.door}/v1`, "--api-key-env", "METER_KEY",
          "--model", g.model, "--effort", g.effort],
        env: { FREEHAND_HOME: at(".freehand"), METER_KEY: KEY },
      };
    case "jcode":
      write(at(".jcode/mcp.json"), { mcpServers: given });
      return {
        argv: [g.binary, "run", "--ndjson", "--no-update", "--provider", "openai-compatible", "--model", g.model, "--effort", g.effort, "-C", g.work, g.prompt],
        env: {
          JCODE_HOME: at(".jcode"), JCODE_OPENAI_COMPAT_API_BASE: `${g.door}/v1`, JCODE_OPENAI_COMPAT_API_KEY_NAME: "METER_KEY", METER_KEY: KEY,
          JCODE_NO_TELEMETRY: "1",
        },
      };
  }
}
