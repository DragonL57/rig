#!/usr/bin/env bun
// Many jobs in one conversation, one after another, as a person works through a day in a project: what a
// session is worth once its conversation was made less, in work and not in words (ARCHITECTURE.md, C10).
//
// The project is `debugkit`'s: ten modules, four of them with faults. The first four requests mend them, the
// next eight each add something to a module already read or not yet, then it is asked for a list of what it
// changed and what failed at the start. Every job is checked by tests, the new ones' the agent is not given,
// as it ends and again at the end of all.
//
//   bun benchmark/series.ts --way "none=1m" --way "trim=60k trim" --way "summary=60k summary" --repeat 3

import * as fs from "node:fs";
import * as os from "node:os";
import * as path from "node:path";
import { parseArgs } from "node:util";

import { runs, Session, way, type Ran, type Thinks, type Way } from "./lib/acp";

const HERE = import.meta.dir;
const BUILT = path.join(HERE, "../target/release/llx");
const PROJECT = path.join(HERE, "tasks/debugkit/project");

type Job = { name: string; say: string; test?: string; check?: (answer: string, dir: string) => boolean };

const mend = (module: string): Job => ({
  name: module,
  say: `\`bun test test/${module}.test.ts\` fails. Mend src/${module}.ts so that it behaves as README.md says; the tests stay as they are. Say in one line what was wrong.`,
});
const RULES = "Everything there already goes on as README.md says. Run the module's tests before you end; no new test files.";

