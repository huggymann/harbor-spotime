# Building

| What | Version | Where |
|---|---|---|
| Sailfish OS target | 5.1.0.11 (Qt 5.6.3) | `coderus/sailfishos-platform-sdk:5.1.0.11` |
| Rust | 1.95.0 for our builds; the code and `Cargo.lock` also build with 1.75, which SFOS ships and Chum uses | `rust-toolchain.toml`, `scripts/sdk/Dockerfile`, `core/Cargo.toml` (`rust-version`) |
| rustup-init | 1.29.2, sha256-pinned | `scripts/sdk/Dockerfile` |
| librespot | 0.8.0, no default features + `rustls-tls-webpki-roots`, `pulseaudio-backend` | `core/Cargo.toml` |

## How a build works

`scripts/sdk-build.sh [arch…]`:

1. builds the image `harbor-spotime-sdk:5.1.0.11` once (`scripts/sdk/Dockerfile`: the SDK, Rust
   via rustup, and `pulseaudio-devel` + `libsailfishsecrets-devel` in each target),
2. runs `scripts/build-core.sh <arch>` in the image as your user: cargo cross-compiles
   `core/` to `target/<triple>/release/libspotime_core.a` with Jolla's cross gcc against the
   target sysroot,
3. runs `mb2 build` on a copy of the tree in the image; the spec only runs qmake and links the
   prebuilt core. RPMs come back into `RPMS/`.

Architectures: `aarch64` (default; Xperia 10 III), `armv7hl`, `i486` (emulator).

`CORE=source scripts/sdk-build.sh <arch>` skips step 2: the spec then builds the core itself
from `rpm/vendor.tar.xz` (`scripts/make-vendor.sh`) with Jolla's Rust 1.75 in scratchbox2,
offline, exactly as Chum's OBS does (docs/chum.md). Slower (`-j1`).

## Checks

`scripts/test-core.sh`: `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test` inside the
image.

## Known build quirk: vergen

librespot-core 0.8.0's build script uses `vergen-gitcl` 1.0.x, which depends on `vergen-lib`
0.1.x. `vergen` 9.1.0 moved to `vergen-lib` 9.x, so with both in the tree the build script fails
(E0277, two `vergen_lib` crates). `Cargo.lock` pins `vergen` to **9.0.6** (`cargo update -p
vergen --precise 9.0.6`); builds use `--locked`, so a plain `cargo update` must not undo it.
