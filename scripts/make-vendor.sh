#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-only
# The crates of Cargo.lock as rpm/vendor.tar.xz (Source1 of the spec): OBS builds without
# network, so Chum's build compiles the Rust core from these (rpm/harbour-spotime.spec).
# Runs cargo vendor in the SDK image; CI sets HOST_CARGO=1 to use the runner's cargo. The archive
# is not committed (.gitignore): CI builds it, the release workflow attaches it to each release,
# and it goes into the OBS package next to _service (docs/chum.md).
set -eu
SFOS=${SFOS_VERSION:-5.1.0.11}
IMAGE=harbor-spotime-sdk:$SFOS
ROOT=$(cd "$(dirname "$0")/.." && pwd)
WORK=$ROOT/target/vendor
rm -rf "$WORK"
mkdir -p "$WORK"
if [ "${HOST_CARGO:-0}" = 1 ]; then
  (cd "$ROOT" && cargo vendor --quiet --locked --versioned-dirs "$WORK/vendor" >/dev/null)
else
  docker run --rm -u "$(id -u):$(id -g)" -v "$ROOT:$ROOT" -w "$ROOT" \
    -e CARGO_HOME="$ROOT/target/cargo-home" -e RUSTUP_TOOLCHAIN=1.95.0 "$IMAGE" \
    cargo vendor --quiet --locked --versioned-dirs "$WORK/vendor" >/dev/null
fi
# Reproducible: fixed order, owner and times.
tar -C "$WORK" --sort=name --owner=0 --group=0 --numeric-owner --mtime=@0 -cf - vendor |
  xz -9 -T0 > "$ROOT/rpm/vendor.tar.xz"
ls -l "$ROOT/rpm/vendor.tar.xz"
