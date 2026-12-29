// What puts every agent on the same footing: the meter's word on each call and its count of it, and
// each agent's settings in a home of its own (`bun test ./benchmark/lib`).

import { afterAll, expect, test } from "bun:test";
import * as fs from "node:fs";
import * as os from "node:os";
import * as path from "node:path";
import { table } from "../compare";
import { cost, counted, same } from "./meter";
import { RIVALS, setup } from "./setups";

const dir = fs.mkdtempSync(path.join(os.tmpdir(), "rig-compare-test-"));
afterAll(() => fs.rmSync(dir, { recursive: true, force: true }));

test("each call has the run's model, host and level in it, whatever its agent asked for", () => {
  const through = { key: "k", model: "maker/model", host: "maker", effort: "low" };
  const only = { model: "maker/model", provider: { only: ["maker"], allow_fallbacks: false } };
  const chat = same("chat/completions", { model: "x", reasoning_effort: "max", messages: [1] }, through);
  expect(chat).toEqual({ ...only, messages: [1], reasoning: { effort: "low" }, usage: { include: true } });
  const responses = same("responses", { model: "x", reasoning: { effort: "max", summary: "auto" } }, through);
  expect(responses).toEqual({ ...only, reasoning: { effort: "low", summary: "auto" } });
  const messages = same("messages", { model: "x", thinking: { type: "enabled", budget_tokens: 9 } }, through);
  expect(messages).toEqual({ ...only, thinking: { type: "adaptive" }, output_config: { effort: "low" } });
});

test("the tokens are counted alike in the words of each of the three APIs", () => {
  const same = { input: 1000, cached: 900, output: 50 };
  expect(counted([{ choices: [] }, { usage: { prompt_tokens: 1000, prompt_tokens_details: { cached_tokens: 900 }, completion_tokens: 50 } }])).toEqual(same);
  expect(counted([{ type: "response.completed", response: { usage: { input_tokens: 1000, input_tokens_details: { cached_tokens: 900 }, output_tokens: 50 } } }])).toEqual(same);
  // Here the input leaves out what the cache gave, and the output is told as it began and as it ended.
  const began = { type: "message_start", message: { usage: { input_tokens: 100, cache_read_input_tokens: 900, output_tokens: 1 } } };
  expect(counted([began, { type: "message_delta", usage: { output_tokens: 50 } }])).toEqual(same);
  const spent = { ...same, requests: 1, refused: 0, first_input: 1000, model_ms: 0 };
  expect(cost(spent, { input: 1, cached: 0.1, output: 2 })).toBeCloseTo(100 + 90 + 100);
});

test("each agent is given the meter's address, the server by its whole path and no key of the person's", () => {
  const plugin = path.join(dir, "plugin");
  fs.mkdirSync(plugin);
  fs.writeFileSync(path.join(plugin, "mcp.json"), JSON.stringify({ mcpServers: { shop: { type: "stdio", command: "./server.ts", env: { AWAY_MS: "200" } } } }));
  for (const rival of RIVALS) {
    const home = path.join(dir, rival), door = "http://127.0.0.1:9/run";
    const { argv, env } = setup(rival, { binary: "/bin/agent", home, work: "/work", prompt: "Do it.", door, model: "maker/model", effort: "low", plugin });
    const files = fs.existsSync(home) ? fs.readdirSync(home, { recursive: true, encoding: "utf8" }).map((f) => path.join(home, f)) : [];
    const said = [...argv, ...Object.values(env), ...files.filter((f) => fs.statSync(f).isFile()).map((f) => fs.readFileSync(f, "utf8"))].join("\n");
    expect(argv).toContain("Do it.");
    expect(said).toContain(door);
    expect(said).toContain("maker/model");
    expect(said).toContain(rival === "rig" ? plugin : path.join(plugin, "server.ts"));
    expect(said.match(/sk-[\w-]+/g)?.every((key) => key === "sk-or-v1-made-up-for-the-meter") ?? true).toBe(true);
  }
});

test("the table has the quickest first, the medians beside its own, the best of each column marked, and says what was not solved", () => {
  const run = (agent: string, task: string, wall_s: number, cost_usd: number, solved = true) => ({ agent, task, wall_s, cost_usd, solved }) as any;
  const rows = [
    run("pi", "mcpkit", 9, 0.001), run("pi", "mcpkit", 21, 0.003), run("pi", "shopkit", 40, 0.005, false),
    run("rig", "mcpkit", 5, 0.001), run("rig", "mcpkit", 6, 0.001), run("rig", "mcpkit", 30, 0.001), run("rig", "shopkit", 20, 0.009),
    run("codex", "mcpkit", 1, 0.001),
  ];
  const agents = [{ rival: "pi", version: "1.0.0" }, { rival: "codex", version: "2.0.0" }, { rival: "rig", version: "" }] as any;
  expect(table(rows, agents, ["mcpkit", "shopkit"]).split("\n").slice(2)).toEqual([
    "| **rig** | **6.0 s** | **20 s** | 1.0¢ |",
    "| pi 1.0.0 | 15 s · 2.5× | 40 s · 2.0× (0 of 1) | **0.7¢** · 0.7× |",
  ]);
});
