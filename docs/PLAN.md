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

**You test (3a):** set up the Client ID, sign in via the helper page, search, play a song, an
album and a playlist from the results; restart the app — still signed in.
**You test (3b):** open a playlist and play from the 5th song; like a song and see it in
Spotify on another device.

### Stage 4 — Full player
- Own queue: play next, add to queue, shuffle, repeat, continue the context (album/playlist).
- Player page (art, title, controls, seek), mini-player bar on all pages, cover actions.
- MPRIS: lock screen, headset and Bluetooth buttons; keeps playing with the window closed.
- Pause on call / headphones unplugged (PulseAudio role + policy).
- Settings: quality 96/160/320 kbit/s, normalisation.

**You test:** a whole album with the phone locked; headset buttons; a call in between;
unplug headphones.

### Stage 5 — Offline playing (from the engine's cache)
Goal: songs you have already listened to keep playing without network (no downloads; the user
has little mobile data). Soloist keeps played songs, and their keys, in its playback cache
(its log shows `cached_keys`, "keys moved to cache"); whether it plays them without network is
Soloist's own behaviour — we use it as it is and never bypass its protection.
- **Stage 2 test first:** play songs on Wi-Fi, then airplane mode, play them again (also after
  an app restart, and the next day). The result decides the rest of this stage.
  ✅ 2026-12-20 (0.4.0): already played songs replay without internet. Still to check in
  Stage 5: after an app restart offline, and the next day.
- If cached songs play offline:
  - Cache size setting (e.g. 1–16 GB, default 4 GB) and "clear cache" in Settings.
  - Spotime remembers what you played (URI, title, artist, cover; local SQLite, no audio) and
    shows "Played recently — available offline" when there is no network; tapping plays it
    from the cache. Albums/playlists you listened to completely are listed as such.
  - Offline mode in the UI: no network → library/search pages show the offline list instead
    of errors; a song that is not cached shows "Not available offline".
  - Data saver: setting "Stream only on Wi-Fi" — on mobile data only cached songs are started.
- If they do not: offline playing is not possible with Soloist; the plan says so plainly and
  points to Spotify's Android app (Android App Support) for trips.

### Stage 6 — Polish and release
- Spotify Connect: show other devices, hand playback over.
- About page (disclaimer, licences, credits), German translation, icons.
- Builds for aarch64 + armv7hl (+ i486 for the emulator); GitHub release installable via Harpoon.
- Security/logging review (no tokens, e-mails or titles in logs).

**You test:** install a release from GitHub; daily use for a week.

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
