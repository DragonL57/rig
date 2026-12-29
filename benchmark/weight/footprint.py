#!/usr/bin/env python3
"""How heavy a coding agent is before it does any work: start, memory, size.

Each agent is started in a pseudo-terminal the way a person starts it, with no prompt, and
measured four ways:

- first text: milliseconds until the screen shows something besides blanks;
- ready: milliseconds until a probe typed at that moment (and again every 250 ms, for an agent
  that drops what is typed before it is ready) is drawn back on the screen, which is when a
  person can type and see it; the terminal's own echo is off, so only the agent draws it;
- memory: the resident memory of every process the start left running, three seconds after
  ready: the process itself, its children, and any process it detached (a server, a helper)
  whose executable is the agent's own;
- size: the agent's files on disk (a binary, or its npm or Python package with what it depends on;
  Node.js and Python themselves not counted).

No model is called and nothing is typed but the probe. Run it in a directory each agent already
trusts, or a folder-trust question will hold the probe back (the run then reports no ready time).

    uv run --with pyte benchmark/weight/footprint.py --runs 10 --json /tmp/footprint.json
"""

from __future__ import annotations

import argparse
import fcntl
import json
import os
import pty
import re
import select
import shutil
import signal
import statistics
import struct
import subprocess
import sys
import termios
import time

import pyte

PROBE = "zq7wv"
COLS, ROWS = 100, 30
SETTLE_S = 3.0
RETYPE_S = 0.25

# Sequences pyte does not know and would print as text: DCS and APC strings (a capability
# query, a graphics probe) and the keyboard protocol's `CSI > 1 u`, `CSI ? u`, `CSI < u`.
UNKNOWN = re.compile(rb"\x1b[P_^][^\x1b]*\x1b\\|\x1b\[[<=>?][0-9;]*u")
WORD = re.compile(r"[A-Za-z0-9]{3}")

# What a terminal answers to the questions a program asks it at start: the cursor's place,
# the terminal's kind, its colours, its size in pixels. An agent that waits for an answer
# would otherwise wait for its own timeout.
REPLIES = [
    (b"\x1b[6n", b"\x1b[1;1R"),
    (b"\x1b[c", b"\x1b[?62;22c"),
    (b"\x1b[>c", b"\x1b[>1;10;0c"),
    (b"\x1b]10;?\x07", b"\x1b]10;rgb:eeee/eeee/eeee\x07"),
    (b"\x1b]11;?\x07", b"\x1b]11;rgb:0000/0000/0000\x07"),
    (b"\x1b]10;?\x1b\\", b"\x1b]10;rgb:eeee/eeee/eeee\x1b\\"),
    (b"\x1b]11;?\x1b\\", b"\x1b]11;rgb:0000/0000/0000\x1b\\"),
    (b"\x1b[14t", b"\x1b[4;720;1000t"),
    (b"\x1b[16t", b"\x1b[6;24;10t"),
    (b"\x1b[18t", b"\x1b[8;30;100t"),
    (b"\x1b[?u", b"\x1b[?0u"),
]

AGENTS = ["rig", "claude", "codex", "opencode", "pi", "gemini", "copilot", "freehand"]


class Screen(pyte.Screen):
    """pyte's screen, ignoring the private sequences some agents send: the private SGR
    (`CSI > … m`, key reporting) and the private status report (`CSI ? … n`)."""

    def select_graphic_rendition(self, *attrs, private=False):
        if not private:
            super().select_graphic_rendition(*attrs)

    def report_device_status(self, mode, private=False):
        if not private:
            super().report_device_status(mode)


def processes() -> dict[int, tuple[int, int, str]]:
    """Every process: pid -> (parent pid, resident KiB, command)."""
    out = subprocess.run(["ps", "-axo", "pid=,ppid=,rss=,command="], capture_output=True, text=True)
    table = {}
    for line in out.stdout.splitlines():
        parts = line.split(None, 3)
        if len(parts) == 4:
            table[int(parts[0])] = (int(parts[1]), int(parts[2]), parts[3])
    return table


def left_running(root: int, before: set[int], marks: list[str]) -> dict[int, tuple[int, int, str]]:
    """The processes the start left: the root's tree, and new ones of the agent's that detached
    from it. A detached one has no parent left (init's, 1): the same agent started meanwhile by
    someone else (another session, a script) has its own, and is neither counted nor stopped."""
    table = processes()
    mine = {root} if root in table else set()
    for pid, (ppid, _, command) in table.items():
        if pid not in before and ppid == 1 and any(mark in command for mark in marks):
            mine.add(pid)
    grew = True
    while grew:
        grew = False
        for pid, (ppid, _, _) in table.items():
            if ppid in mine and pid not in mine:
                mine.add(pid)
                grew = True
    return {pid: table[pid] for pid in mine}


def stop(pids: list[int]) -> None:
    for sig in (signal.SIGTERM, signal.SIGKILL):
        for pid in pids:
            try:
                os.kill(pid, sig)
            except (ProcessLookupError, PermissionError):
                pass
        time.sleep(0.3)


def answer(fd: int, pending: bytes) -> bytes:
    """Answer each question the screen asked so far; keep a tail that may hold half of one."""
    for ask, reply in REPLIES:
        while ask in pending:
            os.write(fd, reply)
            pending = pending.replace(ask, b"", 1)
    return pending[-64:]


def read(fd: int, wait: float) -> bytes:
    if not select.select([fd], [], [], wait)[0]:
        return b""
    try:
        return os.read(fd, 1 << 16)
    except (BlockingIOError, OSError):
        return b""


