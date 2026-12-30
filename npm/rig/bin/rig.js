#!/usr/bin/env node
// The `rig` command of the npm package `@dragonl57/rig` (docs/install.md, "npm"). It finds this
// system's executable in the platform package `@dragonl57/rig-<os>-<arch>`, an optional
// dependency npm installs only where its `os` and `cpu` match, and runs it with this process's
// arguments and stdio. It ends as the executable ends: with its exit code, or by the signal that
// stopped it. The executable is the release's own file; this script only finds and starts it, and
// downloads nothing.
'use strict'

const { spawn } = require('node:child_process')
const path = require('node:path')

// The systems a release builds, as Node names them (process.platform, process.arch).
const BUILT = ['darwin-arm64', 'darwin-x64', 'linux-arm64', 'linux-x64']

function fail(message) {
  process.stderr.write(`rig: ${message}\n`)
  process.exit(1)
}

const system = `${process.platform}-${process.arch}`
if (process.platform === 'win32') {
  fail('Windows is in beta and not on npm yet: https://github.com/DragonL57/rig/blob/main/docs/install.md#windows')
}
if (!BUILT.includes(system)) {
  fail(`${system} is not supported: macOS and Linux on arm64 or x64 are`)
}

const name = `@dragonl57/rig-${system}`
let executable
try {
  executable = path.join(path.dirname(require.resolve(`${name}/package.json`)), 'bin', 'rig')
} catch {
  fail(
    `${name} is not installed. npm installs it with @dragonl57/rig unless optional ` +
      'dependencies are left out (--omit=optional, --no-optional): install it again without that flag',
  )
}

const child = spawn(executable, process.argv.slice(2), { stdio: 'inherit' })

// The terminal sends Ctrl-C, Ctrl-\ and its hang-up to the whole foreground group, the executable
// too, and rig takes a second signal as "quit now": so these are not passed on again, only kept
// from ending this process before the executable does. SIGTERM is sent to one process (kill
// <pid>, a supervisor), so it is passed on.
const FROM_TERMINAL = ['SIGINT', 'SIGQUIT', 'SIGHUP']
for (const signal of FROM_TERMINAL) process.on(signal, () => {})
process.on('SIGTERM', () => child.kill('SIGTERM'))

child.on('error', (error) => fail(`could not start ${executable}: ${error.message}`))
child.on('exit', (code, signal) => {
  if (signal) {
    // The default action again, so this process ends by the same signal for whoever waits on it.
    for (const each of [...FROM_TERMINAL, 'SIGTERM']) process.removeAllListeners(each)
    process.kill(process.pid, signal)
    return
  }
  process.exit(code ?? 1)
})
