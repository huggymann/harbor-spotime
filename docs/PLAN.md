# harbour-spotime — plan

An unofficial, native Spotify client for Sailfish OS, for **Premium** accounts: browse,
search, library, playlists, playback with lock-screen/headset control. Playback runs on Spotify
Soloist (decision 0002). Offline playing comes from the engine's cache, not downloads (Stage 5).

Built in stages. Every stage ends with an installable RPM and a short test list for the phone;
the next stage starts only after that test passes.

References:
- `../harbour-threesea` (Threesea, unofficial Threema client): stack, build, Silica conventions.
  We copy its *patterns*, not its code.
- Spotify's developer docs (Personal tier, redirect URIs, Feb/Dec 2026 changelogs).
- librespot's own source and binary (login, session, client ID), and clients built on it:
  ncspot, spotify-player, spotifast (playback-auth fixes).
- Sailfish: Hutspot + librespot (the forum's working setup since ~2022; librespot 0.8.0 is
  reported working on SFOS 5.1.0.11), Futify. UX models for Stage 3+.
See §7 for what the research changed.

---

## 1. Hard facts we design around

1. **Audio needs librespot.** Spotify's Web API cannot play audio on the phone; it only
   controls other Spotify Connect devices. The only open implementation of Spotify's audio
   protocol is [librespot](https://github.com/librespot-org/librespot) (Rust, MIT). It plays
   **Premium only**.
2. **Some accounts cannot play at all** with librespot (Spotify refuses the audio key, `audio key
   error`). We find out in **Stage 2** — before building the catalog UI — whether your account works.
3. **Terms of service.** librespot, and offline caching outside Spotify's own apps, are against
   Spotify's terms. The app is clearly unofficial, uses no Spotify logo or name in its title, and
   is distributed via GitHub, not the Jolla Store.
4. **Web API access** with librespot's client ID is rate-limited (429) because all librespot
   players share its quota, and the session's keymaster token is refused (403). Library and
   search use the session's own channels instead (Stage 3); an own Developer Dashboard Client
   ID ("Personal" tier) stays an optional fallback.
5. **Sign-in** is Spotify's device sign-in: a code confirmed at spotify.com/pair on any other
   device (Spotify's pages do not render in Sailfish's Gecko); username/password logins by
   third-party clients are no longer accepted. Playback needs a token for librespot's client
   ID with scope `streaming`; an own Client ID is optional (§7, decision 0001).
6. **Premium detection** comes from the playback session (`type` attribute), because Spotify
   removed `product` (and `email`, `country`) from `GET /me` for Personal-tier apps.

---

## 2. Stack (same shape as Threesea)

| Layer | Technology | Why |
|---|---|---|
| Core | **Rust** crate `spotime-core`: tokio, `librespot` (session, player, audio), `reqwest` + `rustls` (Web API), `rusqlite` (cache, offline index) | librespot is Rust; Threesea proves Rust cross-builds for SFOS in the SDK |
| FFI | C ABI with JSON commands/events: `core_start(config, callback)`, `core_send(json)`, `core_stop()` | Threesea's proven pattern; one small header |
| Bridge | **C++ / Qt 5.6**: `Backend` (QObject), `JsonListModel` for lists, `SecretStore` (Sailfish Secrets) | Thin; QML never talks to Rust directly |
| UI | **QML + Sailfish Silica**: pulley menus, cover page, `qsTrId` translations | Native Jolla look, like Threesea |
| Audio out | librespot's **PulseAudio** backend (media role `music`) | SFOS uses PulseAudio; ducks correctly for calls; no own sink code |
| Media keys / lock screen | **MPRIS** via `Amber.Mpris` | Lock screen, headset buttons, Bluetooth controls |
| Build | **Docker**: `coderus/sailfishos-platform-sdk:5.1.0.11` + pinned Rust (rustup) → `mb2` → RPM | No SDK installer; reproducible |
| Targets | SFOS ≥ 5.1; aarch64 (dev), armv7hl + i486 (emulator) at release | |

One flavour only during development (GitHub build, may use Amber/Secrets). A Jolla-Store-rules
build is not a goal.

---

## 3. Repository layout

```
harbor-spotime/
  CLAUDE.md               standing brief for AI-assisted work (rules, stack, layout)
  README.md               what it is, disclaimer, build, install
  docs/                   PLAN.md, build.md, decisions/ (one short note per non-obvious choice)
  core/                   Rust: lib.rs ffi.rs runtime.rs auth.rs webapi.rs player.rs offline.rs cache.rs
  core/include/spotime_core.h
  bridge/                 C++: main.cpp backend.* jsonlistmodel.* secretstore.* mpris (Stage 4)
  qml/                    harbour-spotime.qml, pages/, cover/, components/
  translations/           en base + de
  icons/  rpm/  harbour-spotime.pro  harbour-spotime.desktop (Sailjail permissions)
  scripts/                sdk/Dockerfile, sdk-build.sh, build-core.sh, deploy.sh, check.sh
  Cargo.toml  rust-toolchain.toml
```

---

## 4. Stages

### Stage 0 — Skeleton and build pipeline ✅ done (tested on Xperia 10 III, 2026-12-19)
- Layout above, `CLAUDE.md`, README with disclaimer, licence (GPL-3.0).
- `scripts/sdk/Dockerfile`: coderus SDK image + pinned Rust and the SFOS targets.
- `scripts/sdk-build.sh [aarch64|armv7hl|i486]`: cross-build the Rust core, then `mb2 build` → `RPMS/`.
- `scripts/deploy.sh <phone-ip>`: copy and install the RPM over SSH.
- Rust core with one command (`version`); Silica app with a start page and a cover that show it.
- **Already link librespot** (no playback yet) so we know early that it cross-builds and links.

**You test:** install the RPM; the app appears in the launcher, opens, shows the core's version;
the cover shows on the home screen.

### Stage 1 — Login ✅ done (tested on Xperia 10 III, 2026-12-20)
- "Sign in with Spotify": device sign-in (RFC 8628) with librespot's client ID — the app shows
  a code, the user confirms it at spotify.com/pair on any other device. Spotify's sign-in pages
  stay white in Sailfish's Gecko (ESR 91), so no web page on the phone is needed; the in-app
  page and the browser remain under Advanced.
- The same sign-in asks for `streaming` plus the Web API scopes; its refresh token is stored.
- librespot session connects (proves the account may use librespot) and reports Premium/Free.
- Stored login (librespot reusable credentials, device ID, refresh token, optional own Client
  ID) in Sailfish Secrets; restored at start without any page. Logout in the pulley menu.
- Finding: the Web API answers 429 for librespot's shared client ID (its quota is used up by
  all librespot players), and the session's keymaster token is refused (403). Library and
  search therefore move to the session's own channels in Stage 3 (decision 0001, update).
