#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-only
# Looks inside built RPMs (in the SDK image, which has rpm): the app, its QML, both
# translations and the licence are there, and nothing of Spotify's engine is. Soloist is
# downloaded by the app from Spotify and must never be shipped (CLAUDE.md).
# Usage: scripts/check-package.sh RPMS/harbour-spotime-<version>-1.<arch>.rpm ...
set -eu
[ $# -gt 0 ] || { echo "usage: $0 <rpm>..." >&2; exit 2; }
IMAGE=harbor-spotime-sdk:${SFOS_VERSION:-5.1.0.11}
failed=0
for rpm in "$@"; do
    dir=$(cd "$(dirname "$rpm")" && pwd)
    name=$(basename "$rpm")
    files=$(docker run --rm -v "$dir:/rpms:ro" "$IMAGE" rpm -qlp "/rpms/$name")
    for want in /usr/bin/harbour-spotime \
                /usr/share/harbour-spotime/qml/harbour-spotime.qml \
                /usr/share/harbour-spotime/translations/harbour-spotime.qm \
                /usr/share/harbour-spotime/translations/harbour-spotime-de.qm \
                /usr/share/harbour-spotime/licenses/LICENSE \
                /usr/share/applications/harbour-spotime.desktop; do
        echo "$files" | grep -qx "$want" || { echo "$name: missing $want" >&2; failed=1; }
    done
    if echo "$files" | grep -iE 'soloist|\.tar\.gz$|libspotime_core'; then
        echo "$name: ships files that must not be in the package (above)" >&2
        failed=1
    fi
    [ $failed -eq 0 ] && echo "$name: ok ($(echo "$files" | wc -l) files)"
done
exit $failed
