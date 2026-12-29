#!/bin/sh
# Run in a project after signing in with `rig` and `/login`.
set -eu
npx --yes acpx@0.22.0 --agent 'rig acp --mode plan' \
  exec 'Read the README and summarize the project in two sentences.'
