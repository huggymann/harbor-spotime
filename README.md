# Spotime

An unofficial, native music streaming client for Sailfish OS, for **Spotify Premium** accounts.

> **Not affiliated with or supported by Spotify.** Spotime plays audio through
> [Spotify Soloist](https://developer.spotify.com/documentation/soloist), Spotify's official
> playback engine, which the app downloads from Spotify when you ask it to (Spotify does not
> allow apps to include it). You need Spotify Premium and your own Soloist key. There are no
> downloads; offline playing uses the engine's own cache. Made with AI assistance.

[![CI](https://github.com/huggymann/harbor-spotime/actions/workflows/ci.yml/badge.svg)](https://github.com/huggymann/harbor-spotime/actions/workflows/ci.yml)

**Status:** beta, tested on an Xperia 10 III with Sailfish OS 5.1. See [docs/PLAN.md](docs/PLAN.md).

## Features

- Search, your library (liked songs, playlists, albums, recently played), album, playlist and
  artist pages
- Player with shuffle, repeat, queue (swipe a song to the left to queue it), like
- Lock screen, cover and headset controls; the volume keys set the music volume
- Play on your other Spotify Connect devices and back
- Offline: songs you listened to to the end on the phone play again without internet, from the
  engine's own cache. An offline mode (always, or only on mobile data) plays only those songs.
- The engine updates itself before Spotify's builds expire (every build stops after 90 days)
- English and German

## Installing

Download the RPM for your phone from [Releases](https://github.com/huggymann/harbor-spotime/releases)
(`aarch64` for current phones such as the Xperia 10 II–V, `armv7hl` for older 32-bit ones) and
install it with the File Browser, or in a terminal:

```sh
devel-su pkcon install-local harbour-spotime-<version>.aarch64.rpm
```

## Setting up (once)

1. **Engine:** the app downloads Spotify Soloist (about 14 MB) from Spotify.
2. **Soloist key:** on a computer, open Spotify's Soloist page, sign in with your Premium
   account, accept the terms and create a key; paste it into the app. It is kept in the
   phone's keychain (Sailfish Secrets).
3. **Pair:** in Spotify on another device on the same Wi-Fi, open the device list and choose
   "Spotime".
4. **Library and search (optional):** create a free app in the Spotify Developer Dashboard,
   add the redirect URI the app shows, and enter its Client ID. The app guides you.

## Known limits

- No downloads: a song is available offline only after you played it to the end on the phone.
- Spotify's Web API rules for developer apps: 10 search results per type, songs are listed only
  for your own playlists (others still play), no artist top tracks.
- Spotify offers no engine for 32-bit x86, so the i486 package is for the emulator only.

## Building

Only Docker is needed (no Sailfish SDK installer). The image is
`coderus/sailfishos-platform-sdk:5.1.0.11` plus a pinned Rust toolchain.

```sh
scripts/sdk-build.sh            # aarch64 (Xperia 10 II/III/IV/V, …) → RPMS/
scripts/sdk-build.sh armv7hl    # older 32-bit phones
scripts/test-core.sh            # Rust fmt, clippy and tests
```

The first run builds the image (≈ 20 GB with the SDK). Details: [docs/build.md](docs/build.md).

## Installing a local build

Enable Developer Mode and SSH on the phone (Settings → Developer tools), then:

```sh
scripts/deploy.sh <phone-ip>
```

or copy the RPM to the phone and open it in the File Browser.

Every push to `main` runs the checks and builds the RPMs on GitHub Actions
(`.github/workflows/ci.yml`); a tag `vX.Y.Z` makes a release ([docs/release.md](docs/release.md)).

## Licence

GPL-3.0-only, see [LICENSE](LICENSE). Spotify Soloist is Spotify's software under Spotify's
terms; it is not part of this repository or its packages.