- Decision: `docs/decisions/0001-login.md`.

**You test:** sign in inside the app; see your name, "Premium" and "Library and search:
Available"; close and reopen — still signed in; log out (remorse timer) — back on the sign-in page.

### Stage 2 — First sound (go / no-go) — librespot ❌, Soloist ✅ works (0.3.0, tested 2026-12-20; offline test pending)
- 0.2.0 (librespot): every track refused with `audio key error 0 1` on the user's account.
- Spotify Soloist plays the same tracks on the phone (manual test 2026-12-20). Decision 0002.
- 0.3.0: setup page — download the engine from Spotify, enter the own Soloist key (Secrets),
  pair once from a Spotify app on the same Wi-Fi. Engine runs as a child process, controlled
  over its local WebSocket API. Player page: song/album/playlist link, play/pause, next/prev,
  seek; cover with play/pause and next. Playback cache 2 GB. librespot removed.
- Phone test 0.3.0: setup (download, key, pairing) inside Sailjail works; links (song, album,
  playlist), controls, cover actions, screen off, restart without new pairing, mobile data — all
  work. Offline (cache) test still open.

**You test:** setup from scratch; a song plays from the phone; album link; pause/seek/next;
screen off; close and reopen (no new pairing); mobile data away from Wi-Fi; the cache test
(play a song on Wi-Fi, then with Wi-Fi and mobile data off play it again).