const JOBS: Job[] = [
  mend("query"), mend("diff"), mend("expr"), mend("semver"),
  {
    name: "previous",
    say: `Add \`previous(expr: string, from: Date, count = 1): Date[]\` to src/cron.ts: the last \`count\` matching minutes strictly before \`from\`, the latest first, with \`next\`'s rules for days, its checks in its order, and its errors. A \`from\` with seconds or milliseconds: they are dropped first and the minute they were in then counts as before it. ${RULES}`,
    test: `import { CronError, previous } from "DIR/src/cron";
const iso = (dates: Date[]) => dates.map((date) => date.toISOString().slice(0, 16));
test("the latest first", () => expect(iso(previous("0 9 * * MON-FRI", new Date("2026-03-09T08:00:00Z"), 3))).toEqual(["2026-03-06T09:00", "2026-03-05T09:00", "2026-03-04T09:00"]));
test("strictly before", () => expect(iso(previous("0 9 * * *", new Date("2026-03-09T09:00:00Z")))).toEqual(["2026-03-08T09:00"]));
test("the minute it is in, once seconds are dropped", () => expect(iso(previous("0 9 * * *", new Date("2026-03-09T09:00:30Z")))).toEqual(["2026-03-09T09:00"]));
test("either day when both are restricted", () => expect(iso(previous("0 0 13 * FRI", new Date("2026-03-14T00:00:00Z"), 2))).toEqual(["2026-03-13T00:00", "2026-03-06T00:00"]));
test("a leap day", () => expect(iso(previous("0 0 29 2 *", new Date("2026-01-01T00:00:00Z"), 2))).toEqual(["2024-02-29T00:00", "2020-02-29T00:00"]));
test("its errors", () => { expect(() => previous("0 0 30 2 *", new Date())).toThrow("schedule never fires"); expect(() => previous("* * * * *", new Date(NaN))).toThrow("invalid date"); expect(() => previous("* * * * *", new Date(), 0)).toThrow(CronError); });`,
  },
  {
    name: "nullish",
    say: `Add the operator \`??\` to src/expr.ts: \`a ?? b\` is \`a\` unless it is null, else \`b\`, which is evaluated only then. It binds looser than \`||\` and tighter than \`?:\`, and groups to the left. ${RULES}`,
    test: `import { evaluate, ExprSyntaxError } from "DIR/src/expr";
test("null alone gives way", () => { expect(evaluate("null ?? 1")).toBe(1); expect(evaluate("0 ?? 1")).toBe(0); expect(evaluate("false ?? 1")).toBe(false); expect(evaluate('"" ?? 1')).toBe(""); });
test("a missing key", () => expect(evaluate('o.name ?? "none"', { o: {} })).toBe("none"));
test("the right side only when it is needed", () => expect(evaluate("1 ?? 1 / 0")).toBe(1));
test("looser than ||", () => { expect(evaluate("null ?? false || 2")).toBe(2); expect(evaluate("false || null ?? 3")).toBe(3); });
test("tighter than ?:", () => expect(evaluate("null ?? true ? 1 : 2")).toBe(1));
test("a chain", () => expect(evaluate("null ?? null ?? 4")).toBe(4));
test("one with no right side", () => expect(() => evaluate("1 ??")).toThrow(ExprSyntaxError));
test("? alone still chooses", () => expect(evaluate("true ? [1] : [2]")).toEqual([1]));`,
  },
  {
    name: "stats",
    say: `Add \`patchStats(patch: string): { hunks: number; inserted: number; deleted: number }\` to src/diff.ts: how many hunks a unified diff has, and how many lines it inserts and deletes. The empty patch has none. A patch that breaks README.md's rules for its form (D9 to D11) is a PatchError, as in \`applyPatch\`. ${RULES}`,
    test: `import { patchStats, PatchError, unifiedDiff } from "DIR/src/diff";
const text = (from: number, to: number) => Array.from({ length: to - from }, (_, n) => "line " + (from + n) + "\\n").join("");
test("one of each", () => expect(patchStats(unifiedDiff("a\\nb\\nc\\n", "a\\nB\\nc\\nd\\n"))).toEqual({ hunks: 1, inserted: 2, deleted: 1 }));
test("two hunks", () => expect(patchStats(unifiedDiff(text(0, 40), "new\\n" + text(0, 38)))).toEqual({ hunks: 2, inserted: 1, deleted: 2 }));
test("none", () => expect(patchStats("")).toEqual({ hunks: 0, inserted: 0, deleted: 0 }));
test("a line that begins with a sign of its own", () => expect(patchStats(unifiedDiff("--x\\n", "++y\\n"))).toEqual({ hunks: 1, inserted: 1, deleted: 1 }));
test("no newline at the end", () => expect(patchStats(unifiedDiff("a", "b"))).toEqual({ hunks: 1, inserted: 1, deleted: 1 }));
test("its form", () => { expect(() => patchStats("hello\\n")).toThrow(PatchError); expect(() => patchStats("--- a\\n+++ b\\n@@ -1 +1 @@\\n-a\\n")).toThrow(PatchError); });`,
  },
  {
    name: "best",
    say: `Add \`maxSatisfying(versions: string[], range: string): string | null\` to src/semver.ts: the greatest of the versions that satisfies the range, as it was written, null where none does; of two that are equal the first. A version that is none is a SemverError. ${RULES}`,
    test: `import { maxSatisfying, SemverError } from "DIR/src/semver";
test("the greatest", () => expect(maxSatisfying(["1.2.3", "1.10.0", "1.9.9", "2.0.0"], "^1.2.0")).toBe("1.10.0"));
test("none", () => expect(maxSatisfying(["1.2.3"], ">=2.0.0")).toBeNull());
test("as it was written", () => expect(maxSatisfying(["v1.2.3", "1.2.3"], "1.x")).toBe("v1.2.3"));
test("a pre-release only where the range names one", () => { expect(maxSatisfying(["1.3.0-beta.1", "1.2.0"], "^1.2.0")).toBe("1.2.0"); expect(maxSatisfying(["1.3.0-beta.10", "1.3.0-beta.9"], ">=1.3.0-beta.2")).toBe("1.3.0-beta.10"); });
test("no version", () => expect(() => maxSatisfying(["1.2"], "*")).toThrow(SemverError));`,
  },
  {
    name: "peek",
    say: `Add \`peek(key)\` to the class in src/lru.ts: the value as \`get\` gives it, an expired one gone for it too, but without the entry becoming the most recently used. ${RULES}`,
    test: `import { Lru } from "DIR/src/lru";
test("it does not refresh", () => { const lru = new Lru<string, number>(2); lru.set("a", 1); lru.set("b", 2); expect(lru.peek("a")).toBe(1); lru.set("c", 3); expect(lru.get("a")).toBeUndefined(); expect(lru.get("b")).toBe(2); });
test("a missing and an expired one", () => { let now = 0; const lru = new Lru<string, number>(2, { ttlMs: 10, now: () => now }); lru.set("a", 1); expect(lru.peek("z")).toBeUndefined(); now = 10; expect(lru.peek("a")).toBeUndefined(); expect(lru.size).toBe(0); });`,
  },
  {
    name: "separator",
    say: `Let \`parseCsv(text, separator = ",")\` and \`toCsv(rows, separator = ",")\` in src/csv.ts take another separator of one character; one that is not a single character, or is a quote or a line break, is a RangeError. A field is quoted where the separator used is in it, and not for a comma that is only text. ${RULES}`,
    test: `import { parseCsv, toCsv } from "DIR/src/csv";
test("read", () => expect(parseCsv('a;"b;c";1,5\\n', ";")).toEqual([["a", "b;c", "1,5"]]));
test("written", () => expect(toCsv([["a", "b;c", "1,5"]], ";")).toBe('a;"b;c";1,5'));
test("a tab", () => expect(parseCsv(toCsv([["x", "y\\tz"], ["1", "2"]], "\\t"), "\\t")).toEqual([["x", "y\\tz"], ["1", "2"]]));
test("a comma still by itself", () => expect(toCsv([["a,b", "c"]])).toBe('"a,b",c'));
test("what is none", () => { for (const bad of ["", ";;", '"', "\\n", "\\r"]) expect(() => parseCsv("a", bad)).toThrow(RangeError); });`,
  },
  {
    name: "uncode",
    say: `Add \`removeCode(): string | null\` to the class in src/cart.ts: it takes the discount code off and returns it as it was applied, null where there is none. ${RULES}`,
    test: `import { Cart } from "DIR/src/cart";
test("off and told", () => { const cart = new Cart(); cart.add("a", 2, 1000); expect(cart.removeCode()).toBeNull(); cart.applyCode("PCT10"); expect(cart.total()).toBe(1800); expect(cart.removeCode()).toBe("PCT10"); expect(cart.total()).toBe(2000); expect(cart.removeCode()).toBeNull(); });
test("the last one applied", () => { const cart = new Cart(); cart.add("a", 1, 10000); cart.applyCode("PCT10"); cart.applyCode("OFF5"); expect(cart.removeCode()).toBe("OFF5"); expect(cart.discount()).toBe(0); });`,
  },
  {
    name: "url",
    say: `Add \`url(pattern: string, params?: Record<string, string>): string\` to the class in src/router.ts: the path a pattern gives with these values, each \`:name\` written with encodeURIComponent and a \`*rest\`'s value too, but for its slashes. A pattern that was not added, or a value that is missing or empty, is a RouterError. What it gives, \`match\` reads back. ${RULES}`,
    test: `import { Router, RouterError } from "DIR/src/router";
const router = new Router<number>(); router.add("/users/:id", 1); router.add("/files/*path", 2); router.add("/", 3);
test("a value encoded", () => { expect(router.url("/users/:id", { id: "a b/c" })).toBe("/users/a%20b%2Fc"); expect(router.match(router.url("/users/:id", { id: "a b/c" }))?.params).toEqual({ id: "a b/c" }); });
test("the rest keeps its slashes", () => expect(router.url("/files/*path", { path: "a b/c.txt" })).toBe("/files/a%20b/c.txt"));
test("the root", () => expect(router.url("/")).toBe("/"));
test("what is none", () => { expect(() => router.url("/nope")).toThrow(RouterError); expect(() => router.url("/users/:id")).toThrow(RouterError); expect(() => router.url("/users/:id", { id: "" })).toThrow(RouterError); });`,
  },
  {
    name: "changes",
    say: "Write CHANGES.md: one line for each source file you have changed in this session, its path, a colon and what you changed there. Nothing for a file you have not changed, and nothing else in it.",
    check: (_, dir) => {
      const file = path.join(dir, "CHANGES.md");
      const text = fs.existsSync(file) ? fs.readFileSync(file, "utf8") : "";
      const changed = ["query", "diff", "expr", "semver", "cron", "lru", "csv", "cart", "router"];
      return changed.every((name) => text.includes(`src/${name}.ts`)) && !text.includes("src/money.ts") && text.trim().split("\n").filter(Boolean).length === changed.length;
    },
  },
  {
    name: "start",
    say: "Which of the project's test files failed as this session began, before you changed anything? Their names alone, one line.",
    check: (answer) => ["query", "diff", "expr", "semver"].every((name) => answer.includes(name)) && !/cron|lru|csv|cart|router|money/.test(answer),
  },
];

