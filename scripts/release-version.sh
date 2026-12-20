#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-only
# Prints the version to release after checking it: rpm/harbour-spotime.spec and
# harbour-spotime.pro agree, it is MAJOR.MINOR.PATCH and the spec's %changelog starts with it.
#   --tag TAG      also require TAG to be v<version> (the release workflow passes the pushed tag)
#   --notes FILE   write the newest %changelog entry (the release notes) to FILE
set -eu
cd "$(dirname "$0")/.."
tag=
notes=
while [ $# -gt 0 ]; do
    case $1 in
        --tag) tag=$2; shift 2 ;;
        --notes) notes=$2; shift 2 ;;
        *) echo "usage: $0 [--tag TAG] [--notes FILE]" >&2; exit 2 ;;
    esac
done
die() { echo "release-version: $*" >&2; exit 1; }

spec=$(sed -n 's/^Version:[[:space:]]*//p' rpm/harbour-spotime.spec)
pro=$(sed -n 's/^VERSION = //p' harbour-spotime.pro)
echo "$spec" | grep -Eqx '[0-9]+\.[0-9]+\.[0-9]+' || die "spec Version '$spec' is not MAJOR.MINOR.PATCH"
[ "$spec" = "$pro" ] || die "harbour-spotime.pro says $pro, the spec $spec"
first=$(sed -n '/^%changelog/{n;p;q}' rpm/harbour-spotime.spec)
case $first in
    *" - $spec-"*) ;;
    *) die "the newest %changelog entry is not for $spec: $first" ;;
esac
[ -z "$tag" ] || [ "$tag" = "v$spec" ] || die "tag $tag does not match version $spec"
if [ -n "$notes" ]; then
    # The lines of the first entry, without its header.
    awk '/^%changelog/ { on = 1; next } on && /^\*/ { n++; next } on && n == 1 && NF' \
        rpm/harbour-spotime.spec > "$notes"
    [ -s "$notes" ] || die "the %changelog entry for $spec is empty"
fi
echo "$spec"
