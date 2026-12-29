# The image of a release, ghcr.io/DragonL57/rig:<version> (.github/workflows/release.yml): rig from
# the release's own archive, on Debian (OpenSSL 3 and a glibc as new as the build's), with what
# CI jobs reach for beside it: git, ssh, jq, curl and the certificates. One image per architecture,
# each built on its own runner, joined under one tag. For GitLab and any CI that runs a job in an
# image, so a job installs nothing:
#   image: ghcr.io/DragonL57/rig:<version>
# The build context holds `rig`, unpacked from rig-cli-<target>.tar.gz.
FROM debian:trixie-slim

RUN apt-get update -q \
  && apt-get install -y -q --no-install-recommends ca-certificates curl git jq libssl3t64 openssh-client \
  && rm -rf /var/lib/apt/lists/*

COPY rig /usr/local/bin/rig
RUN rig --version

# A job's own command runs as it is; rig is on the PATH.
CMD ["rig", "--help"]