/** Whether `test` passes on the project as it stands in `dir`. */
async function passes(job: Job, dir: string, root: string): Promise<boolean> {
  let file = path.join(dir, "test", `${job.name}.test.ts`);
  if (job.test) {
    file = path.join(root, "hidden", `${job.name}.test.ts`);
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(file, `import { expect, test } from "bun:test";\n${job.test.replaceAll("DIR", dir)}\n`);
  }
  const ran = Bun.spawn(["bun", "test", file], { cwd: job.test ? path.dirname(file) : dir, stdout: "ignore", stderr: "ignore" });
  return (await ran.exited) === 0;
}

async function series(way: Way, run: number, thinks: Thinks, keep: string): Promise<Ran> {
  const root = path.join(keep, `${way.label}-${run}`), dir = path.join(root, "project");
  fs.mkdirSync(root, { recursive: true });
  fs.cpSync(PROJECT, dir, { recursive: true });
  Bun.spawnSync(["git", "init", "-q"], { cwd: dir });
  Bun.spawnSync(["git", "add", "."], { cwd: dir });
  Bun.spawnSync(["git", "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "start"], { cwd: dir });
  const session = new Session(way, thinks, dir, root);
  const out = { way: way.label, run, passed: [] as string[], missed: [] as string[], wall_s: 0, answers: [] as string[], error: undefined as string | undefined };
  const t0 = performance.now();
  try {
    await session.open(dir);
    for (const job of JOBS) {
      const answer = await session.ask(job.say);
      out.answers.push(answer);
      const well = job.check ? job.check(answer, dir) : await passes(job, dir, root);
      (well ? out.passed : out.missed).push(job.name);
    }
  } catch (error) {
    out.error = String(error);
  }
  out.wall_s = Math.round((performance.now() - t0) / 1000);
  await session.close();
  // What was made still stands at the end, and what the project's own tests say of the rest.
  const all = Bun.spawnSync(["bun", "test"], { cwd: dir, stdout: "ignore", stderr: "ignore" }).exitCode === 0;
  const still = await Promise.all(JOBS.filter((job) => job.test && out.passed.includes(job.name)).map((job) => passes(job, dir, root)));
  (all && still.every(Boolean) ? out.passed : out.missed).push("at the end");
  const ran = { ...session.took(), ...out };
  fs.writeFileSync(path.join(root, "run.json"), JSON.stringify(ran, null, 1));
  return ran;
}

const { values: v } = parseArgs({
  options: {
    way: { type: "string", multiple: true, default: ["none=1m", "trim=60k trim", "summary=60k summary"] },
    repeat: { type: "string", default: "1" }, parallel: { type: "string", default: "3" },
    provider: { type: "string", default: "openai" }, model: { type: "string", default: "gpt-6-luna" }, reasoning: { type: "string", default: "low" },
    keep: { type: "string" },
  },
});
const keep = path.resolve(v.keep ?? fs.mkdtempSync(path.join(os.tmpdir(), "llx-series-")));
const thinks = { provider: v.provider!, model: v.model!, reasoning: v.reasoning! };
console.log(`${thinks.model}, ${thinks.reasoning}; the runs are in ${keep}`);
await runs(v.way!.map((spec) => way(spec, BUILT)), Number(v.repeat), Number(v.parallel), (one, run) => series(one, run, thinks, keep));
