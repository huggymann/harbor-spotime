#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-only
# Copy the newest aarch64 RPM to the phone and install it (Developer Mode + SSH enabled).
# Usage: scripts/deploy.sh <phone-ip> [user]     (default user: defaultuser)
# devel-su asks for the developer-mode password on the phone side.
set -eu
HOST=${1:?usage: $0 <phone-ip> [user]}
USER_NAME=${2:-defaultuser}
ROOT=$(cd "$(dirname "$0")/.." && pwd)
RPM=$(ls -t "$ROOT"/RPMS/harbour-spotime-[0-9]*.aarch64.rpm | head -n1)
echo "Installing ${RPM##*/} on $HOST"
scp "$RPM" "$USER_NAME@$HOST:/tmp/"
ssh -t "$USER_NAME@$HOST" "devel-su pkcon -y install-local /tmp/${RPM##*/}"
