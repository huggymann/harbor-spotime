# Spotime

An unofficial, native music streaming client for Sailfish OS, for **Spotify Premium** accounts.

> **Not affiliated with or supported by Spotify.** Spotime plays audio through
> [Spotify Soloist](https://developer.spotify.com/documentation/soloist), Spotify's official
> playback engine, which the app downloads from Spotify when you ask it to (Spotify does not
> allow apps to include it). You need Spotify Premium and your own Soloist key. There are no
> offline downloads. Made with AI assistance.

**Status:** Stage 2 — playback from a link on the phone. See [docs/PLAN.md](docs/PLAN.md).

## Building

Only Docker is needed (no Sailfish SDK installer). The image is
`coderus/sailfishos-platform-sdk:5.1.0.11` plus a pinned Rust toolchain.

```sh
scripts/sdk-build.sh            # aarch64 (Xperia 10 II/III/IV/V, …) → RPMS/
scripts/sdk-build.sh armv7hl    # older 32-bit phones
scripts/test-core.sh            # Rust fmt, clippy and tests
```

The first run builds the image (≈ 20 GB with the SDK). Details: [docs/build.md](docs/build.md).

## Installing on the phone

Enable Developer Mode and SSH on the phone (Settings → Developer tools), then:

```sh
scripts/deploy.sh <phone-ip>
```

or copy the RPM to the phone and open it in the File Browser.

## Licence

GPL-3.0-only, see [LICENSE](LICENSE). Spotify Soloist is Spotify's software under Spotify's
terms; it is not part of this repository or its packages.
