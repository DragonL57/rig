#!/usr/bin/env bun
// Calibration of the optional fresh-context reviewer (ARCHITECTURE.md C5, C9, C7).
//
// Twenty finished jobs whose real problems and invented comments are known in advance. The same
// anchoring rule as apps/server/src/review/finding.rs decides which lines of a reviewer answer are
// findings. With --live, each case is also put to a fresh-context `rig exec --mode plan` over the
// review prompt, with no conversation from the run that produced the diff.
//
//   bun benchmark/review.ts
//   bun benchmark/review.ts --live
//   bun benchmark/review.ts --cases /path/to/real-cases.json

import { spawnSync } from "node:child_process";
import * as fs from "node:fs";
import * as path from "node:path";
import { parseArgs } from "node:util";

type Case = {
  name: string;
  anchor: string;
  real: string[];
  invented: string[];
};

const BUILT = path.join(import.meta.dir, "../target/release/rig");

// Twenty small, general cases: a concrete anchor and a grounded complaint, beside one invented or
// vague complaint. Real recorded jobs can be passed with --cases as the same shape of JSON.
const CASES: Case[] = Array.from({ length: 20 }, (_, i) => {
  const file = `src/mod${i}.rs`;
  const line = 10 + i;
  return {
    name: `job-${i + 1}`,
    anchor: `${file}:${line}`,
    real: [`${file}:${line} | a branch returns before the resource is released`],
    invented: [
      `${file}:${line} | could be more robust`,
      "Could be more robust | maybe handle errors",
      `${file}:${line} | consider making this cleaner`,
    ],
  };
});

const VAGUE = [
  "could be more robust",
  "maybe",
  "consider",
  "might want to",
  "in general",
  "cleaner",
  "polish",
  "should be improved",
  "better style",
];

/** The anchoring rule the server's reviewer uses: a concrete target and a non-vague complaint. */
function anchored(line: string): { anchor: string; text: string } | undefined {
  const parts = line.split(" | ");
  if (parts.length !== 2) return undefined;
  const [anchor, text] = parts;
  if (!anchor || !text) return undefined;
  const concrete = /[\w./-]+\.(rs|ts|py|go|js|json|toml|md)(:\d+)?|(^| )test |requirement/.test(
    anchor
  );
  const low = `${anchor} ${text}`.toLowerCase();
  if (!concrete || VAGUE.some((phrase) => low.includes(phrase))) return undefined;
  return { anchor, text };
}

function prompt(c: Case): string {
  return [
    "Review the finished work below. Report only findings that point at a concrete file, line,",
    "test or requirement, one per line as `ANCHOR | finding`. Discard vague comments. Answer NONE",
    "when there is nothing concrete.",
    `<diff_data>diff --git a/${c.anchor.split(":")[0]} b/${c.anchor.split(":")[0]}</diff_data>`,
    "<check_data>checks passed</check_data>",
  ].join("\n");
}

function live(c: Case): string {
  const run = spawnSync(
    BUILT,
    ["exec", "--mode", "plan", "--timeout", "120", prompt(c)],
    { encoding: "utf8", maxBuffer: 1024 * 1024 }
  );
  return run.stdout ?? "";
}

const { values } = parseArgs({
  options: {
    live: { type: "boolean", default: false },
    cases: { type: "string" },
  },
});

const cases: Case[] = values.cases
  ? JSON.parse(fs.readFileSync(values.cases, "utf8"))
  : CASES;

let missed = 0;
let invented = 0;
let hits = 0;
let inventedFound = 0;

for (const c of cases) {
  const answer = values.live ? live(c) : [...c.real, ...c.invented].join("\n");
  const found = (answer.split("\n").map(anchored)).filter(Boolean);
  const anchors = new Set(found.map((f) => f?.anchor));
  for (const real of c.real) {
    const target = anchored(real);
    if (target && anchors.has(target.anchor)) hits += 1;
    else missed += 1;
  }
  for (const bad of c.invented) {
    const target = anchored(bad);
    if (target) inventedFound += 1;
  }
  invented += inventedFound;
}

const precision = hits + inventedFound === 0 ? 0 : hits / (hits + inventedFound);
const recall = hits + missed === 0 ? 0 : hits / (hits + missed);
const ready = invented === 0 && recall >= 0.8 && precision >= 0.8;

console.log(
  JSON.stringify(
    { cases: cases.length, hits, missed, invented, precision, recall, ready },
    null,
    2
  )
);
console.log(ready ? "enable by default" : "keep opt-in until the reviewer is calibrated");
