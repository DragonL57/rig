# CI's Linux runner, as near as a container gets (scripts/ci-docker): Ubuntu 24.04, which is
# ubuntu-latest; the jobs run as `runner`, a user with passwordless sudo, as GitHub's do (root
# could never drop its privileges, which the action's tests check for real); stable Rust with the
# jobs' components; Node 24 for the site job; CI's cargo settings.
FROM ubuntu:24.04

ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update -q \
  && apt-get install -y -q --no-install-recommends \
    build-essential ca-certificates curl git jq libssl-dev perl pkg-config python3 sudo xz-utils \
  && rm -rf /var/lib/apt/lists/*

# The release's own checksum, from nodejs.org/dist/v24.24.0/SHASUMS256.txt.
ARG NODE=24.24.0
RUN case "$(uname -m)" in \
      x86_64) arch=x64 sum=e18f625c59096773a08eabc889e41a9b44a265478ca3ad36441b66f8216dde17 ;; \
      aarch64) arch=arm64 sum=1d72b6c0f94bed300f455af7a57c373b1b899cf6768c51176b336a200db5de31 ;; \
    esac \
  && curl -fsSL -o /tmp/node.tar.xz "https://nodejs.org/dist/v$NODE/node-v$NODE-linux-$arch.tar.xz" \
  && echo "$sum  /tmp/node.tar.xz" | sha256sum -c - \
  && tar -xJf /tmp/node.tar.xz -C /usr/local --strip-components=1 \
  && rm /tmp/node.tar.xz

# Ubuntu's image has a user at uid 1000 (`ubuntu`): it goes, so `runner` is 1000, as on GitHub.
RUN userdel -r ubuntu 2>/dev/null; useradd -m -u 1000 -s /bin/bash runner \
  && echo 'runner ALL=(ALL) NOPASSWD:ALL' >/etc/sudoers.d/runner && chmod 0440 /etc/sudoers.d/runner \
  && mkdir -p /rig/target /home/runner/.cargo/registry /home/runner/.cache/rig/tools /home/runner/.npm \
  && chown -R runner:runner /rig /home/runner
USER runner
RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
  | sh -s -- -y --profile minimal --default-toolchain stable --component clippy,rustfmt
ENV PATH=/home/runner/.cargo/bin:$PATH \
  CARGO_TERM_COLOR=always \
  CARGO_PROFILE_DEV_DEBUG=0 \
  CARGO_INCREMENTAL=0
RUN git config --global --add safe.directory '*'
WORKDIR /rig
