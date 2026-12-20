# Spotime (harbour-spotime) — standing brief

Unofficial native Sailfish OS client for Spotify **Premium**: browse/search/library, playback
through **Spotify Soloist** (Spotify's official headless engine, downloaded by the app from
Spotify — never redistributed), lock-screen/headset control. No downloads (Soloist has none;
never work around its protection); offline playing only from Soloist's own cache (PLAN Stage 5). Decision: `docs/decisions/0002-playback-engine.md`. Plan and stages:
`docs/PLAN.md`. Built from scratch; `../harbour-threesea` (Threema client) is only a *pattern*
reference for stack, build and UI — do not copy its code (it is AGPL; this repo is GPL-3.0-only).

## Working rules

- Work stage by stage (docs/PLAN.md §4). Each stage ends with an RPM the user installs on their
  **Xperia 10 III (aarch64)** and a short test list. Don't start the next stage unasked.
- Builds only through Docker: `scripts/sdk-build.sh`, `scripts/test-core.sh`. No Rust on the host.
- Never brand as Spotify (no name in the app title, no logo, no green circle with arcs).

## Stack

| Layer | Where |
|---|---|
| Rust core `spotime-core` (tokio current-thread, serde_json): engine download (`engine.rs`), Soloist process + WebSocket control (`soloist.rs`), state (`app.rs`) | `core/` |
| C ABI, JSON requests/events | `core/include/spotime_core.h`, `core/src/ffi.rs` (only module with `unsafe`) |
| Qt 5.6 / C++14 bridge (`Backend`: `send(cmd,args)` → `reply(id,ok,result,error)`, `event(name,data)`) | `bridge/` |
| QML + Sailfish Silica, `qsTrId("spotime-…")` with `//%` English | `qml/`, `translations/` |
| RPM via mb2 in coderus SDK image | `rpm/`, `harbour-spotime.pro`, `scripts/` |

## Protocol

Request `{"id":n,"cmd":"…",…}`; reply `{"event":"reply","id":n,"ok":bool,"result"|"error":{kind,message}}`;
other events `{"event":"name",…}`. New commands go in `core/src/commands.rs`.

## Security rules

- Tokens and the Soloist API key only in Sailfish Secrets; never in plain files, QSettings or
  logs, never on a command line (the key goes to Soloist via `setup-api-key` on stdin; Soloist
  then keeps it and its own sign-in in its data dir inside the app's sandbox — unavoidable).
- Soloist's output names the account and tracks: discarded (debug only: `SPOTIME_ENGINE_LOG=1`).
- Never log tokens, keys, e-mails, Client IDs, user names, or track/playlist names.
- Only Spotify's own hosts; TLS through rustls.

## Platform constraints

Qt 5.6.3, QtQuick 2.6; SFOS ≥ 5.1. Sailjail: `OrganizationName=org.spotime`,
`ApplicationName=harbour-spotime` (must match `main.cpp`); permissions in the `.desktop`.
