# Publishing on SailfishOS:Chum

Chum builds every package from source on the Sailfish OBS (build.sailfishos.org), offline,
for aarch64, armv7hl and i486. Our spec does this from `vendor.tar.xz` (all Rust crates of
`Cargo.lock`) with Jolla's Rust 1.75. CI checks that path on every push (Rust 1.75 against the
vendored crates); `CORE=source scripts/sdk-build.sh <arch>` runs the very spec path locally in
scratchbox2. Sources: Chum's
[GettingStarted](https://github.com/sailfishos-chum/main/blob/main/GettingStarted.md) and
[README](https://github.com/sailfishos-chum/main).

## Once: account and home project

1. Create a free account at <https://build.sailfishos.org> (sign up on the page).
2. Open your home project `home:<user>` → **Advanced** → **Meta**, and add between
   `<project>` and `</project>`:

   ```xml
   <repository name="sailfish_latest_i486">
     <path project="sailfishos:latest" repository="latest_i486"/>
     <arch>i586</arch>
   </repository>
   <repository name="sailfish_latest_armv7hl">
     <path project="sailfishos:latest" repository="latest_armv7hl"/>
     <arch>armv8el</arch>
   </repository>
   <repository name="sailfish_latest_aarch64">
     <path project="sailfishos:latest" repository="latest_aarch64"/>
     <arch>aarch64</arch>
   </repository>
   ```

3. **Create package** `harbour-spotime` (the name must match `rpm/harbour-spotime.spec`).

## Each release

1. The GitHub release `vX.Y.Z` is out (docs/release.md); it carries `vendor.tar.xz`.
2. In the OBS package, add or edit the file `_service`, with the release tag as revision
   (Chum wants a fixed tag or hash and no webhooks, so Chum is never updated by accident):

   ```xml
   <services>
     <service name="tar_git">
       <param name="url">https://github.com/huggymann/harbor-spotime.git</param>
       <param name="branch">main</param>
       <param name="revision">vX.Y.Z</param>
     </service>
   </services>
   ```

3. **Add file**: upload `vendor.tar.xz` from the same GitHub release (replace the old one).
   It must belong to the same tag: `sha256sum -c` against the release's `SHA256SUMS`.
4. **Trigger services** on the package page; OBS fetches the tag and builds the three
   architectures (the Rust core takes about 10 minutes per architecture; OBS's limit is 30).
5. When all three are green, download the aarch64 RPM from the build results and test it on
   the phone.

## Into Chum

- First time: package page → **Submit Package** → target project `sailfishos:chum:testing`,
  give the version → **Ok**. Chum's maintainers accept it into testing; afterwards you
  maintain the package there.
- Updates: edit `_service` (new tag) and `vendor.tar.xz` directly in
  `sailfishos:chum:testing/harbour-spotime`.
- When it works from testing: **Submit Package** from testing with target `sailfishos:chum`,
  target package empty. The first promotion is done by Chum's maintainers.
- Questions: <https://github.com/sailfishos-chum/main/issues> or the Sailfish OS forum.

## What the spec does on OBS

- `%{?_chum}` is set on Chum: the metadata block in `%description` (title, categories, icon,
  links, AI disclosure) is read by the Chum GUI.
- `%build` finds no prebuilt `target/<triple>/release/libspotime_core.a`, unpacks
  `vendor.tar.xz`, points cargo at it (`.cargo/config.toml`), and runs
  `cargo build --offline --locked --release -j1 --target <triple>` with
  `SB2_RUST_TARGET_TRIPLE` for scratchbox2.
- `core/Cargo.toml` says `rust-version = "1.75"`; `.cargo/config.toml` makes cargo prefer crate
  versions that support it. `Cargo.lock` stays in lockfile format 3 (cargo 1.75 can't read 4),
  and no crate may need edition 2024 (cargo 1.75 reads every vendored manifest; CI checks it).
