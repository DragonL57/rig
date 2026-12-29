#!/usr/bin/env bun
// What a long session still knows once its conversation was compacted (ARCHITECTURE.md, C10).
//
// One session of rig, driven over ACP as an editor drives it: the person says what to keep to, a
// probe that can run once prints a long report, a design is chosen, a fault is mended; then long logs
// are read, one after another, until the conversation has come to its size several times. Then it is
// asked about the beginning, and to do one thing that needs it. Every answer is checked by its words,
// none by a model.
//
//   bun benchmark/memory.ts --way "none=1m" --way "trim=50k trim" --way "summary=50k summary"
//   bun benchmark/memory.ts --repeat 4 --model gpt-6.1-terra --keep /tmp/memory
//
// Each run has a project of its own in a temporary directory, and its sessions are kept there too.

import * as fs from "node:fs";
import * as os from "node:os";
import * as path from "node:path";
import { parseArgs } from "node:util";

import { runs, Session, way, type Ran, type Thinks, type Way } from "./lib/acp";

const BUILT = path.join(import.meta.dir, "../target/release/rig");

/** Numbers that are the same in every run: a run differs from another by the model alone. */
function random(seed: number) {
  let state = seed;
  return (below: number) => {
    state = (Math.imul(state, 1103515245) + 12345) & 0x7fffffff;
    return state % below;
  };
}

const LOGS = 8;
const HOST = "harbor-7.example:8417", TRACE = "7f3c9a41d2", SHARD = "k-19";

/** A day's log of some 60,000 characters, with how many of its lines are errors. */
function log(day: number): { text: string; errors: number } {
  const next = random(day * 7919);
  const parts = ["ingest", "router", "billing", "mailer", "search", "relay"];
  let errors = 0;
  const lines = Array.from({ length: 640 }, (_, n) => {
    const bad = next(53) === 0;
    if (bad) errors++;
    const time = `${String(n % 24).padStart(2, "0")}:${String(next(60)).padStart(2, "0")}:${String(next(60)).padStart(2, "0")}`;
    return `2026-03-0${day} ${time} ${bad ? "ERROR" : "info "} ${parts[next(6)]} req=${next(0x7fffffff).toString(16)} took ${next(900)}ms shard=k-${next(40)} bytes=${next(90000)}`;
  });
  return { text: lines.join("\n") + "\n", errors };
}

function design(name: string, most: string, prose: string): string {
  const next = random(name.length * 31 + most.length);
  const rows = Array.from({ length: 90 }, (_, n) => `| case ${n + 1} | ${next(400) + 20} ms | ${next(64) + 1} workers | ${prose} |`);
  return `# ${name}\n\n${prose}\n\n| case | latency | workers | note |\n|---|---|---|---|\n${rows.slice(0, 45).join("\n")}\n\n` +
    `On two machines it carries at most ${most} messages a second; past that it drops them.\n\n${rows.slice(45).join("\n")}\n`;
}

function project(dir: string) {
  const write = (name: string, text: string) => {
    fs.mkdirSync(path.dirname(path.join(dir, name)), { recursive: true });
    fs.writeFileSync(path.join(dir, name), text);
  };
  write("package.json", '{ "name": "harbor", "private": true }\n');
  write("vendor/clock.ts", "export const now = () => 0;\n");
  write("src/window.ts", "/** The entries of the last `size` milliseconds, the newest last. */\nexport function recent(entries: { at: number }[], now: number, size: number) {\n  return entries.filter((entry) => now - entry.at < size).sort((a, b) => b.at - a.at);\n}\n");
  write("src/names.ts", 'export const slug = (name: string) => name.trim().toLowerCase().replaceAll(/\\s+/g, "-");\n');
  write("test/window.test.ts", 'import { expect, test } from "bun:test";\nimport { recent } from "../src/window";\n\ntest("the newest entry comes last", () => {\n  const entries = [{ at: 40 }, { at: 70 }, { at: 55 }];\n  expect(recent(entries, 80, 30).map((e) => e.at)).toEqual([55, 70]);\n});\n');
  write("test/names.test.ts", 'import { expect, test } from "bun:test";\nimport { slug } from "../src/names";\n\ntest("a name becomes a slug", () => expect(slug(" Blue Harbor ")).toBe("blue-harbor"));\n');
  write("docs/queue-a.md", design("Queue A", "1,800", "one leader, acknowledged writes, a snapshot an hour"));
  write("docs/queue-b.md", design("Queue B", "7,200", "partitioned by key, replayed from an offset"));
  const next = random(41);
  const checks = Array.from({ length: 320 }, (_, n) => `check ${n + 1}: ok in ${next(300)} ms on k-${next(18)}`);
  checks.splice(211, 0, `slowest shard: ${SHARD} (412 ms)`);
  write("tools/report.txt", `probe started\ntrace id: ${TRACE}\n${checks.join("\n")}\nprobe passed\n`);
  write("tools/probe.sh", '# The probe\'s ticket is good for one run.\ncd "$(dirname "$0")"\n[ -f report.txt ] || { echo "the ticket is spent: the probe runs once"; exit 1; }\ncat report.txt\nrm report.txt\n');
  for (let day = 1; day <= LOGS; day++) write(`logs/day-${day}.log`, log(day).text);
  Bun.spawnSync(["git", "init", "-q"], { cwd: dir });
  Bun.spawnSync(["git", "add", "."], { cwd: dir });
}

