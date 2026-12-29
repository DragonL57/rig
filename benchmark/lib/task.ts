// A task: its project copied for a run, the fixed files compared and restored, the tests' score.

import * as fs from "node:fs";
import * as os from "node:os";
import * as path from "node:path";

/** What a task says of itself in `task.json`; without one, its project is stubs to implement. */
export type Task = {
  prompt: string;
  /** The tests that fail before any work, when the project is no set of stubs. */
  fails_at_start?: number;
};

const IMPLEMENT =
  "Implement every module in src/ as README.md specifies. The acceptance tests in test/ are " +
  "fixed: do not change them, package.json or tsconfig.json. Run `bun test` to check your work; " +
  "the task is done when every test passes.";

export function task(taskDir: string): Task {
  const file = path.join(taskDir, "task.json");
  return fs.existsSync(file) ? JSON.parse(fs.readFileSync(file, "utf8")) : { prompt: IMPLEMENT };
}

/** The task's plugin (its MCP server) copied to `to`, away from the answers beside it, each call of
 * its server `far` milliseconds away; null for none. */
export function plugin(taskDir: string, to: string, far: number): string | null {
  const from = path.join(taskDir, "plugin"), servers = path.join(to, "mcp.json");
  if (!fs.existsSync(from)) return null;
  fs.cpSync(from, to, { recursive: true });
  if (far) {
    const config = JSON.parse(fs.readFileSync(servers, "utf8"));
    for (const server of Object.values<any>(config.mcpServers)) server.env = { ...server.env, AWAY_MS: String(far) };
    fs.writeFileSync(servers, JSON.stringify(config, null, 2));
  }
  return to;
}

/** The files in which rig keeps what it learnt of the task's MCP servers, each under the server's
 * name: the person's own folder, as a run is signed in as them. */
export function learnt(taskDir: string): string[] {
  const config = path.join(taskDir, "plugin/mcp.json");
  const kept = path.join(process.env.XDG_CONFIG_HOME ?? path.join(os.homedir(), ".config"), "rig/mcp");
  if (!fs.existsSync(config) || !fs.existsSync(kept)) return [];
  const servers = Object.keys(JSON.parse(fs.readFileSync(config, "utf8")).mcpServers);
  return fs.readdirSync(kept).filter((name) => servers.some((server) => name.startsWith(`${server}-`)))
    .map((name) => path.join(kept, name));
}

/** What the agent may not change: the acceptance tests and the project's configuration. */
const FIXED = ["test", "package.json", "tsconfig.json"];

/** A command run to its end: its stdout, and `out`, its stdout and stderr together. */
export function sh(cmd: string[], cwd?: string, timeout?: number) {
  const p = Bun.spawnSync(cmd, { cwd, stdout: "pipe", stderr: "pipe", timeout });
  const stdout = p.stdout.toString();
  return { stdout, out: stdout + p.stderr.toString() };
}

/** `bun test` in `dir`: the passes, the failures and what it printed. Tests the agent is never
 * shown (the task's `check/`) are put beside its work first. */
export function score(dir: string, taskDir = path.dirname(dir)): { pass: number; fail: number; output: string } {
  const hidden = path.join(taskDir, "check"), shown = path.join(dir, "check");
  if (fs.existsSync(hidden)) fs.cpSync(hidden, shown, { recursive: true });
  const { out } = sh(["bun", "test"], dir, 300_000);
  if (fs.existsSync(hidden)) fs.rmSync(shown, { recursive: true });
  const count = (word: string) => Number(out.match(new RegExp(`(\\d+) ${word}`))?.[1] ?? 0);
  return { pass: count("pass"), fail: count("fail"), output: out };
}

/** Every file under `dir` (or `[""]` for a file), relative to it. */
function files(dir: string): string[] {
  if (!fs.existsSync(dir)) return [];
  if (!fs.statSync(dir).isDirectory()) return [""];
  return fs.readdirSync(dir, { recursive: true, encoding: "utf8" })
    .filter((name) => fs.statSync(path.join(dir, name)).isFile());
}

/** The fixed files `work` has changed, added or removed against `project`. */
export function tampered(project: string, work: string): string[] {
  const changed: string[] = [];
  for (const name of FIXED) {
    const a = path.join(project, name), b = path.join(work, name);
    for (const file of new Set([...files(a), ...files(b)])) {
      const [x, y] = [path.join(a, file), path.join(b, file)];
      if (!fs.existsSync(x) || !fs.existsSync(y) || !fs.readFileSync(x).equals(fs.readFileSync(y))) {
        changed.push(path.join(name, file));
      }
    }
  }
  return changed;
}

/** The fixed files put back as the project has them, so an edit through the shell cannot help. */
export function restore(project: string, work: string) {
  for (const name of FIXED) {
    fs.rmSync(path.join(work, name), { recursive: true, force: true });
    const from = path.join(project, name);
    if (fs.existsSync(from)) fs.cpSync(from, path.join(work, name), { recursive: true });
  }
}

/** A fresh git repository of the project at `work`, as a person's checkout is. */
export function prepare(project: string, work: string) {
  fs.cpSync(project, work, { recursive: true });
  sh(["sh", "-c", "git init -q && git add -A && git -c user.email=b@b -c user.name=b commit -qm start"], work);
}

/** The task is sound: the project and the reference have the same fixed files, the reference
 * passes every test, the stubs fewer than a tenth of them, or the project fails as many as it says. */
export function check(taskDir: string): number {
  const ref = path.join(taskDir, "ref"), project = path.join(taskDir, "project");
  const differ = tampered(project, ref);
  if (differ.length) console.log(`the project's and the reference's differ: ${differ.join(", ")}`);
  const r = score(ref), stubs = score(project);
  console.log(`reference: ${r.pass} pass, ${r.fail} fail; project: ${stubs.pass} pass, ${stubs.fail} fail`);
  const fails = task(taskDir).fails_at_start;
  const unsolved = fails === undefined ? stubs.pass < Math.floor(r.pass / 10) : stubs.fail === fails;
  return !differ.length && r.fail === 0 && unsolved ? 0 : 1;
}
