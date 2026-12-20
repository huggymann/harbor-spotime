# SPDX-License-Identifier: GPL-3.0-only
# Sailfish OS platform SDK (coderus) + our Rust toolchain (rust-toolchain.toml).
# SFOS ships Rust 1.75; we build with a newer one via rustup (Chum builds will need 1.75, PLAN 7b).
# The SDK userland is 32-bit x86, hence the i686 host toolchain.
ARG SFOS_VERSION=5.1.0.11
# Pinned by digest so every build (local and CI) starts from exactly this image: the digest
# Docker Hub serves for the tag (hub.docker.com → coderus/sailfishos-platform-sdk → tag), checked
# 2026-12-20; an older local pull of the same tag can carry a digest the registry no longer has.
ARG SDK_DIGEST=sha256:31ba115546972af3630f4690acc204a4e09701358ae39be1883ca70e0eadda86
FROM coderus/sailfishos-platform-sdk:${SFOS_VERSION}@${SDK_DIGEST}
ARG SFOS_VERSION

ARG RUST_VERSION=1.95.0
ARG RUSTUP_VERSION=1.29.2
ARG RUSTUP_SHA256=01c158bbee6bf70a57bd2642349b6f70e0be8b98b366fc4bbe38dfe7f82e1acb
ENV RUSTUP_HOME=/opt/rust/rustup CARGO_HOME=/opt/rust/cargo
USER root
RUN zypper --non-interactive in libatomic >/dev/null && mkdir -p /opt/rust && \
    curl -sSfL https://static.rust-lang.org/rustup/archive/${RUSTUP_VERSION}/i686-unknown-linux-gnu/rustup-init -o /tmp/rustup-init && \
    echo "${RUSTUP_SHA256}  /tmp/rustup-init" | sha256sum -c - && \
    chmod +x /tmp/rustup-init && \
    /tmp/rustup-init -y --no-modify-path --profile minimal \
        --default-host i686-unknown-linux-gnu --default-toolchain ${RUST_VERSION} \
        --component clippy,rustfmt \
        --target aarch64-unknown-linux-gnu,armv7-unknown-linux-gnueabihf,i686-unknown-linux-gnu && \
    rm /tmp/rustup-init && chmod -R a+rX /opt/rust
ENV PATH=/opt/rust/cargo/bin:$PATH
USER mersdk
# Target libraries the Rust core links against: PulseAudio (librespot's audio sink) and, from
# Stage 1 on, Sailfish Secrets (tokens). Retried: Jolla's repo server sometimes drops connections.
RUN for t in aarch64 armv7hl i486; do \
      n=1; \
      until sb2 -t SailfishOS-${SFOS_VERSION}-$t -m sdk-install -R zypper --non-interactive in \
          pulseaudio-devel libsailfishsecrets-devel >/dev/null; do \
        [ $n -lt 5 ] || exit 1; n=$((n + 1)); sleep 15; \
      done; \
    done
