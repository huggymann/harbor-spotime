# 0002 — Playback engine: Spotify Soloist instead of librespot

Date: 2026-12-20. Status: accepted (pending the user's go for the rebuild).

## Context

Stage 2 (0.2.0) played through librespot. On the user's account every track failed with
`error audio key 0 1`: Spotify refuses the decryption key to librespot-style clients for many
accounts (librespot #1649; a statement quoted there says the eSDK v1 access is being phased
out and no further accounts are enabled). Open librespot PRs only stop faster or retry other
codes; none makes refused tracks play. Breaking Spotify's newer key mechanism (PlayPlay,
Widevine) is circumvention of copy protection and is out of scope.

## Finding

**Spotify Soloist** (official headless Spotify Connect client, released 2026-08-13;
developer.spotify.com/documentation/soloist) runs on the Xperia 10 III:

- `soloist_release_arm64.tar.gz`, v2.0.0.40, needs glibc ≤ 2.38 (phone: 2.41) and
  `libatomic.so.1` (Jolla package `libatomic`), plays via PulseAudio.
- Pairing once from a Spotify app on the same Wi-Fi (`--pair`) stored the login; afterwards
  `--single-track spotify:track:…` played a track that librespot had been refused —
  **on the phone, without any other device**.
- Needs `XDG_RUNTIME_DIR` (PulseAudio socket) in its environment.

## Decision

Soloist becomes the playback engine. librespot is removed.

- Spotime runs Soloist as a child process with `--ws 127.0.0.1:0` and controls it over the
  local WebSocket API (`play` with track/album/playlist URIs, pause, seek, skip, volume,
  shuffle/repeat, queue; events with state, position, metadata, covers).
- **Not redistributed** (Spotify: "Do not redistribute Spotify Soloist archives or
  binaries"): the app downloads it from `soloist-builds.spotifycdn.com` on the user's request
  and offers "Update engine" (builds expire after 90 days, exit code 10).
- **API key**: each user creates their own at developer.spotify.com/dashboard/soloist (needs
  Premium); stored in Sailfish Secrets, handed to Soloist via `setup-api-key` (stdin), never
  on a command line or in a log.
- **Login**: Soloist's pairing (select the device once in a Spotify app on the same Wi-Fi).
  The device-code login stays for the Web API (library, search).
- **Web API**: librespot's client ID is rate-limited (429). Since the user needs the developer
  dashboard for the Soloist key anyway, an own Client ID (same dashboard, Personal tier) is the
  path for library and search.

## Consequences

- **No downloads**: Soloist has no download feature; storing its streams would mean bypassing
  its protection. Offline *playing* of already-played songs from Soloist's own cache is
  planned (Stage 5), if Soloist plays cached songs without network — tested in Stage 2.
- Setup gets longer (key, pairing), done once; engine update every ≤ 90 days.
- Depends on Spotify keeping Soloist available and its terms; the API key is the user's own.
- Open: Sailjail must allow executing the downloaded binary from the app's data directory and
  mDNS/Connect on the Wi-Fi; to be tested in the rebuilt Stage 2.
