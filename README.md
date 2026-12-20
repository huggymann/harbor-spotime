<div align="center">

<img src="icons/172x172/harbour-spotime.png" width="128" alt="Spotime icon">

# Spotime

**A native music player for Sailfish OS, for Spotify Premium accounts**

[![Release](https://img.shields.io/github/v/release/huggymann/harbor-spotime?style=for-the-badge&color=1e4fa3&label=release)](https://github.com/huggymann/harbor-spotime/releases/latest)
[![CI](https://img.shields.io/github/actions/workflow/status/huggymann/harbor-spotime/ci.yml?branch=main&style=for-the-badge&label=build)](https://github.com/huggymann/harbor-spotime/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-GPL--3.0-6a5acd?style=for-the-badge)](LICENSE)

[![Sailfish OS](https://img.shields.io/badge/Sailfish_OS-5.1+-00a2e8?style=flat-square)](https://sailfishos.org)
[![Architectures](https://img.shields.io/badge/arch-aarch64_|_armv7hl-4169e1?style=flat-square)](https://github.com/huggymann/harbor-spotime/releases/latest)
[![Languages](https://img.shields.io/badge/languages-English_|_Deutsch-8a2be2?style=flat-square)](translations)
[![Made with Rust and Qt](https://img.shields.io/badge/made_with-Rust_+_Qt_5-dea584?style=flat-square)](#-how-it-works)

[Install](#-installing) · [Set up](#-setting-up-once) · [Features](#-features) · [FAQ](#-faq) · [Build](#-building-from-source)

</div>

---

> [!IMPORTANT]
> **Spotime is unofficial. It is not made, supported or endorsed by Spotify.**
> You need a **Spotify Premium** account. Music plays through
> [Spotify Soloist](https://developer.spotify.com/documentation/soloist), Spotify's own
> playback engine, which the app downloads from Spotify on your request. Spotify does not allow
> apps to include it, so it is not in this repository or in the packages.

## ✨ Features

| | |
|---|---|
| 🔎 **Search** | Songs, albums, artists and playlists, straight from the home page |
| 📚 **Your library** | Liked songs, your playlists, saved albums, recently played |
| 💿 **Album, playlist and artist pages** | Play all, shuffle, or start from any song |
| ▶️ **Full player** | Shuffle, repeat, like, seek, and what's up next |
| ➕ **Queue** | Swipe a song to the left to add it to the queue |
| 🔒 **Lock screen and cover** | Controls on the lock screen, the app cover and your headset or Bluetooth buttons |
| 🔊 **Volume keys** | The phone's volume keys set the music volume |
| 🎧 **Headphones** | Unplugging pauses the music instead of playing it out loud |
| 📡 **Spotify Connect** | Move playback to your computer, speaker or TV and back |
| ✈️ **Offline playing** | Songs you listened to on the phone play again without internet |
| 📶 **Offline mode** | Plays only what is offline, always or only on mobile data, to save your data plan |
| 🔄 **Engine updates** | Updates itself in the background before Spotify's builds expire |
| 🌍 **Languages** | English and German |

## 📦 Installing

1. Download the package for your phone from the
   [**latest release**](https://github.com/huggymann/harbor-spotime/releases/latest):

   | Your phone | File |
   |---|---|
   | Current phones: Xperia 10 II, III, IV, V, Jolla C2, … | `harbour-spotime-…aarch64.rpm` |
   | Older 32-bit phones | `harbour-spotime-…armv7hl.rpm` |
   | Sailfish SDK emulator (no playback: Spotify has no engine for it) | `harbour-spotime-…i486.rpm` |

2. Install it: tap the file in the File Browser (allow *untrusted software* in Settings →
   Untrusted software), or in a terminal with developer mode:

   ```sh
   devel-su pkcon install-local harbour-spotime-1.0.0-1.aarch64.rpm
   ```

> [!TIP]
> Each release lists `SHA256SUMS` and is signed by GitHub's build attestation:
> `gh attestation verify <file> --repo huggymann/harbor-spotime` proves the file was built
> by this repository's public build, from the release's source.

## 🚀 Setting up (once)

The app walks you through it. You need a computer for steps 2 and 4.

<details open>
<summary><b>1. Engine</b>: about 14 MB from Spotify</summary>

Tap **Download engine**. Spotime fetches Spotify Soloist from Spotify's own server and keeps
it in the app's private folder.
</details>

<details open>
<summary><b>2. Soloist key</b>: free, from Spotify</summary>

On a computer, open the address the app shows, sign in with your Premium account, accept
Spotify's terms and create a key. Paste it into the app. The key is kept in the phone's
keychain (Sailfish Secrets), never in a plain file.
</details>

<details open>
<summary><b>3. Connect your account</b>: once</summary>

On a computer, tablet or phone **on the same Wi-Fi**, open Spotify, open the device list
and choose **Spotime**. From now on the phone plays on its own.
</details>

<details>
<summary><b>4. Library and search</b> (optional, recommended): your own free developer app</summary>

Your playlists, albums, liked songs and search come through Spotify's Web API, which needs a
developer app of your own (Spotify gives these out per person):

1. Open the [Spotify Developer Dashboard](https://developer.spotify.com/dashboard) and
   choose **Create app**. Any name works.
2. Add the redirect URI the app shows (`http://127.0.0.1:5588/callback`) and tick **Web API**.
3. Copy the app's **Client ID** into Spotime and sign in. A computer on the same Wi-Fi is the
   easiest: Spotime shows an address for it.
</details>

## ✈️ Offline playing

> [!NOTE]
> Spotime **does not download** songs. Spotify's engine has no downloads, and Spotime does not
> work around that.

What it does instead: when you listen to a song **to the end** on the phone, the engine keeps
it in its cache (1–16 GB, you choose). Such songs:

- play again without internet,
- carry a ✓ mark in lists and show up under **Available offline**,
- are the only ones played in **offline mode**, so nothing streams over mobile data.

Tip: listen to an album at home on Wi-Fi, and it is with you on the train.

## ❓ FAQ

<details>
<summary><b>Why does the engine "run out" after 90 days?</b></summary>

Every Soloist build from Spotify stops working 90 days after Spotify built it. Spotime checks
twice a day for a newer build and downloads it on Wi-Fi (in the last week also on mobile data,
about 13 MB). You do not need to set anything up again.
</details>

<details>
<summary><b>Why do I need my own key and developer app?</b></summary>

Spotify hands out Soloist keys and Web API access per person. Spotime has no server and no
shared credentials: everything goes from your phone straight to Spotify.
</details>

<details>
<summary><b>Search shows only 10 results, and other people's playlists show no songs</b></summary>

Those are Spotify's current limits for personal developer apps. Other people's playlists still
play: tap **Play**.
</details>

<details>
<summary><b>The engine says "libatomic" is missing</b></summary>

The engine needs the system library `libatomic`. The package asks for it, so installing
through `pkcon` brings it along; otherwise run `devel-su pkcon install libatomic`.
</details>

<details>
<summary><b>Music stays on the speaker with headphones plugged in</b></summary>

If other apps (the browser, too) also stay on the speaker, the phone's audio routing is stuck:
reboot the phone, and check the plug sits all the way in.
</details>

<details>
<summary><b>How do I report a bug?</b></summary>

Open an [issue](https://github.com/huggymann/harbor-spotime/issues/new/choose). Never paste
keys, tokens, Client IDs or sign-in links. For a log, close the app and start it in a terminal
with `sailjail -p harbour-spotime.desktop /usr/bin/harbour-spotime`.
</details>

## 🔐 Privacy

- 🗝️ Your Soloist key and sign-in tokens live only in Sailfish Secrets.
- 🌐 Spotime talks to Spotify's servers only, over TLS. No analytics, no other servers.
- 📝 Logs contain no keys, tokens, e-mail addresses, user names, songs or playlists.
- 📱 The list of songs played on the phone (for offline playing) stays on the phone; Settings
  can clear it.

## 🛠️ How it works

```
┌────────────────┐  commands, events  ┌──────────────────┐  WebSocket   ┌──────────────────┐
│ QML + Silica   │ ─────────────────▶ │ Rust core        │ ───────────▶ │ Spotify Soloist  │
│ (the UI)       │ ◀───────────────── │ spotime-core     │ ◀─────────── │ (Spotify's own   │
└────────────────┘   C++ bridge, Qt   │ engine, Web API, │  127.0.0.1   │  engine)         │
                                      │ offline, state   │              └──────────────────┘
                                      └──────────────────┘
```

| Part | Where |
|---|---|
| User interface (QML, Sailfish Silica) | [`qml/`](qml) |
| C++ bridge: audio policy, volume keys, MPRIS, network | [`bridge/`](bridge) |
| Rust core: engine download and control, Web API, offline list | [`core/`](core) |
| Package | [`rpm/`](rpm), [`harbour-spotime.pro`](harbour-spotime.pro) |
| Plan, decisions | [`docs/PLAN.md`](docs/PLAN.md), [`docs/decisions/`](docs/decisions) |

## 🏗️ Building from source

Only **Docker** is needed: no Sailfish SDK installer, no Rust on your machine. The image is
`coderus/sailfishos-platform-sdk:5.1.0.11` (pinned by digest) plus a pinned Rust toolchain.

```sh
scripts/sdk-build.sh                 # aarch64 → RPMS/
scripts/sdk-build.sh armv7hl i486    # the other architectures
scripts/test-core.sh                 # Rust format, lints and tests
scripts/deploy.sh <phone-ip>         # copy to a phone with developer mode and SSH
```

The first run builds the image (≈ 20 GB). Details: [docs/build.md](docs/build.md).

Every push to `main` runs the checks and builds all three architectures on GitHub Actions; a
tag `vX.Y.Z` publishes a release ([docs/release.md](docs/release.md)).

## 🗺️ Roadmap

- [x] GitHub releases
- [ ] [SailfishOS:Chum](https://github.com/sailfishos-chum/main)
- [ ] [OpenRepos](https://openrepos.net) (Storeman)
- [ ] Jolla Store, if Jolla accepts an app that downloads Spotify's engine

## 📄 License

[GPL-3.0-only](LICENSE). Spotify Soloist is Spotify's software under Spotify's terms; it is
not part of this repository or its packages. Spotify is a trademark of Spotify AB; Spotime is
not affiliated with it.

<div align="center">
<sub>Made for Sailfish OS, with AI assistance.</sub>
</div>
