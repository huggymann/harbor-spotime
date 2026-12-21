#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-only
# Build installable RPMs with Docker only (no Sailfish SDK installer):
#   1. builds the SDK+Rust image (scripts/sdk/Dockerfile) if missing,
#   2. cross-builds the Rust core per arch (scripts/build-core.sh, as the host user),
#   3. packages with mb2 inside the SDK on a private copy of the tree.
# RPMs land in ./RPMS.
#
# Usage: scripts/sdk-build.sh [aarch64|armv7hl|i486 ...]   (default: aarch64, the Xperia 10 III)
#   CORE=source  build the Rust core inside the spec from rpm/vendor.tar.xz with Jolla's Rust in
#                scratchbox2, as Chum's OBS does (slow), instead of prebuilding it here
set -eu
SFOS=${SFOS_VERSION:-5.1.0.11}
IMAGE=harbor-spotime-sdk:$SFOS
ROOT=$(cd "$(dirname "$0")/.." && pwd)
ARCHES=${*:-aarch64}
OUT=$ROOT/RPMS

docker image inspect "$IMAGE" >/dev/null 2>&1 ||
  docker build --build-arg SFOS_VERSION="$SFOS" -t "$IMAGE" "$ROOT/scripts/sdk"

CORE=${CORE:-prebuilt}
# The spec names the vendored crates as Source1, so rpmbuild wants the file in both modes.
[ -f "$ROOT/rpm/vendor.tar.xz" ] || "$ROOT/scripts/make-vendor.sh"

mkdir -p "$OUT"
for ARCH in $ARCHES; do
  [ "$CORE" = source ] || docker run --rm -u "$(id -u):$(id -g)" -e SFOS_VERSION="$SFOS" \
    -v "$ROOT:$ROOT" -w "$ROOT" "$IMAGE" scripts/build-core.sh "$ARCH"

  # As the SDK user (its sb2 targets belong to it); RPMs come back as a tar on stdout so nothing
  # in the source tree is written with the container's uid.
  docker run --rm -i -e ARCH="$ARCH" -e SFOS="$SFOS" -e CORE="$CORE" -v "$ROOT:/src:ro" "$IMAGE" sh -euc '
      B=$HOME/build
      mkdir -p $B
      (cd /src && tar cf - --exclude=./target --exclude=./RPMS --exclude=./.git .) | tar xf - -C $B
      [ "$CORE" = source ] || for a in /src/target/*/release/libspotime_core.a; do
        d=$B/target/${a#/src/target/}; mkdir -p ${d%/*}; cp $a $d
      done
      cd $B && mb2 -t SailfishOS-$SFOS-$ARCH build >&2
      tar cf - -C $B/RPMS .' | tar xf - -C "$OUT"
done
ls -1 "$OUT"/*.rpm