### Stage 3 — Browse, search, library
- Soloist only plays; catalog, search and library come from the **Web API with the user's own
  Client ID** (Developer Dashboard, "Personal" tier: owner + up to 5 users, search limit 10,
  refresh token ~180 days). The session channels of the librespot plan are gone with librespot.
- Sign-in: PKCE, redirect `http://127.0.0.1:5588/callback`. Spotify's login page is blank in
  Sailfish's Gecko, so the phone serves a one-time helper page on the Wi-Fi
  (`http://<phone-ip>:5589/<token>`): open it on a computer, sign in, paste the final address.
  Fallback in the app: copy link / paste the final address. Refresh token in Sailfish Secrets.
- **3a (0.4.0):** library setup page, search (songs, albums, playlists, artists), tap plays on
  the phone through Soloist.
- **3b:** Home (your playlists, recently played), Library (liked songs, albums, playlists),
  Playlist, Album, Artist pages; play from any list position; like/unlike. Responses cached.

3a ✅ 2026-12-20: sign-in (paste of the final address), search and play work on the phone.

3b ✅ 2026-12-20 (0.5.0): library, playlist/album/artist pages, play from a song, likes, more results.

**You test (3a):** set up the Client ID, sign in via the helper page, search, play a song, an
album and a playlist from the results; restart the app — still signed in.
**You test (3b):** open a playlist and play from the 5th song; like a song and see it in
Spotify on another device.

### Stage 4 — Full player
- Queue from Soloist (`queue_changed`, `get_queue`): "Up next" on the player page, "Add to
  queue" on songs. Soloist offers no jump to a queue position and no clearing.
- Shuffle, repeat (off → album/playlist → song) on the player page.
- Mini-player bar on all pages (ApplicationWindow.bottomMargin), cover actions.
- MPRIS (Amber.Mpris): lock screen, events view, headset and Bluetooth buttons.
- Pause when a call or another player takes the audio (resource policy) and when the output
  falls back to the speaker (route manager: headphones unplugged, Bluetooth gone).
- Dropped: quality and normalisation settings; Soloist has no such options.

**You test:** a whole album with the phone locked; lock-screen and headset buttons; a call in
between; unplug headphones; queue a song and see it under "Up next".

✅ 2026-12-20 (0.6.2): lock screen, Bluetooth buttons, queue (swipe), mini-player work. Pause on
call / unplug not yet confirmed.

### Stage 5 — Offline playing (from the engine's cache)
Goal: songs you have already listened to keep playing without network (no downloads; the user
has little mobile data). Soloist keeps played songs, and their keys, in its playback cache
(its log shows `cached_keys`, "keys moved to cache"); whether it plays them without network is
Soloist's own behaviour — we use it as it is and never bypass its protection.
- **Stage 2 test first:** play songs on Wi-Fi, then airplane mode, play them again (also after
  an app restart, and the next day). The result decides the rest of this stage.
  ✅ 2026-12-20 (0.4.0): already played songs replay without internet. Still to check in
  Stage 5: after an app restart offline, and the next day.
- Built (0.7.0):
  - "Available offline" = played to the end on this phone (Spotime's played list, local JSON:
    title, artist, small cover; no audio). Marks (✓) on song lists, "7 of 12 songs available
    offline" on albums and playlists.
  - Offline mode (switch) and "offline mode on mobile data": only songs available offline
    start; Spotify's autoplay of other songs is paused at once. Spotime plays such lists song
    after song itself (Soloist has no list without the network).
  - Without network the app opens if the engine was signed in before.
  - Settings: storage size 1–16 GB (Soloist `--cache-size`), clear storage, forget played list.
