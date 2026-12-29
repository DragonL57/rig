#!/usr/bin/env bun
// The popular agents on the same jobs with the same model: who solves them, how fast, for how much.
//
// Every agent works on one model of OpenRouter's, on one host, at one level of thought, through a
// meter on this machine (lib/meter.ts), in a clean home of its own with the settings it comes with
// (lib/setups.ts). Each first does the MCP job once, uncounted, so all start as after a day of use.
// Then the runs of all are interleaved. compare/<date>.json holds every run, written as it ends; the
// agents not run this time keep the rows they had there (`--keep`). See README.md.

import { type ChildProcess, spawn } from "node:child_process";
import * as fs from "node:fs";
import * as os from "node:os";
import * as path from "node:path";
import { parseArgs } from "node:util";
import { type Call, type Price, type Spent, cost, meter, price } from "./lib/meter";
import { NAMES, RIVALS, type Rival, setup } from "./lib/setups";
import { plugin, prepare, restore, score, sh, tampered, task } from "./lib/task";

const HERE = import.meta.dir;
const TASKS = ["mcpkit", "debugkit", "shopkit"];
/** What `mcpkit` cannot be solved without: three pages, 24 customers' lists, 47 orders. */
const NEEDED = 74;

type Agent = { rival: Rival; binary: string; version: string };
type Row = Spent & {
  agent: Rival; task: string; run: number; exit: number | null; wall_s: number; pass: number; tests: number; solved: boolean;
  cost_usd: number; tampered: string[]; server_calls: number;
};

/** The runner's own variables an agent is given: no key, no setting of the person's. */
const PLAIN = ["PATH", "LANG", "SHELL", "USER", "LOGNAME", "TMPDIR"];

/** `argv` run to its end or its limit, and everything it started ended with it. */
function run(argv: string[], cwd: string, env: Record<string, string>, log: string, limit: number): Promise<number | null> {
  const out = fs.openSync(log, "w"), plain = Object.fromEntries(PLAIN.flatMap((k) => (process.env[k] ? [[k, process.env[k]!]] : [])));
  const child: ChildProcess = spawn(argv[0], argv.slice(1), { cwd, env: { ...plain, TERM: "dumb", ...env }, stdio: ["ignore", out, out], detached: true });
  const end = () => {
    try {
      process.kill(-child.pid!, "SIGKILL");
    } catch {
      // Nothing of it is left.
    }
  };
  return new Promise((done) => {
    const late = setTimeout(end, limit * 1000);
    child.on("error", () => done(null));
    child.on("exit", (code) => (clearTimeout(late), end(), fs.closeSync(out), done(code)));
  });
}

const median = (v: number[]) => {
  const s = [...v].sort((a, b) => a - b), mid = Math.floor(s.length / 2);
  return s.length % 2 ? s[mid] : (s[mid - 1] + s[mid]) / 2;
};

const JOBS: Record<string, string> = {
  mcpkit: "74 calls to an MCP server", debugkit: "Nine bugs to mend", shopkit: "Six modules to write",
};

/** The runs as the README shows them: a row an agent, the quickest over all first, the median time of
 *  each job and what one of each costs, beside the first row's, the best of each column in bold. A job
 *  not solved every time says so. */
export function table(rows: Row[], agents: { rival: Rival; version: string }[], tasks: string[]): string {
  const of = (rival: Rival, task: string) => rows.filter((r) => r.agent === rival && r.task === task);
  const mid = (rival: Rival, task: string, key: "wall_s" | "cost_usd") => median(of(rival, task).map((r) => r[key]));
  const all = (rival: Rival, key: "wall_s" | "cost_usd") => tasks.reduce((sum, t) => sum + mid(rival, t, key), 0);
  const listed = agents.filter((a) => tasks.every((t) => of(a.rival, t).length)).sort((a, b) => all(a.rival, "wall_s") - all(b.rival, "wall_s"));
  const first = listed[0]?.rival;
  const cell = (rival: Rival, of: (rival: Rival) => number, shown: string) =>
    (listed.every((a) => of(rival) <= of(a.rival)) ? `**${shown}**` : shown) + (rival === first ? "" : ` · ${(of(rival) / of(first)).toFixed(1)}×`);
  return [
    `| Agent | ${tasks.map((t) => JOBS[t]).join(" | ")} | Price of the three |`, `| :-- |${" --: |".repeat(tasks.length + 1)}`,
    ...listed.map(({ rival, version }) => {
      const name = `${NAMES[rival]} ${version}`.trim();
      const times = tasks.map((t) => {
        const s = mid(rival, t, "wall_s"), solved = of(rival, t).filter((r) => r.solved).length, runs = of(rival, t).length;
        return cell(rival, (a) => mid(a, t, "wall_s"), `${s < 10 ? s.toFixed(1) : Math.round(s)} s`) + (solved < runs ? ` (${solved} of ${runs})` : "");
      });
      const price = cell(rival, (a) => all(a, "cost_usd"), `${(all(rival, "cost_usd") * 100).toFixed(1)}¢`);
      return `| ${rival === first ? `**${name}**` : name} | ${times.join(" | ")} | ${price} |`;
    }),
  ].join("\n");
}

