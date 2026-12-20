#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-only
# Rust checks for the core inside the SDK image (the host needs no Rust): fmt, clippy, tests.
set -eu
SFOS=${SFOS_VERSION:-5.1.0.11}
IMAGE=harbor-spotime-sdk:$SFOS
ROOT=$(cd "$(dirname "$0")/.." && pwd)
# Private data: one extended regex per line in .local/private-patterns (local, git-ignored: phone
# IPs, account names, real keys). Only file names are printed, never the match.
if [ -s "$ROOT/.local/private-patterns" ]; then
  found=$(cd "$ROOT" && git grep -l -I -E -f .local/private-patterns -- . || true)
  if [ -n "$found" ]; then
    echo "private data in: $found" >&2
    exit 1
  fi
fi
docker image inspect "$IMAGE" >/dev/null 2>&1 ||
  docker build --build-arg SFOS_VERSION="$SFOS" -t "$IMAGE" "$ROOT/scripts/sdk"
docker run --rm -u "$(id -u):$(id -g)" -v "$ROOT:$ROOT" -w "$ROOT" \
  -e CARGO_HOME="$ROOT/target/cargo-home" -e RUSTUP_TOOLCHAIN=1.95.0 "$IMAGE" sh -euc '
    cargo fmt --check
    cargo clippy --all-targets -- -D warnings
    cargo test'
