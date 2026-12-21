# Releasing

A release is a tag `vX.Y.Z` on `main`. GitHub Actions (`.github/workflows/release.yml`) then:

1. checks the tag against `Version:` in `rpm/harbour-spotime.spec`, `VERSION` in
   `harbour-spotime.pro` and the newest `%changelog` entry (`scripts/release-version.sh`),
2. runs CI as the gate (`.github/workflows/ci.yml`): `cargo fmt`, `clippy`, tests, `cargo audit`,
   Rust 1.75 against the vendored crates (as on Chum), the RPMs for aarch64, armv7hl and i486, each looked into by `scripts/check-package.sh` (the
   app, QML, translations and licence are in it; nothing of Spotify's engine is),
3. publishes a GitHub release with the three RPMs, `vendor.tar.xz` (the Rust crates, for
   Chum's offline build), `SHA256SUMS`, build provenance attestations and the `%changelog`
   entry as notes.

After the release: Chum (docs/chum.md).

## Steps

1. Raise the version in `harbour-spotime.pro` and the spec; add a `%changelog` entry on top.
2. `scripts/test-core.sh`, `scripts/sdk-build.sh`, and test the RPM on a phone.
3. `scripts/release-version.sh` must print the new version.
4. Commit, push `main`, wait for CI to pass.
5. `git tag vX.Y.Z && git push origin vX.Y.Z`.

A tag is released once: for a fix, raise the version and tag again.

## Other checks

- `scripts/test-core.sh` refuses to run while a tracked file matches a line of
  `.local/private-patterns` (local, git-ignored; one extended regex per line, e.g. the test
  phone's IP or a real key). It prints only the file names.
- `.github/workflows/advisories.yml` runs `cargo audit` every Monday.
- Dependabot proposes updates of the pinned GitHub Actions.