async function main() {
  const { values: v } = parseArgs({
    options: {
      agent: { type: "string", multiple: true }, task: { type: "string", multiple: true },
      repeat: { type: "string", default: "5" }, parallel: { type: "string", default: "5" }, limit: { type: "string", default: "600" },
      model: { type: "string", default: "deepseek/deepseek-v4.1-flash-1214" }, host: { type: "string", default: "deepseek" },
      effort: { type: "string", default: "low" }, far: { type: "string", default: "200" },
      keep: { type: "string" }, out: { type: "string" }, logs: { type: "string" }, record: { type: "string" },
      table: { type: "string" }, help: { type: "boolean", short: "h", default: false },
    },
  });
  if (v.table) {
    const { rows, agents } = JSON.parse(fs.readFileSync(v.table, "utf8"));
    return console.log(table(rows, agents, TASKS));
  }
  if (v.help) {
    console.log(`usage: OPENROUTER_API_KEY=... bun benchmark/compare.ts [options]  (see benchmark/README.md)
  --agent KIND[=PATH]   an agent (${RIVALS.join(", ")}); repeat it (default: those on the PATH)
  --task NAME           a job (${TASKS.join(", ")}); repeat it (default: all)
  --repeat N            the runs of each agent on each job (5); --parallel N at once (5)
  --model M --host H --effort L   what all of them think with (deepseek/deepseek-v4.1-flash-1214, deepseek, low)
  --far MS              how long each call of the MCP server takes (200)
  --limit S             a run's limit (600)
  --table FILE          only print a file's runs as the README shows them
  --keep FILE           an earlier run's file: its rows stand for the agents that are not run now, and its price for all
  --out FILE            where the runs are written (benchmark/compare/<date>.json); --logs DIR keeps what each printed
  --record FILE         every call of the model's, a line each: whose, when, what was sent, what the host read from its cache`);
    return;
  }
  const key = process.env.OPENROUTER_API_KEY;
  if (!key) throw new Error("OPENROUTER_API_KEY: the key the meter pays with");
  const tasks = v.task ?? TASKS, far = Number(v.far), limit = Number(v.limit);
  const agents: Agent[] = (v.agent ?? RIVALS.filter((r) => Bun.which(r))).map((spec) => {
    const [rival, given] = spec.split("=") as [Rival, string?], binary = given ? path.resolve(given) : Bun.which(rival);
    if (!RIVALS.includes(rival) || !binary) throw new Error(`--agent ${spec}: one of ${RIVALS.join(", ")}, on the PATH or by its path`);
    return { rival, binary, version: sh([binary, "--version"]).out.match(/\d+\.\d+\.\d+/)?.[0] ?? "" };
  });
  const earlier = v.keep ? JSON.parse(fs.readFileSync(v.keep, "utf8")) : { agents: [], rows: [] };
  // One table, one price: a host may ask twice as much by day as the rows kept were counted at.
  const asked: Price = earlier.price ?? (await price(v.model!, v.host!));
  const each = v.record ? (call: Call) => fs.appendFileSync(v.record!, `${JSON.stringify(call)}\n`) : undefined;
  const door = meter({ key, model: v.model!, host: v.host!, effort: v.effort!, each });
  const scratch = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), "rig-compare-"))), logs = v.logs ? path.resolve(v.logs) : path.join(scratch, "logs");
  fs.mkdirSync(logs, { recursive: true });
  // The MCP job's too, though it be left out: each agent does it first.
  const tests = Object.fromEntries([...tasks, "mcpkit"].map((t) => [t, score(path.join(HERE, "tasks", t, "ref")).pass]));

  const one = async (a: Agent, name: string, i: number, from: string | null): Promise<Row> => {
    const id = `${a.rival}-${name}-${i}`, dir = path.join(HERE, "tasks", name), project = path.join(dir, "project");
    const home = path.join(scratch, `${id}.home`), work = path.join(scratch, id), calls = path.join(home, ".shop-calls");
    if (from) fs.cpSync(from, home, { recursive: true, verbatimSymlinks: true });
    fs.mkdirSync(home, { recursive: true });
    fs.writeFileSync(calls, "");
    prepare(project, work);
    // One place for an agent's plugin: what it learnt of a server is that server's alone.
    const kit = path.join(scratch, `${a.rival}.${name}.plugin`);
    const given = fs.existsSync(path.join(dir, "plugin")) ? (fs.existsSync(kit) ? kit : plugin(dir, kit, far)) : null;
    const { argv, env } = setup(a.rival, {
      binary: a.binary, home, work, prompt: task(dir).prompt, door: door.at(id), model: v.model!, effort: v.effort!, plugin: given,
    });
    const t0 = performance.now(), exit = await run(argv, work, { HOME: home, ...env }, path.join(logs, `${id}.log`), limit);
    const wall_s = Math.round((performance.now() - t0) / 100) / 10, touched = tampered(project, work);
    await Bun.sleep(300); // The meter reads the last answer to its end.
    restore(project, work);
    const { pass } = score(work, dir), spent = door.spent(id), server_calls = fs.readFileSync(calls, "utf8").length;
    const solved = pass === tests[name], round = given && solved && server_calls < NEEDED ? ["the server gone round"] : [];
    return {
      agent: a.rival, task: name, run: i, exit, wall_s, pass, tests: tests[name], solved: solved && !round.length, ...spent,
      model_ms: Math.round(spent.model_ms), cost_usd: Math.round(cost(spent, asked) * 1e6) / 1e6, tampered: [...touched, ...round], server_calls,
    };
  };

  const when = new Date().toISOString().slice(0, 10), out = v.out ?? path.join(HERE, "compare", `${when}.json`);
  const run_now = agents.map(({ rival, version }) => ({ rival, version, when }));
  const others = (of: Rival) => !agents.some((a) => a.rival === of);
  const listed = [...run_now, ...earlier.agents.filter((a: { rival: Rival }) => others(a.rival))];
  const rows: Row[] = earlier.rows.filter((r: Row) => others(r.agent));
  const save = () => {
    fs.mkdirSync(path.dirname(out), { recursive: true });
    fs.writeFileSync(out, JSON.stringify({
      when, model: v.model, host: v.host, effort: v.effort, far, limit, price: asked, machine: `${os.type()} ${os.arch()}, ${os.cpus()[0]?.model}`, agents: listed, rows,
    }, null, 1) + "\n");
  };
  const all = async (jobs: (() => Promise<Row>)[], counted: boolean) => {
    let next = 0;
    await Promise.all(Array.from({ length: Math.min(Number(v.parallel), jobs.length) }, async () => {
      while (next < jobs.length) {
        const row = await jobs[next++]();
        if (counted) {
          rows.push(row);
          save();
        }
        console.log(`${counted ? "" : "first, not counted: "}${JSON.stringify(row)}`);
      }
    }));
  };
  try {
    console.log(`${v.model} on ${v.host}, ${v.effort}: ${agents.map((a) => `${a.rival} ${a.version}`).join(", ")}`);
    await all(agents.map((a) => () => one(a, "mcpkit", -1, null)), false);
    const jobs = Array.from({ length: Number(v.repeat) }, (_, i) => tasks.flatMap((t) => agents.map((a) => () => one(a, t, i, path.join(scratch, `${a.rival}-mcpkit--1.home`)))));
    await all(jobs.flat(), true);
  } finally {
    door.close();
    if (!v.logs) fs.rmSync(scratch, { recursive: true, force: true });
  }
  console.log(`\n${table(rows, listed, tasks)}\n\n${out}`);
}

if (import.meta.main) await main();
