// The Agent Plugins conformance score: every case of `apps/cli/tests/suite/aps/` run on its own,
// each in its own process with a deadline, counted by its exit code. Prints the failing cases by
// feature, then `score: <passed> / <total>` as its last line; exits 0 only when all pass.
//
// The total is the number of `#[test]` cases in the suite's sources, so a build that fails, or a
// case that no longer builds, scores as failing rather than shrinking the total.
//
// `sh scripts/aps-score.sh` runs it from the repository's root. APS_JOBS sets how many cases run
// side by side (4); APS_FILTER keeps only the cases whose name holds it.

import { spawn, spawnSync } from 'node:child_process'
import { readFileSync, readdirSync } from 'node:fs'
import { join } from 'node:path'

const PREFIX = 'suite::aps::'
const SOURCES = 'apps/cli/tests/suite/aps'
const ROOT_FILE = 'apps/cli/tests/suite/aps.rs'
const CASE_SECONDS = 300
const JOBS = Number(process.env.APS_JOBS || 4)
const FILTER = process.env.APS_FILTER || ''
const ENV = { ...process.env, TZ: 'UTC', RUST_BACKTRACE: '0' }

/// The cases the sources define: `#[test]` attributes, by file.
function sourceCount() {
  let count = 0
  for (const file of [ROOT_FILE, ...readdirSync(SOURCES).map((name) => join(SOURCES, name))]) {
    if (!file.endsWith('.rs')) continue
    const text = readFileSync(file, 'utf8')
    count += (text.match(/^\s*#\[test\]/gm) || []).length
  }
  return count
}

/// The test binary `cargo` builds for the integration target `all`, or null when it fails.
function build() {
  const cargo = spawnSync(
    'cargo',
    ['test', '-p', 'rig-cli', '--test', 'all', '--no-run', '--message-format=json'],
    { env: ENV, encoding: 'utf8', maxBuffer: 1 << 28 },
  )
  let executable = null
  for (const line of cargo.stdout.split('\n')) {
    if (!line.startsWith('{')) continue
    const message = JSON.parse(line)
    if (message.reason === 'compiler-artifact' && message.target?.name === 'all' && message.executable) {
      executable = message.executable
    }
  }
  if (cargo.status !== 0 || !executable) {
    const errors = cargo.stdout
      .split('\n')
      .filter((line) => line.startsWith('{'))
      .map((line) => JSON.parse(line))
      .filter((message) => message.reason === 'compiler-message' && message.message?.level === 'error')
      .map((message) => message.message.rendered)
    console.log('The suite does not build:')
    console.log((errors.join('\n') || cargo.stderr).split('\n').slice(0, 60).join('\n'))
    return null
  }
  return executable
}

/// The suite's cases the binary holds, by name.
function list(executable) {
  const listed = spawnSync(executable, ['--list', '--format', 'terse'], { env: ENV, encoding: 'utf8' })
  return listed.stdout
    .split('\n')
    .filter((line) => line.endsWith(': test'))
    .map((line) => line.slice(0, -': test'.length))
    .filter((name) => name.startsWith(PREFIX) && name.includes(FILTER))
}

/// One case run alone: whether it passed, and why not.
function runCase(executable, name) {
  return new Promise((resolve) => {
    const child = spawn(
      executable,
      ['--exact', name, '--include-ignored', '--test-threads', '1'],
      { env: ENV, detached: true, stdio: ['ignore', 'pipe', 'pipe'] },
    )
    let output = ''
    child.stdout.on('data', (chunk) => (output += chunk))
    child.stderr.on('data', (chunk) => (output += chunk))
    let late = false
    const deadline = setTimeout(() => {
      late = true
      try {
        process.kill(-child.pid, 'SIGKILL')
      } catch {}
    }, CASE_SECONDS * 1000)
    child.on('close', (code) => {
      clearTimeout(deadline)
      const passed = code === 0 && /\b1 passed\b/.test(output) && !late
      resolve({ name, passed, why: late ? `timed out after ${CASE_SECONDS} s` : reason(output) })
    })
  })
}

/// The panic message of a failed case, shortened.
function reason(output) {
  const lines = output.split('\n')
  const at = lines.findIndex((line) => line.includes('panicked at'))
  if (at < 0) return lines.filter(Boolean).slice(-3).join(' | ').slice(0, 400)
  return lines.slice(at + 1, at + 4).join(' | ').slice(0, 400)
}

/// `names` run `jobs` at a time.
async function runAll(executable, names, jobs) {
  const results = []
  let next = 0
  const worker = async () => {
    while (next < names.length) {
      const name = names[next++]
      results.push(await runCase(executable, name))
    }
  }
  await Promise.all(Array.from({ length: Math.max(1, jobs) }, worker))
  return results
}

const total = FILTER ? null : sourceCount()
const executable = build()
if (!executable) {
  console.log(`score: 0 / ${total ?? 0}`)
  process.exit(1)
}
const names = list(executable)
// Timing cases run last, alone, so the other cases do not slow one side of what they compare.
const timed = names.filter((name) => name.startsWith(`${PREFIX}perf::`))
const rest = names.filter((name) => !timed.includes(name))
const results = [...(await runAll(executable, rest, JOBS)), ...(await runAll(executable, timed, 1))]
const passed = results.filter((result) => result.passed).length
const count = Math.max(total ?? names.length, names.length)

const failing = new Map()
for (const result of results.filter((result) => !result.passed)) {
  const [feature, ...rest] = result.name.slice(PREFIX.length).split('::')
  if (!failing.has(feature)) failing.set(feature, [])
  failing.get(feature).push(`${rest.join('::')}: ${result.why}`)
}
for (const [feature, cases] of [...failing].sort()) {
  console.log(`\n${feature} (${cases.length} failing)`)
  for (const line of cases.sort()) console.log(`  ${line}`)
}
if (count > names.length) console.log(`\n${count - names.length} case(s) of the sources are not in the binary`)
console.log(`\nscore: ${passed} / ${count}`)
process.exit(passed === count ? 0 : 1)