- Not built, on purpose: "make an album available offline" without listening, seeking through
  songs, or playing them silently in the background. Spotify counts those as plays (artificial
  streams), and it would work around Soloist having no downloads. Songs become available
  offline only by listening to them (screen off on Wi-Fi is fine).

### Engine updates (built in 0.8.1)
Soloist builds stop working 90 days after their build date (exit code 10); Spotify gives no
reason, no release schedule and no update API. Patching or extending the expiry is out: the
developer terms forbid modifying the platform's software, and it would be circumvention.
Instead Spotime checks the CDN twice a day with a HEAD request (ETag, Last-Modified; no
download), fetches a newer build in the background on Wi-Fi (in the last week also on mobile
data, ~13 MB) and uses it from the next app start (≤ 3 days left: at the next pause).

### Stage 6 — Polish (0.9.1: Connect and German tested on the phone)
- Spotify Connect: show other devices, hand playback over (Web API `/me/player/devices`,
  transfer).
- German translation (`translations/harbour-spotime-de.ts`, lupdate/lrelease in the build), icons
  86/108/128/172 px plus SVG.
- Pause on call / unplugged headphones confirmed on the phone (open from Stage 4).
- Security review:
  - Logs: no tokens, keys, e-mails, user or track names.
  - Soloist's WebSocket on 127.0.0.1 has no authentication. Other apps on the phone could
    reach it, since Sailjail shares the network: document it, keep the port random.
  - The sign-in helper on port 5589 only runs during sign-in, behind a random path.

**You test:** daily use for a week.

