// One session of llx driven over ACP, as an editor drives it, and what its record says it took.

import * as fs from "node:fs";
import * as path from "node:path";

export type Thinks = { provider: string; model: string; reasoning: string };
/** `label=value` or `label@/path/to/another/llx=value`: a build and what its `--autocompact` is given. */
export type Way = { label: string; value: string; binary: string };

export function way(spec: string, built: string): Way {
  const [, label, binary, value] = /^([^=@]+)(?:@([^=]+))?=(.*)$/.exec(spec) ?? [];
  if (!label) throw new Error(`--way ${spec}: a label, then = and what --autocompact is given`);
  return { label, value: value ?? "", binary: binary ? path.resolve(binary) : built };
}

export type Took = { compactions: number; requests: number; largest: number; input: number; cached: number; output: number; cost: number; summary_s: number };

export class Session {
  #child; #waiting = new Map<number, (message: any) => void>(); #said = ""; #id = 0; #session = ""; #record: string;

  /** llx working in `dir`, its sessions, its record and its errors under `root`. */
  constructor(way: Way, thinks: Thinks, dir: string, root: string) {
    this.#record = path.join(root, "record");
    this.#child = Bun.spawn([way.binary, "acp", "-y", "--provider", thinks.provider, "--model", thinks.model, "--reasoning", thinks.reasoning, ...(way.value ? ["--autocompact", way.value] : [])], {
      cwd: dir, stdin: "pipe", stdout: "pipe", stderr: Bun.file(path.join(root, "stderr.txt")),
      env: { ...process.env, LLX_RECORD: this.#record, LLX_SESSIONS: path.join(root, "sessions") },
    });
    this.#read();
  }

  async #read() {
    let rest = "";
    const decoder = new TextDecoder();
    for await (const piece of this.#child.stdout) {
      rest += decoder.decode(piece, { stream: true });
      const lines = rest.split("\n");
      rest = lines.pop() ?? "";
      for (const line of lines.filter(Boolean)) {
        const message = JSON.parse(line);
        const update = message.params?.update;
        if (update?.sessionUpdate === "agent_message_chunk") this.#said += update.content?.text ?? "";
        if (message.id !== undefined && !message.method) this.#waiting.get(message.id)?.(message);
      }
    }
    for (const done of this.#waiting.values()) done({ error: { message: "llx ended" } });
  }

  #call(method: string, params: unknown) {
    return new Promise<any>((resolve, reject) => {
      const mine = ++this.#id;
      this.#waiting.set(mine, (message) => { this.#waiting.delete(mine); message.error ? reject(new Error(JSON.stringify(message.error))) : resolve(message.result); });
      this.#child.stdin.write(JSON.stringify({ jsonrpc: "2.0", id: mine, method, params }) + "\n");
      this.#child.stdin.flush();
    });
  }

  async open(dir: string) {
    await this.#call("initialize", { protocolVersion: 1, clientCapabilities: {} });
    this.#session = (await this.#call("session/new", { cwd: dir, mcpServers: [] })).sessionId;
  }

  /** What the model says until it has done what `say` asks. */
  async ask(say: string): Promise<string> {
    this.#said = "";
    await this.#call("session/prompt", { sessionId: this.#session, prompt: [{ type: "text", text: say }] });
    return this.#said.trim();
  }

  async close() {
    this.#child.kill();
    await this.#child.exited;
  }

  /** What the session's record says it took, its agents' requests too. */
  took(): Took {
    const took: Took = { compactions: 0, requests: 0, largest: 0, input: 0, cached: 0, output: 0, cost: 0, summary_s: 0 };
    const files = fs.existsSync(this.#record) ? fs.readdirSync(this.#record) : [];
    const events = files.flatMap((file) => fs.readFileSync(path.join(this.#record, file), "utf8").split("\n").filter(Boolean).map((line) => JSON.parse(line)));
    events.forEach((event, at) => {
      if (event.kind === "elided") {
        took.compactions++;
        if (/summed up/.test(event.stages)) took.summary_s += (events[at - 1]?.ms ?? 0) / 1000;
      }
      if (event.kind !== "turn") return;
      took.requests++;
      took.largest = Math.max(took.largest, event.input_tokens);
      took.input += event.input_tokens;
      took.cached += event.cached_tokens;
      took.output += event.output_tokens;
      took.cost += event.cost;
    });
    return took;
  }
}

export type Ran = Took & { way: string; run: number; passed: string[]; missed: string[]; wall_s: number; answers: string[]; error?: string };

/** `repeat` runs of each way, `parallel` at once, each told as it ends; then what they took and what they passed. */
export async function runs(ways: Way[], repeat: number, parallel: number, one: (way: Way, run: number) => Promise<Ran>) {
  const jobs = Array.from({ length: repeat }, (_, run) => ways.map((way) => ({ way, run: run + 1 }))).flat();
  const ran: Ran[] = [];
  await Promise.all(Array.from({ length: parallel }, async () => {
    for (let job = jobs.shift(); job; job = jobs.shift()) {
      const it = await one(job.way, job.run);
      ran.push(it);
      const missed = it.missed.length ? ` (missed ${it.missed.join(", ")})` : "";
      console.error(`${it.way}-${it.run}: ${it.passed.length} of ${it.passed.length + it.missed.length}${missed}, ${it.compactions} compactions, ${it.requests} requests, $${it.cost.toFixed(4)}, ${it.wall_s} s${it.error ? `, ${it.error}` : ""}`);
    }
  }));
  const median = (numbers: number[]) => numbers.sort((a, b) => a - b)[Math.floor(numbers.length / 2)] ?? 0;
  const names = [...new Set(ran.flatMap((it) => [...it.passed, ...it.missed]))];
  console.log(`\n| way | passed | compactions | requests | largest, k | input, k | cached % | output, k | cost $ | wall s | summing up s |\n|---|---|---|---|---|---|---|---|---|---|---|`);
  for (const { label } of ways) {
    const mine = ran.filter((it) => it.way === label);
    const m = (of: (it: Ran) => number) => median(mine.map(of));
    const share = mine.reduce((s, it) => s + it.passed.length, 0) / Math.max(1, mine.reduce((s, it) => s + it.passed.length + it.missed.length, 0));
    console.log(`| ${label} | ${(100 * share).toFixed(0)} % | ${m((o) => o.compactions)} | ${m((o) => o.requests)} | ${(m((o) => o.largest) / 1000).toFixed(0)} | ${(m((o) => o.input) / 1000).toFixed(0)} | ${(100 * m((o) => o.cached / Math.max(1, o.input))).toFixed(0)} | ${(m((o) => o.output) / 1000).toFixed(1)} | ${m((o) => o.cost).toFixed(4)} | ${m((o) => o.wall_s)} | ${m((o) => o.summary_s).toFixed(0)} |`);
  }
  console.log(`\n| way | ${names.join(" | ")} |\n|---|${names.map(() => "---").join("|")}|`);
  for (const { label } of ways) {
    const mine = ran.filter((it) => it.way === label);
    console.log(`| ${label} | ${names.map((name) => `${mine.filter((it) => it.passed.includes(name)).length}/${mine.length}`).join(" | ")} |`);
  }
}
