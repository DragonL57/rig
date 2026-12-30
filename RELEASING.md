# Releasing

A release is a pushed tag `vX.Y.Z`; CI builds and publishes the rest.

## Steps

1. On an up-to-date `main` with green CI, run what CI does not: the line coverage, at least 90%
   (`scripts/check --all --coverage`), and the minimum Rust version
   (`cargo +1.89 check --workspace --all-targets --locked`, the workspace's `rust-version`).
   Then bump the workspace version in `Cargo.toml` (`[workspace.package] version = "X.Y.Z"`) and
   run `cargo check --workspace` so `Cargo.lock` follows.
2. In `CHANGELOG.md`, rename `## Unreleased` to `## X.Y.Z` and start a new, empty
   `## Unreleased` above it. `scripts/release-notes.sh X.Y.Z` prints the section that becomes the
   release notes; it must not be empty.
3. Commit (`Release X.Y.Z`) and push to `main`.
4. Tag and push the tag:

   ```bash
   git tag -a vX.Y.Z -m "rig X.Y.Z"
   git push origin vX.Y.Z
   ```

A version with a suffix (`v1.0.0-rc.1`) is published as a prerelease, which the installers'
"latest" skips.

## What CI does

`.github/workflows/release.yml`, on the tag:

1. **check**: the tag must equal `v` + the workspace version, and `CHANGELOG.md` must have its
   section; otherwise nothing is built.
2. **test**: clippy and the tests on Linux x64, and `scripts/check --only windows` on the same job
   (with `x86_64-pc-windows-msvc` added).
3. **build**, one job per supported platform, each running `scripts/dist.sh` from a clean state (no cache):
   - Linux (`ubuntu-22.04`, for an older glibc): `x86_64-unknown-linux-gnu`;
   - Windows (`windows-latest`): `x86_64-pc-windows-msvc`. The C runtime is in the binary
     (`.cargo/config.toml`).

   Each archive (`rig-cli-<target>.tar.gz`) holds the binary (`rig.exe` for Windows), `README.md` and
   `LICENSE`. The Windows archive is unpacked and must answer an editor's `initialize`. The binary
   is run with `--version` before upload; on Linux it must also run `--version` in a plain
   `ubuntu:22.04` container with no network.
4. **publish**: joins both platforms' `SHA256SUMS`, checks them against the archives, attests
   where each archive was built (`gh attestation verify rig-cli-<target>.tar.gz --repo DragonL57/rig`),
   and runs `gh release create vX.Y.Z` with the archives, `SHA256SUMS`, `install.sh`, `install.ps1`,
   and the CHANGELOG section as the notes.
5. **image**: on `ubuntu-latest`, the image of `scripts/image/Dockerfile` with the release's Linux
   archive, run with `--version` and pushed as `ghcr.io/DragonL57/rig:X.Y.Z` and `latest` (but for
   a prerelease). The package is public, as the repository is (an anonymous `docker pull` works).
6. **major**, for a version without a suffix: the major tag (`v0` for `0.x.y`) moves to the
   released commit, so `uses: DragonL57/rig@v0` follows the releases. It starts no workflow. The
   workflow's token cannot move it onto a commit whose `.github/workflows` differ from `main`'s
   (when `main` gained a workflow change after the tag); the job then fails with the two `git`
   commands that move it by hand.

`scripts/install.sh` and `scripts/install.ps1` read `releases/latest` (or `RIG_VERSION`) and verify
the archive against `SHA256SUMS`, so a release is installable as soon as it is published.
`https://raw.githubusercontent.com/DragonL57/rig/main/scripts/install.sh` and
`https://raw.githubusercontent.com/DragonL57/rig/main/scripts/install.ps1` are the same scripts
(the site copies both at each deploy, `site/prerender.mjs`).
`mise use -g github:DragonL57/rig` picks the archive for the machine by its name, and
`cargo binstall --git https://github.com/DragonL57/rig rig-cli` takes it by
`[package.metadata.binstall]` in `apps/cli/Cargo.toml`: keep the archives' names
`rig-cli-<target>.tar.gz`, with `rig` (`rig.exe`) at their top, or both break. After a release that changes the
archives, their targets or the image, try each once (`mise`, `cargo binstall`, the image) on a
clean machine.

## Runners

No Mac or ARM runner is needed: every release job runs on GitHub-hosted runners
(`ubuntu-22.04` for the Linux build, `ubuntu-latest` for checks, tests and the image, and
`windows-latest` for the Windows build); no self-hosted runner or `MAC_RUNNER` variable is needed.

## The GitHub Marketplace

The action (`action.yml` at the root) is listed by hand: the release CI made is edited on GitHub,
"Publish this Action to the GitHub Marketplace" ticked, with the categories Continuous
integration and Code review (the first time, GitHub asks the publisher to accept the
Marketplace's agreement and to have two-factor authentication). `action.yml`'s `description`
stays under 125 characters, the Marketplace's limit, and its `name` unique there: `rig agent`, as
the owner is named `rig` (the listing is `github.com/marketplace/actions/rig-agent`; workflows
still say `uses: DragonL57/rig@v0`).

## Locally

`scripts/dist.sh` builds the same archives for the host (Linux x64: `x86_64-unknown-linux-gnu`;
Windows x64 under Git Bash: `x86_64-pc-windows-msvc`) into `dist/`, with their `SHA256SUMS`;
`scripts/dist.sh <target>…` builds only those. If a release went wrong, delete the GitHub release
and the tag (`git push --delete origin vX.Y.Z`), fix, and tag again; never reuse a version that
was installable.
