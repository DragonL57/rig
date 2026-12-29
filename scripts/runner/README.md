# The CI runners

`.github/workflows/ci.yml` runs its `check`, `size` and `site` jobs on the project's own runners
(the labels `self-hosted` and `rig`), each a container that takes one job and is replaced: the
compiler's cache (sccache), the cargo registry and rustup's toolchains stay between jobs, nothing
else does. A pull request from a fork runs on GitHub's runners instead, and only once a
maintainer approves it (the repository's Actions settings: "Require approval for all external
contributors"). The site's deployment and the release's Linux x64 steps run here too; the release's
builds stay on GitHub's machines, where the targets are: macOS, ARM, and Ubuntu 22.04 for an older
glibc, and the container images until these runners have Docker.

- `Dockerfile`: the image (Ubuntu 24.04, stable Rust, sccache, gh, Node 24 with npm, shellcheck, the
  Actions runner).
- `entrypoint.sh`: registers an ephemeral runner and takes one job; the access token never
  reaches the job.
- `compose.yml`: one runner, its volumes and limits.
- `rig-ci-runner@.service`: systemd runs runner N in a fresh container, again after each job.
- `compose.docker.yml`, `docker-runner@.service`: the set whose runners reach a Docker daemon
  (below, "The Docker set").
- `warm.sh`: fills a set's rustup volume with the toolchains the lab's repositories pin (stable
  with the wasm target, the MSRVs), so no job downloads one.

## Setting a machine up

On a Linux machine with Docker, as root:

```bash
install -d -m 0700 /opt/rig-ci-runner
cp Dockerfile entrypoint.sh compose.yml /opt/rig-ci-runner/
cp rig-ci-runner@.service /etc/systemd/system/
# One fine-grained token for every runner set on the machine: resource owner DragonL57,
# organisation permission "Self-hosted runners: read and write", nothing else. It stays here.
install -d -m 0700 /opt/DragonL57-runner
install -m 0600 /dev/null /opt/DragonL57-runner/.env
echo 'ACCESS_TOKEN=github_pat_...' > /opt/DragonL57-runner/.env
cd /opt/rig-ci-runner && docker compose build
systemctl daemon-reload && systemctl enable --now rig-ci-runner@1 rig-ci-runner@2
```

`gh api orgs/DragonL57/actions/runners` then lists `rig-ci-1` and `rig-ci-2`, online. After
a change here, copy the files again and `docker compose build`: each job starts a fresh container
from the image's tag, so the next job of every runner takes the new image with no restart (a
restart stops a busy runner's job). Then `warm.sh /opt/rig-ci-runner`, and again whenever a
repository moves a Rust pin or a new stable Rust comes out: the rustup volume hides the image's own
toolchains once it exists, and two jobs that start together would both update it, one of them
failing with `could not rename 'component' file` (2026-12-25; run again, it passes).

## Registered in the organisation

The runners register in the `DragonL57` organisation, not in one repository, and a job reaches a
runner by its label: `rig` here.
Those sets live beside this one on the same machine (`/opt/rig-runner`, `/opt/rig-code-runner`,
each with its own image); they read the same token and mount this `entrypoint.sh` from
`/opt/DragonL57-runner`. The organisation's runner group allows public repositories; a pull
request from a fork still runs on GitHub's runners, as the workflows choose.

A runner registered in one repository stops when that repository moves or is renamed: GitHub
redirects the old address for everything except registering a runner, which answers 404.

## The Docker set

Five more runners, `ovh-ci-1` to `ovh-ci-5`, labelled `self-hosted, linux, x64, docker`, run on
the lab's second server (8 cores, 22 GB) beside its Docker daemon; each runner may take up to 6
cores and 10 GB (a cap of 3 cores made a test suite four times slower than on GitHub, and clippy
on a large crate was killed at 4 and 5 GB). A runner reaches that Docker through its socket, so a job can build an image or start a
compose stack; each works under `/work/<host>-N`, the same path for the daemon and the job, so
`docker run -v "$PWD":…` names the same files; each has a tool cache of its own. A workflow that
needs Docker asks for the `docker` label; any other Linux job may land here too.

On that machine, with Docker, Compose, Buildx and `qemu-user-binfmt` (arm64 images) installed, as
root: the files of this folder in `/opt/docker-runner`, the shared token in
`/opt/DragonL57-runner/.env`, and `/opt/docker-runner/.env` with `RUNNER_PREFIX=ovh-ci` and
`DOCKER_GID=` the machine's docker group (`getent group docker`). Then:

```bash
cd /opt/docker-runner && set -a && . ./.env && set +a
docker compose -f compose.docker.yml build
cp docker-runner@.service /etc/systemd/system/ && systemctl daemon-reload
systemctl enable --now docker-runner@{1..5}
```

Then `./warm.sh /opt/docker-runner compose.docker.yml` fills the toolchains (above).


## macOS jobs

macOS jobs run on GitHub's macOS runners, but a release's, which go to a virtual Mac on the lab's own
machine while the repository's variable `MAC_RUNNER` names it (RELEASING.md, "The Macs"): on
2026-12-25 GitHub had none to give for half an hour. GitHub's Mac is the slowest runner the lab uses,
so a workflow gives it only what differs on macOS and leaves the rest to the Linux runners above.
