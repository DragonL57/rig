#!/bin/sh
# The command the suite runs for a scenario (`exec sh client.sh CLIENT`, the suite adding the
# server's URL last): rig's conformance client, and how it ended written to
# $RIG_MCP_EXITS/<scenario>, where scripts/checks/mcp.sh reads it: its exit status, `timeout`
# when it outlived $RIG_MCP_TIMEOUT seconds (25 by default, under the suite's own 30), or
# `stopped` when the suite stopped it first. The suite, running a whole requirement set, never
# reads a client's status (and takes one a signal ended for 0), so a client that failed before
# any check counts there as passing; this file is how the check knows.
set -u
client=$1
shift
out=${RIG_MCP_EXITS:?}/${MCP_CONFORMANCE_SCENARIO:?}
fired=$out.fired
pid=
ended=
# The suite stops a client past its own time by stopping this script: stop the client with it.
# Set the trap before any child process (including mkdir) starts, so a stop cannot catch the
# script before it is armed and leave nothing recorded.
trap 'ended=stopped; [ -z "$pid" ] || kill -TERM "$pid" 2>/dev/null' TERM INT HUP
mkdir -p "${out%/*}"
if [ -n "$ended" ]; then
  printf '%s\n' "$ended" >"$out"
  exit 143
fi
"$client" "$@" &
pid=$!
# A stop that came before the client's id was known reached nothing: pass it on now.
[ -z "$ended" ] || kill -TERM "$pid" 2>/dev/null
# Past its time the client is asked to stop, then killed. The watchdog holds none of the
# client's output (the suite waits for every holder of it to close before it judges), and looks
# each second, so it ends within one of the client.
(
  waited=0
  while [ "$waited" -lt "${RIG_MCP_TIMEOUT:-25}" ]; do
    kill -0 "$pid" 2>/dev/null || exit 0
    sleep 1
    waited=$((waited + 1))
  done
  : >"$fired"
  kill -TERM "$pid" 2>/dev/null
  sleep 2
  kill -KILL "$pid" 2>/dev/null
) </dev/null >/dev/null 2>&1 &
watchdog=$!
status=0
wait "$pid" || status=$?
# A trapped signal ends the first wait early: wait again for the client's own end.
if kill -0 "$pid" 2>/dev/null; then
  wait "$pid" || status=$?
fi
kill "$watchdog" 2>/dev/null
if [ -e "$fired" ]; then
  ended='timeout'
  rm -f "$fired"
fi
printf '%s\n' "${ended:-$status}" >"$out"
exit "$status"
