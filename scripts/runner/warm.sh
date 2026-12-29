#!/bin/sh
# Warms a runner set's volumes so its jobs start with what they ask for instead of fetching it:
# the Rust toolchains the lab's repositories name (stable with the wasm target; the MSRVs the CI builds on) with clippy and rustfmt, in the set's
# rustup volume. Run as root on the machine, from the set's folder or naming it, after
# `docker compose build`; again whenever a repository moves a pin. It starts one container of the
# set's image with the set's volumes, so a busy runner is not touched.
#
#   warm.sh /opt/rig-ci-runner            # compose.yml
#   warm.sh /opt/docker-runner compose.docker.yml
set -eu

dir=${1:-.}
file=${2:-compose.yml}
cd "$dir"

docker compose -f "$file" run --rm --no-deps --entrypoint sh runner -c '
  set -eu
  rustup update stable --no-self-update
  rustup target add wasm32-unknown-unknown --toolchain stable
  for v in 1.100.0 1.99.1 1.96 1.89; do
    rustup toolchain install "$v" --profile minimal -c clippy,rustfmt --no-self-update
  done
  rustup toolchain list
  echo "node $(node --version), npm $(npm --version), shellcheck $(shellcheck --version | sed -n 2p)"
'
