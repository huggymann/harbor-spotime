#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-only
# Cross-build the Rust core as a static library for one Sailfish architecture.
# Runs inside the SDK image (Jolla's cross gcc in /opt/cross, target sysroots in /srv/mer/targets).
# Normally called by scripts/sdk-build.sh.
#
# Usage: scripts/build-core.sh <aarch64|armv7hl|i486>
set -eu
ARCH=${1:?usage: $0 <aarch64|armv7hl|i486>}
SFOS=${SFOS_VERSION:-5.1.0.11}
ROOT=$(cd "$(dirname "$0")/.." && pwd)
SYSROOT=/srv/mer/targets/SailfishOS-$SFOS-$ARCH

case "$ARCH" in
  aarch64) TRIPLE=aarch64-unknown-linux-gnu;     GCC=aarch64-meego-linux-gnu-gcc;    LIBDIR=usr/lib64 ;;
  armv7hl) TRIPLE=armv7-unknown-linux-gnueabihf; GCC=armv7hl-meego-linux-gnueabi-gcc; LIBDIR=usr/lib ;;
  i486)    TRIPLE=i686-unknown-linux-gnu;        GCC=i486-meego-linux-gnu-gcc;       LIBDIR=usr/lib ;;
  *) echo "unknown arch $ARCH" >&2; exit 1 ;;
esac

# A gcc wrapper pointed at the target sysroot and Jolla's binutils. Recent rustc asks gcc for its
# bundled rust-lld (-fuse-ld=lld, -B.../gcc-ld); drop that so the SFOS binutils link.
WRAP="$ROOT/target/cross-$ARCH-cc"
LDDIR="$ROOT/target/cross-$ARCH-bin"
mkdir -p "$LDDIR"
for tool in as ld; do ln -sf "/opt/cross/bin/${GCC%gcc}$tool" "$LDDIR/$tool"; done
cat > "$WRAP" <<WRAPPER
#!/bin/sh
for a in "\$@"; do
  shift
  case "\$a" in -fuse-ld=lld|-B*/gcc-ld) ;; *) set -- "\$@" "\$a" ;; esac
done
exec /opt/cross/bin/$GCC -B$LDDIR/ --sysroot=$SYSROOT "\$@"
WRAPPER
chmod +x "$WRAP"

TRIPLE_ENV=$(echo "$TRIPLE" | tr 'a-z-' 'A-Z_')
TRIPLE_US=$(echo "$TRIPLE" | tr '-' '_')
export "CARGO_TARGET_${TRIPLE_ENV}_LINKER=$WRAP"
export "CC_$TRIPLE_US=$WRAP"
export "AR_$TRIPLE_US=/opt/cross/bin/${GCC%gcc}ar"
export "CFLAGS_$TRIPLE_US=-fstack-protector-strong -D_FORTIFY_SOURCE=2"
# pkg-config (libpulse-sys) looks into the target sysroot, not the SDK's own.
export PKG_CONFIG_ALLOW_CROSS=1 PKG_CONFIG_SYSROOT_DIR="$SYSROOT"
export PKG_CONFIG_LIBDIR="$SYSROOT/$LIBDIR/pkgconfig:$SYSROOT/usr/share/pkgconfig"
export RUSTUP_TOOLCHAIN="${RUSTUP_TOOLCHAIN:-1.95.0}"
export CARGO_HOME="${CARGO_HOME_OVERRIDE:-$ROOT/target/cargo-home}"

cd "$ROOT"
LOCKED=--locked; [ -f Cargo.lock ] || LOCKED=
cargo build $LOCKED --release --target "$TRIPLE" -p spotime-core
echo "$ROOT/target/$TRIPLE/release/libspotime_core.a"