### Stage 7 — Publish: GitHub, then Chum, OpenRepos and the Jolla Store
Facts found (2026-12-20): Chum builds from source on the Sailfish OBS (build.sailfishos.org)
without network access; it builds i486, armv7hl and aarch64 against the current releases; OBS
has **Rust 1.75** (`rust`/`cargo` 1.75.0 from Jolla), we build with 1.95 today; OBS kills builds
after 30 minutes; Chum metadata sits in the spec's `%description`
([GettingStarted](https://github.com/sailfishos-chum/main/blob/main/GettingStarted.md),
[Metadata](https://github.com/sailfishos-chum/main/blob/main/Metadata.md),
[Rust on OBS](https://forum.sailfishos.org/t/building-cargo-rust-software-on-community-obs/19409)).
OpenRepos takes uploaded RPMs and is installed through Storeman.

7a — Ready for the public (repo stays private until done):
- Legal and naming:
  - README with a clear disclaimer: unofficial, not affiliated with Spotify; needs Premium,
    a free Soloist key and a free developer app per user.
  - Read the Spotify Developer Terms and the Design/branding guidelines again for public
    distribution: personal-tier apps, attribution rules vs. our "no Spotify logo" rule, the
    name "Spotime". Decide before 7c.
  - Soloist is never shipped: the app downloads it from Spotify (as today).
- Licences:
  - LICENSE (GPL-3.0-only) and SPDX headers everywhere.
  - Third-party licences of all Rust crates (cargo-about → `THIRD-PARTY-LICENSES`, shipped in
    the RPM and shown in Settings → About).
  - Spec `License:` in rpmlint's accepted format.
- Clean history: secret scan over all commits (gitleaks); no phone IPs, keys or personal data;
  commits under the GitHub noreply address.
- User docs: install guide (RPM, libatomic), Soloist key, developer app and redirect URI,
  pairing, offline mode, known limits (expiry, offline only after listening, 10 search
  results, playlist songs only for own playlists). Screenshots.
- AI disclosure: Chum asks for `AIRating`/`AINote`; state honestly how the app was made.

7b — GitHub releases:
- Rust 1.75 compatible (done in 1.0.1): `rust-version = "1.75"` in Cargo.toml, lockfile
  re-resolved with cargo's MSRV-aware resolver (format 3, getrandom 0.3.2 so no vendored
  crate needs edition 2024); CI tests with 1.75 against the vendored crates.
- More architectures: armv7hl next to aarch64 (Soloist has arm32); i486 builds but says
  "engine not offered for this device" (no 32-bit x86 Soloist).
- GitHub Actions (built: `ci.yml`, `release.yml`, `advisories.yml`, docs/release.md): on a tag `vX.Y.Z`, build the RPMs in the coderus SDK image (aarch64,
  armv7hl, i486), run the core tests, attach the RPMs to the release; changelog from the spec.
- Versioning: 1.0.0 for the first public release; tags match the spec's Version.

7c — SailfishOS:Chum (prepared in 1.0.1; steps for the OBS account: docs/chum.md):
- `rpm/harbour-spotime.spec` builds offline on OBS (tested locally in scratchbox2 with
  `CORE=source scripts/sdk-build.sh` for all three architectures):
  - Vendored crates: `scripts/make-vendor.sh` → `vendor.tar.xz` as Source1, attached to each
    GitHub release; the spec appends the source replacement to `.cargo/config.toml`.
  - `cargo build --offline --release -j1`, with `--target` set for scratchbox2 and the SB2
    linker fix.
  - No rustup; BuildRequires rust/cargo from OBS. Our Docker build uses the same spec path.
- Chum metadata block in `%description`: Title, Type desktop-application, Categories (Audio,
  AudioVideo, Player), Custom: Repo, PackageIcon (SVG), Screenshots, Links (Homepage, Help,
  Bugtracker), AIRating/AINote.
- OBS: home project with sailfishos:latest repos for the 3 architectures, `_service`
  (tar_git) pinned to the release tag, no webhooks → build → "Submit package" to
  sailfishos:chum:testing → after testing, to sailfishos:chum.

7d — OpenRepos:
- App page (description, screenshots, disclaimer, link to GitHub), upload the aarch64 and
  armv7hl RPMs of each release; same version as GitHub and Chum.

7e — Jolla Store (Harbour):
Facts found (2026-12-20): Jolla's validator (`rpmvalidation`, in our SDK image) on 0.9.1
passes package name, QML imports (Silica, Amber.Mpris, Sailfish.Secrets), desktop file, icons,
sandboxing (Internet, Audio, Secrets) and RPATH. It fails on two points only:
`libresourceqt5` is not an allowed library, and `Requires: libatomic.so.1` (for Soloist) is not
allowed. Harbour allows `libaudioresource.so.1` (Jolla's C library for the same audio
resource), QtDBus, private libraries in `/usr/share/harbour-spotime/lib`, and
`__requires_exclude` ([FAQ](https://harbour.jolla.com/faq),
[Allowed APIs](https://docs.sailfishos.org/Develop/Apps/Harbour/Allowed_APIs/)). The rules say
nothing about an app downloading and starting a program, or about unofficial clients of a web
service; Jolla's QA reviews every submission and may decline it (Terms §4).
- Ask first, build second:
  - Ask Jolla (harbour support, or the Sailfish forum) whether an app may download
    Spotify's own engine from Spotify at the user's request and run it as a subprocess in the
    app's sandbox. A "no" ends 7e; Chum and OpenRepos stay.
  - Spotify's side (same check as 7a): Soloist and Developer Terms for an app in a store, the
    name "Spotime", no Spotify logo.
  - A privacy policy page (Jolla Terms §3): what goes to Spotify, nothing to anyone else,
    what stays on the phone.
- A Store build of the same tree (`CONFIG+=store`, `%bcond_with store`, one RPM per arch for
  the Store, the GitHub/Chum builds unchanged):
  - Audio resource through `libaudioresource` instead of `libresourceqt5`. To test on the
    phone: volume keys still reach the music volume, pause on call and on unplugging still
    work, with the resource held by the app's own process (libaudioresource has no way to
    name Soloist's process).
  - Ship `libatomic.so.1` from the target sysroot in `/usr/share/harbour-spotime/lib` (GCC
    runtime library exception), start Soloist with that directory in `LD_LIBRARY_PATH`;
    `__requires_exclude` for it, `__provides_exclude_from` for the lib dir.
  - Check that PulseAudio's MainVolume2 (peer D-Bus) and the Route Manager (system bus)
    are reachable without extra privileges inside the Store's sandbox. If not: the volume
    follows the app's own slider, and unplug detection falls back to libaudioresource's loss.
  - CI: build the Store flavour too and run `rpmvalidation` on it (`scripts/validate-rpm.sh`),
    so a disallowed library shows on the push that adds it.
- Submit at harbour.jolla.com: Jolla developer account, the aarch64/armv7hl/i486 RPMs, title,
  description with the disclaimer, screenshots, the privacy policy link. Every new binary goes
  through Jolla's QA again; the version must rise each time.

**You test:** install from GitHub (Harpoon/RPM), later from Chum (Chum GUI) and from Storeman
(OpenRepos) and the Jolla Store on the phone; update from one version to the next keeps sign-in and offline list.

---

## 5. Test loop (every stage)

```sh
scripts/sdk-build.sh aarch64          # Docker, coderus SDK image
scripts/deploy.sh 192.168.x.y         # scp + devel-su pkcon install-local
```

Phone: Developer Mode on, SSH enabled. Host checks: `cargo test`, `cargo clippy`, `scripts/check.sh`.

## 6. Open questions (decided in the stage named)

- Can a token from the user's own Client ID drive the librespot session, or does librespot need
  its own login? (Stage 2; fallback: a second, librespot-specific login step.)
- Phone model / architecture of the test device (Stage 0).
- librespot version pin and any patches needed for the SFOS toolchain (Stage 0).

## 7. Research notes (2026-12-19)

- **Spotify Personal tier** (Dec 2026 changelog; formerly Development Mode): owner needs Premium,
  owner + 5 users (User Management), unpublished account-wide quotas. `GET /search` limit max 10.
  Library writes via `PUT/DELETE /me/library` (URIs); `GET /me/tracks`, `/me/playlists`,
  `/playlists/{id}/items` available. `/me` lost `product`, `email`, `country`.
- **Tokens**: access 1 h; refresh tokens last 180 days from authorization and may rotate (store
  the new one). Redirect URIs: HTTPS, or HTTP on an explicit loopback IP with port
  (`localhost` refused); with PKCE any loopback port matches a registered path.
- **librespot playback auth**: token must carry `streaming`; tokens of self-registered apps are
  refused by the access point; extra scopes on the playback token have caused refusals
  (spotifast fix: `streaming` only). librespot's own binary uses its built-in client ID with
  redirect `http://127.0.0.1[:port]/login`. Reusable credentials come from
  `Session::username()` + `auth_data()` after connect — no plaintext credentials cache needed.
- **Audio key refusals** ("audio key error 0 1") hit some accounts, increasingly in late 2026,
  account by account; a librespot PR retries on denial. Stage 2 shows plainly when it happens.
- **Password login**: librespot docs: "Password login has been deprecated and is no longer
  supported"; OAuth, access token or discovery only. Stored credentials made from a token of a
  non-desktop client ID were reported failing (go-librespot #364) — we use librespot's own ID.
- **Sailfish WebView** (`Sailfish.WebView`, `WebViewPage`, Gecko) shows web pages in an app;
  Sailjail permission `WebView`; package `sailfish-components-webview-qt5`.
- **Sailfish practice**: Hutspot (UI) + a separately built librespot is what forum users run;
  Hutspot is unmaintained since 2019. Users needed `mpris-qt5` for media keys.

Sources: developer.spotify.com (redirect URIs, access tiers, refresh tokens, Feb 2026 migration
guide, Feb/Dec 2026 changelogs); github.com/librespot-org/librespot (issues #1649, #1719, PR
#1763, wiki Options); github.com/crmne/spotifast PR #352; github.com/aome510/spotify-player
README; forum.sailfishos.org "Native Spotify on SailfishOS (with Hutspot/Librespot)".