def run_once(argv: list[str], marks: list[str], timeout: float) -> dict:
    before = set(processes())
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", ROWS, COLS, 0, 0))
    attrs = termios.tcgetattr(slave)
    attrs[3] &= ~termios.ECHO
    termios.tcsetattr(slave, termios.TCSANOW, attrs)
    os.set_blocking(master, False)
    env = dict(os.environ, TERM="xterm-256color", COLORTERM="truecolor")
    proc = subprocess.Popen(argv, stdin=slave, stdout=slave, stderr=slave, env=env, start_new_session=True)
    os.close(slave)
    screen = Screen(COLS, ROWS)
    stream = pyte.ByteStream(screen)
    start = time.perf_counter()
    pending = b""
    typed = 0.0
    result: dict = {"first_text_ms": None, "ready_ms": None}
    try:
        while time.perf_counter() - start < timeout and result["ready_ms"] is None:
            chunk = read(master, 0.01)
            pending = answer(master, pending + chunk)
            stream.feed(UNKNOWN.sub(b"", chunk))
            lines = [line.strip() for line in screen.display if WORD.search(line)]
            now = time.perf_counter()
            if result["first_text_ms"] is None and lines:
                result["first_text_ms"] = (now - start) * 1000
                result["first_screen"] = lines[0][:80]
            if any(PROBE in line for line in lines):
                result["ready_ms"] = (now - start) * 1000
            elif result["first_text_ms"] is not None and now - typed >= RETYPE_S:
                os.write(master, PROBE.encode())
                typed = now
        if result["ready_ms"] is None:
            result["last_screen"] = [line.rstrip() for line in screen.display if line.strip()]
        if result["ready_ms"] is not None:
            settle = time.perf_counter() + SETTLE_S
            while time.perf_counter() < settle:
                pending = answer(master, pending + read(master, 0.05))
            running = left_running(proc.pid, before, marks)
            result["memory_mb"] = round(sum(rss for _, rss, _ in running.values()) / 1024, 1)
            result["processes"] = len(running)
    finally:
        stop(list(left_running(proc.pid, before, marks)))
        os.close(master)
        proc.wait(timeout=5)
    return result


def on_disk(executable: str) -> tuple[float, str]:
    """MB of the agent's own files: its npm package or its uv tool when it is one, else its binary."""
    real = os.path.realpath(executable)
    parts = real.split(os.sep)
    if parts[-5:-3] == ["uv", "tools"]:
        # What Python compiled when it first ran was not installed.
        files = (os.path.join(d, f) for d, _, names in os.walk(os.sep.join(parts[:-2]))
                 if "__pycache__" not in d for f in names)
        return round(sum(os.path.getsize(f) for f in files if not os.path.islink(f)) / 1e6, 1), "Python package"
    if "node_modules" in parts:
        i = parts.index("node_modules") + 1
        root = os.sep.join(parts[: i + (2 if parts[i].startswith("@") else 1)])
        files = (os.path.join(d, f) for d, _, names in os.walk(root) for f in names)
        return round(sum(os.path.getsize(f) for f in files if not os.path.islink(f)) / 1e6, 1), "npm package"
    return round(os.path.getsize(real) / 1e6, 1), "binary"


def median(values: list) -> float | None:
    values = [v for v in values if v is not None]
    return round(statistics.median(values), 1) if values else None


def measure(name: str, argv: list[str], runs: int, timeout: float) -> dict | None:
    executable = shutil.which(argv[0])
    if executable is None:
        print(f"{name}: not found, skipped", file=sys.stderr)
        return None
    argv = [executable, *argv[1:]]
    marks = sorted({executable, os.path.realpath(executable)})
    version = subprocess.run([executable, "--version"], capture_output=True, text=True, timeout=60).stdout.strip()
    each = [run_once(argv, marks, timeout) for _ in range(runs)]
    size, kind = on_disk(executable)
    row = {
        "agent": name,
        "version": version.splitlines()[0] if version else "",
        "ready_ms": median([r["ready_ms"] for r in each]),
        "ready_runs": sum(r["ready_ms"] is not None for r in each),
        "first_text_ms": median([r["first_text_ms"] for r in each]),
        "memory_mb": median([r.get("memory_mb") for r in each]),
        "processes": max((r.get("processes", 0) for r in each), default=0),
        "size_mb": size,
        "size_of": kind,
        "first_screen": each[0].get("first_screen"),
        "runs": each,
    }
    print(f"{name}: ready {row['ready_ms']} ms ({row['ready_runs']}/{runs}), first text {row['first_text_ms']} ms, "
          f"{row['memory_mb']} MB in {row['processes']} processes, {size} MB {kind}", file=sys.stderr)
    return row


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--runs", type=int, default=10)
    parser.add_argument("--timeout", type=float, default=15.0)
    parser.add_argument("--agent", action="append", help="a name on the PATH, or name=command; repeatable")
    parser.add_argument("--json", help="write every run here")
    args = parser.parse_args()
    rows = []
    for spec in args.agent or AGENTS:
        name, _, command = spec.partition("=")
        row = measure(name, command.split() if command else [name], args.runs, args.timeout)
        if row:
            rows.append(row)
    if args.json:
        with open(args.json, "w") as out:
            json.dump({"platform": sys.platform, "machine": os.uname().machine, "agents": rows}, out, indent=1)
    print("| Agent | Ready to type | Memory at rest | Processes | On disk |")
    print("| :-- | --: | --: | --: | --: |")
    for r in rows:
        print(f"| {r['agent']} {r['version']} | {r['ready_ms']} ms | {r['memory_mb']} MB | {r['processes']} "
              f"| {r['size_mb']} MB {r['size_of']} |")
    return 0


if __name__ == "__main__":
    sys.exit(main())
