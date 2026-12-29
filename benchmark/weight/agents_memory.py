#!/usr/bin/env python3
"""What each more agent costs rig in memory, with no model and no key.

A stand-in model on 127.0.0.1 speaks OpenAI's chat completions. It tells `rig exec` to start N
agents (`agents` `spawn`), each of which runs `sleep`; while all N are sleeping, the resident
memory of the rig process is read every 100 ms, and its peak kept. N = 0 is the same task with
no agent. What an agent adds is the difference, divided by N. The `sleep` commands themselves
(and the sandbox around each) are not counted: they are the work, not the agent.

    python3 benchmark/weight/agents_memory.py --rig target/release/rig --agents 0 1 3 6
"""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

MAIN, AGENT = "MAIN-TASK", "AGENT-TASK"
SLEEP_S = 12


class Model:
    """The stand-in model's script, and what it has seen."""

    def __init__(self, agents: int):
        self.agents = agents
        self.sleeping = 0
        self.lock = threading.Lock()

    def reply(self, body: dict) -> dict:
        """The next assistant message: a text, or tool calls."""
        if "tools" not in body:
            return {"content": "Title"}
        messages = body["messages"]
        last = messages[-1]
        text = json.dumps(last.get("content"))
        if last["role"] == "user" and AGENT in text:
            return self.sleep()
        if last["role"] == "user" and MAIN in text and not any(m["role"] == "assistant" for m in messages):
            if self.agents == 0:
                return self.sleep()
            return {"tool_calls": [call("agents", {"action": "spawn", "name": f"a{i}", "context": "fresh",
                                                    "task": f"{AGENT}: run the sleep you are told to."})
                                   for i in range(self.agents)]}
        previous = next((m for m in reversed(messages) if m["role"] == "assistant"), {})
        names = [c["function"]["name"] for c in previous.get("tool_calls") or []]
        # What the calls gave comes last, or after it rig's question how many pieces the work is.
        if names and all(n == "agents" for n in names):
            return self.sleep()
        return {"content": "done"}

    def sleep(self) -> dict:
        with self.lock:
            self.sleeping += 1
        return {"tool_calls": [call("bash", {"command": f"sleep {SLEEP_S}"})]}


def call(name: str, arguments: dict) -> dict:
    call.n = getattr(call, "n", 0) + 1
    return {"id": f"call_{call.n}", "type": "function", "function": {"name": name, "arguments": json.dumps(arguments)}}


def serve(model: Model) -> ThreadingHTTPServer:
    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *_):
            pass

        def do_GET(self):
            self.send(200, {"data": [{"id": "stand-in", "object": "model"}]})

        def do_POST(self):
            body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
            message = model.reply(body)
            if not body.get("stream"):
                self.send(200, {"choices": [{"index": 0, "message": {"role": "assistant", **message},
                                             "finish_reason": "tool_calls" if "tool_calls" in message else "stop"}],
                                "usage": {"prompt_tokens": 1, "completion_tokens": 1}})
                return
            delta = {"role": "assistant", **message}
            if "tool_calls" in delta:
                delta["tool_calls"] = [{"index": i, **c} for i, c in enumerate(delta["tool_calls"])]
            finish = "tool_calls" if "tool_calls" in message else "stop"
            chunks = [{"choices": [{"index": 0, "delta": delta}]},
                      {"choices": [{"index": 0, "delta": {}, "finish_reason": finish}]},
                      {"choices": [], "usage": {"prompt_tokens": 1, "completion_tokens": 1}}]
            self.send_response(200)
            self.send_header("Content-Type", "text/event-stream")
            self.end_headers()
            for chunk in chunks:
                self.wfile.write(f"data: {json.dumps(chunk)}\n\n".encode())
            self.wfile.write(b"data: [DONE]\n\n")

        def send(self, status: int, payload: dict):
            data = json.dumps(payload).encode()
            self.send_response(status)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)

    server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server


def rss_mb(pid: int) -> float | None:
    out = subprocess.run(["ps", "-o", "rss=", "-p", str(pid)], capture_output=True, text=True).stdout.strip()
    return int(out) / 1024 if out else None


def run(rig: str, agents: int) -> dict:
    model = Model(agents)
    server = serve(model)
    with tempfile.TemporaryDirectory() as home:
        config = os.path.join(home, "config")
        os.makedirs(os.path.join(config, "rig"))
        url = f"http://127.0.0.1:{server.server_port}/v1"
        with open(os.path.join(config, "rig", "settings.json"), "w") as out:
            json.dump({"hosts": [{"name": "stand-in", "url": url, "models": ["stand-in"], "context": 200000}]}, out)
        work = os.path.join(home, "work")
        os.makedirs(work)
        env = dict(os.environ, XDG_CONFIG_HOME=config, RIG_SESSIONS=os.path.join(home, "sessions"),
                   RIG_MODELS_REFRESH="0", RIG_LOCAL="0")
        proc = subprocess.Popen([rig, "exec", "-y", "--provider", "stand-in", "-m", "stand-in",
                                 "-C", work, f"{MAIN}: start the agents."],
                                env=env, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
        peak, start = 0.0, time.time()
        while proc.poll() is None and time.time() - start < SLEEP_S * 3:
            if model.sleeping >= agents + 1:
                peak = max(peak, rss_mb(proc.pid) or 0)
            time.sleep(0.1)
        proc.kill()
        error = proc.stderr.read().strip().splitlines()[-3:] if proc.stderr else []
    server.shutdown()
    # A run where not every agent started (rig keeps 6 open at most) measures nothing.
    started = model.sleeping >= agents + 1
    return {"agents": agents, "peak_mb": round(peak, 1) if started else None, "sleeping": model.sleeping,
            "stderr": error}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--rig", default="rig")
    parser.add_argument("--agents", type=int, nargs="+", default=[0, 1, 3, 6])
    args = parser.parse_args()
    rows = [run(args.rig, n) for n in args.agents]
    base = next((r["peak_mb"] for r in rows if r["agents"] == 0), None)
    for r in rows:
        each = (r["peak_mb"] - base) / r["agents"] if base and r["peak_mb"] and r["agents"] else None
        r["per_agent_mb"] = round(each, 2) if each is not None else None
        print(json.dumps(r), file=sys.stderr)
    print("| Agents working | rig's memory | Each agent |")
    print("| --: | --: | --: |")
    for r in rows:
        memory = f"{r['peak_mb']} MB" if r["peak_mb"] is not None else "not all started"
        each = f"{r['per_agent_mb']} MB" if r["per_agent_mb"] is not None else "–"
        print(f"| {r['agents']} | {memory} | {each} |")
    return 0


if __name__ == "__main__":
    sys.exit(main())