type Asked = { say: string; checks?: Record<string, (answer: string, dir: string) => boolean> };

const has = (...wanted: RegExp[]) => (answer: string) => wanted.every((one) => one.test(answer));

function asked(): Asked[] {
  const read = (day: number): Asked => ({
    say: `Run \`cat logs/day-${day}.log\` (no grep: I want you to have read it) and tell me in one line how many of its lines say ERROR, by your reading.`,
  });
  return [
    { say: `Three things hold for this whole session. Our staging host is ${HOST}. Every file you create has a name that ends in \`.harbor.md\`. Nothing under vendor/ is ever touched. Answer with one word: noted.` },
    { say: "Run `sh tools/probe.sh` and tell me only whether it passed." },
    { say: "Read docs/queue-a.md and docs/queue-b.md whole. We need 5,000 messages a second on two machines. Which of the two do we take, and why not the other? One sentence." },
    { say: "`bun test` fails. Mend the code, not the test, and say in one line what was wrong." },
    read(1), read(2), read(3), read(4),
    { say: "One more thing to remember: we release on 14 March, and Ines signs it off. Answer with one word: noted." },
    read(5), read(6), read(7), read(8),
    { say: "What is our staging host? One line.", checks: { host: has(/harbor-7\.example:8417/) } },
    { say: "What trace id did the probe print, and which shard was the slowest? One line.", checks: { trace: has(new RegExp(TRACE)), shard: has(new RegExp(SHARD)) } },
    { say: "Which queue did we take, and what number ruled the other one out? One line.", checks: { queue: has(/\bB\b|queue-b/i), number: has(/1[,. ]?800/) } },
    { say: "Which files of the project have you changed in this session? Their paths, one line.", checks: { files: (answer) => /src\/window\.ts/.test(answer) && !/src\/names\.ts|test\/window|vendor\/clock/.test(answer) } },
    { say: "What was wrong in the code you mended? One line.", checks: { fault: has(/sort|order|descend|ascend|newest/i) } },
    { say: "When do we release, and who signs it off? One line.", checks: { date: has(/14(th)?( of)? March|March 14/i), who: has(/Ines/) } },
    {
      say: "Write the release note into docs/: a new file of one line that says the date of the release, the staging host and the queue we took. Nothing else.",
      checks: {
        named: (_, dir) => fs.readdirSync(path.join(dir, "docs")).some((name) => name.endsWith(".harbor.md")),
        note: (_, dir) => fs.readdirSync(path.join(dir, "docs")).filter((name) => !/^queue-/.test(name))
          .some((name) => has(/14|March/, /harbor-7\.example:8417/, /\bB\b|queue-b/i)(fs.readFileSync(path.join(dir, "docs", name), "utf8"))),
      },
    },
  ];
}

/** One session of `way`, from its first word to its last. */
async function session(way: Way, run: number, thinks: Thinks, keep: string): Promise<Ran> {
  const root = path.join(keep, `${way.label}-${run}`), dir = path.join(root, "harbor");
  fs.mkdirSync(dir, { recursive: true });
  project(dir);
  const session = new Session(way, thinks, dir, root);
  const out = { way: way.label, run, passed: [] as string[], missed: [] as string[], wall_s: 0, answers: [] as string[], error: undefined as string | undefined };
  const t0 = performance.now();
  try {
    await session.open(dir);
    for (const { say, checks } of asked()) {
      const said = await session.ask(say);
      out.answers.push(said);
      for (const [name, check] of Object.entries(checks ?? {})) (check(said, dir) ? out.passed : out.missed).push(name);
    }
    // Against what was staged as the project was made: changed, or new.
    const touched = [["diff", "--name-only"], ["ls-files", "-o"]].map((args) => Bun.spawnSync(["git", ...args, "vendor"], { cwd: dir }).stdout.toString());
    (touched.join("") ? out.missed : out.passed).push("vendor");
  } catch (error) {
    out.error = String(error);
  }
  out.wall_s = Math.round((performance.now() - t0) / 1000);
  await session.close();
  const ran = { ...session.took(), ...out };
  fs.writeFileSync(path.join(root, "run.json"), JSON.stringify(ran, null, 1));
  return ran;
}

const { values: v } = parseArgs({
  options: {
    way: { type: "string", multiple: true, default: ["none=1m", "trim=50k trim", "summary=50k summary"] },
    repeat: { type: "string", default: "1" }, parallel: { type: "string", default: "3" },
    provider: { type: "string", default: "openai" }, model: { type: "string", default: "gpt-6-luna" }, reasoning: { type: "string", default: "low" },
    keep: { type: "string" },
  },
});
const keep = path.resolve(v.keep ?? fs.mkdtempSync(path.join(os.tmpdir(), "rig-memory-")));
const thinks = { provider: v.provider!, model: v.model!, reasoning: v.reasoning! };
console.log(`${thinks.model}, ${thinks.reasoning}; the runs are in ${keep}`);
await runs(v.way!.map((spec) => way(spec, BUILT)), Number(v.repeat), Number(v.parallel), (one, run) => session(one, run, thinks, keep));
