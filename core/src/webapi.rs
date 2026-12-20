// SPDX-License-Identifier: GPL-3.0-only
//! Spotify Web API client (api.spotify.com) with the user's own Client ID: profile, search
//! (Stage 3a), library pages later. Tokens renew themselves; a renewed refresh token is handed
//! to `on_refresh` so the app can store it.

use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{json, Value};
use tokio::sync::Mutex;

use crate::auth::{self, Tokens};
use crate::error::CoreError;

const API: &str = "https://api.spotify.com/v1";
/// Personal-tier apps get at most 10 results per search page (Feb 2026 change).
pub const SEARCH_LIMIT: u32 = 10;

/// The profile as the UI gets it.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct User {
    pub id: String,
    pub name: String,
    pub image: String,
}

pub(crate) fn api_error(status: u16, body: &[u8]) -> CoreError {
    let text = String::from_utf8_lossy(body);
    match status {
        401 => CoreError::new("unauthorized", "access token rejected"),
        // Personal-tier apps only admit the owner and the users added in the dashboard.
        403 if text.contains("not registered") || text.contains("User not") => CoreError::new(
            "notAllowlisted",
            "account not added to the app's user list in the Developer Dashboard",
        ),
        403 => CoreError::new("forbidden", "Spotify refused the request"),
        404 => CoreError::new("notFound", "not found"),
        429 => CoreError::new("rateLimited", "too many requests"),
        _ => CoreError::new("http", format!("Web API answered {status}")),
    }
}

/// The image closest to `want` pixels wide (Spotify lists several sizes).
fn image(images: &Value, want: i64) -> String {
    images
        .as_array()
        .and_then(|list| {
            list.iter()
                .filter(|i| i["url"].is_string())
                .min_by_key(|i| (i["width"].as_i64().unwrap_or(want) - want).abs())
        })
        .and_then(|i| i["url"].as_str())
        .unwrap_or("")
        .to_owned()
}

fn names(list: &Value) -> String {
    list.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| x["name"].as_str())
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default()
}

pub(crate) fn parse_me(v: &Value) -> Result<User, CoreError> {
    let id = v["id"]
        .as_str()
        .ok_or_else(|| CoreError::new("badResponse", "unexpected profile answer"))?;
    Ok(User {
        id: id.to_owned(),
        name: v["display_name"]
            .as_str()
            .filter(|n| !n.is_empty())
            .unwrap_or(id)
            .to_owned(),
        image: image(&v["images"], 300),
    })
}

/// One row for the UI: track, album, artist or playlist.
pub(crate) fn item(kind: &str, v: &Value) -> Option<Value> {
    let uri = v["uri"].as_str()?;
    let name = v["name"].as_str().unwrap_or("");
    let (subtitle, image_url) = match kind {
        "track" => (names(&v["artists"]), image(&v["album"]["images"], 300)),
        "album" => (names(&v["artists"]), image(&v["images"], 300)),
        "artist" => (String::new(), image(&v["images"], 300)),
        "playlist" => (
            v["owner"]["display_name"].as_str().unwrap_or("").to_owned(),
            image(&v["images"], 300),
        ),
        "episode" => (
            v["show"]["name"].as_str().unwrap_or("").to_owned(),
            image(&v["images"], 300),
        ),
        _ => return None,
    };
    Some(json!({
        "kind": kind,
        "uri": uri,
        "title": name,
        "subtitle": subtitle,
        "image": image_url,
        "album": if kind == "track" { v["album"]["name"].clone() } else { Value::Null },
        "durationMs": v["duration_ms"].as_u64(),
    }))
}

/// `GET /search` answer → `{tracks: [...], albums: [...], artists: [...], playlists: [...]}`
/// (playlists may contain `null` entries; they are skipped).
pub(crate) fn parse_search(v: &Value) -> Value {
    let mut out = serde_json::Map::new();
    for (key, kind) in [
        ("tracks", "track"),
        ("albums", "album"),
        ("artists", "artist"),
        ("playlists", "playlist"),
    ] {
        let section = &v[key];
        if section.is_null() {
            continue;
        }
        let items: Vec<Value> = section["items"]
            .as_array()
            .map(|a| a.iter().filter_map(|x| item(kind, x)).collect())
            .unwrap_or_default();
        out.insert(
            key.to_owned(),
            json!({ "items": items, "total": section["total"].as_u64().unwrap_or(0) }),
        );
    }
    Value::Object(out)
}

struct Session {
    tokens: Tokens,
}

/// Shared by the request tasks; renews the access token when needed.
#[derive(Clone)]
pub struct WebApi {
    http: reqwest::Client,
    client_id: String,
    session: Arc<Mutex<Session>>,
    on_refresh: Arc<dyn Fn(String) + Send + Sync>,
}

impl WebApi {
    pub fn new(
        http: reqwest::Client,
        client_id: String,
        tokens: Tokens,
        on_refresh: impl Fn(String) + Send + Sync + 'static,
    ) -> WebApi {
        WebApi {
            http,
            client_id,
            session: Arc::new(Mutex::new(Session { tokens })),
            on_refresh: Arc::new(on_refresh),
        }
    }

    /// A valid access token, renewed if it expired (or `force`).
    async fn access(&self, force: bool) -> Result<String, CoreError> {
        let mut s = self.session.lock().await;
        if force || Instant::now() >= s.tokens.expires_at {
            let refresh = s
                .tokens
                .refresh
                .clone()
                .ok_or_else(|| CoreError::new("invalidGrant", "no refresh token"))?;
            let fresh = auth::refresh(&self.http, &self.client_id, &refresh).await?;
            if fresh.refresh.as_deref() != Some(refresh.as_str()) {
                if let Some(r) = &fresh.refresh {
                    (self.on_refresh)(r.clone());
                }
            }
            s.tokens = fresh;
        }
        Ok(s.tokens.access.clone())
    }

    /// GET `path` (below /v1) with query pairs; JSON back.
    pub async fn get(&self, path: &str, query: &[(&str, String)]) -> Result<Value, CoreError> {
        self.request(reqwest::Method::GET, path, query, None).await
    }

    /// Any method; JSON back (`null` for an empty answer). One renewal on 401, one wait on a
    /// short 429.
    async fn request(
        &self,
        method: reqwest::Method,
        path: &str,
        query: &[(&str, String)],
        body: Option<&Value>,
    ) -> Result<Value, CoreError> {
        let mut renewed = false;
        let mut waited = false;
        loop {
            let access = self.access(false).await?;
            let mut req = self
                .http
                .request(method.clone(), format!("{API}{path}"))
                .query(query)
                .bearer_auth(&access)
                .timeout(Duration::from_secs(20));
            req = match body {
                Some(b) => req.json(b),
                // Spotify wants a length on bodiless PUT/DELETE.
                None if method != reqwest::Method::GET => req.header("content-length", "0"),
                None => req,
            };
            let resp = req.send().await?;
            let status = resp.status().as_u16();
            let retry_after = resp
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse::<u64>().ok());
            let body = resp.bytes().await?;
            match status {
                200..=299 if body.iter().all(u8::is_ascii_whitespace) => return Ok(Value::Null),
                200..=299 => {
                    return serde_json::from_slice(&body)
                        .map_err(|_| CoreError::new("badResponse", "unexpected answer"))
                }
                401 if !renewed => {
                    renewed = true;
                    self.access(true).await?;
                }
                429 if !waited && retry_after.unwrap_or(99) <= 5 => {
                    waited = true;
                    tokio::time::sleep(Duration::from_secs(retry_after.unwrap_or(1))).await;
                }
                _ => {
                    let mut e = api_error(status, &body);
                    if let (429, Some(s)) = (status, retry_after) {
                        e.message = format!("too many requests; try again in {s} s");
                    }
                    return Err(e);
                }
            }
        }
    }

    pub async fn me(&self) -> Result<User, CoreError> {
        parse_me(&self.get("/me", &[]).await?)
    }

    pub async fn search(&self, q: &str, types: &str, offset: u32) -> Result<Value, CoreError> {
        let v = self
            .get(
                "/search",
                &[
                    ("q", q.to_owned()),
                    ("type", types.to_owned()),
                    ("limit", SEARCH_LIMIT.to_string()),
                    ("offset", offset.to_string()),
                ],
            )
            .await?;
        Ok(parse_search(&v))
    }

    /// One page of the user's library: `playlists`, `albums`, `tracks` (liked songs) or
    /// `recent` (recently played, one page only).
    pub async fn library(&self, section: &str, offset: u32) -> Result<Value, CoreError> {
        let page = |path: &'static str| {
            let q = [("limit", PAGE.to_string()), ("offset", offset.to_string())];
            async move { self.get(path, &q).await }
        };
        Ok(match section {
            "playlists" => parse_page(&page("/me/playlists").await?, offset, |e| {
                item("playlist", e)
            }),
            "albums" => parse_page(&page("/me/albums").await?, offset, |e| {
                item("album", &e["album"])
            }),
            "tracks" => parse_page(&page("/me/tracks").await?, offset, |e| {
                item("track", &e["track"])
            }),
            "recent" => {
                let v = self
                    .get("/me/player/recently-played", &[("limit", PAGE.to_string())])
                    .await?;
                parse_recent(&v)
            }
            _ => return Err(CoreError::new("badRequest", "unknown library section")),
        })
    }

    /// A playlist: header and the first page on `offset` 0, else just the next page. Spotify
    /// lists the songs of the user's own playlists only; others come back without items.
    pub async fn playlist(&self, id: &str, offset: u32) -> Result<Value, CoreError> {
        if offset == 0 {
            let v = self.get(&format!("/playlists/{id}"), &[]).await?;
            return Ok(parse_playlist(&v));
        }
        let v = self
            .get(
                &format!("/playlists/{id}/items"),
                &[
                    ("limit", PAGE.to_string()),
                    ("offset", offset.to_string()),
                    ("additional_types", "track,episode".to_owned()),
                ],
            )
            .await?;
        Ok(parse_page(&v, offset, playlist_entry))
    }

    /// An album: header and tracks (album tracks carry no cover; the album's is used).
    pub async fn album(&self, id: &str, offset: u32) -> Result<Value, CoreError> {
        let album = self.get(&format!("/albums/{id}"), &[]).await?;
        let cover = image(&album["images"], 300);
        let tracks = if offset == 0 {
            album["tracks"].clone()
        } else {
            self.get(
                &format!("/albums/{id}/tracks"),
                &[("limit", PAGE.to_string()), ("offset", offset.to_string())],
            )
            .await?
        };
        let mut out = parse_page(&tracks, offset, |t| {
            let mut row = item("track", t)?;
            row["image"] = json!(cover);
            row["album"] = album["name"].clone();
            Some(row)
        });
        out["header"] = item("album", &album).unwrap_or(Value::Null);
        Ok(out)
    }

    /// An artist: header and albums/singles (Spotify no longer offers top tracks).
    pub async fn artist(&self, id: &str, offset: u32) -> Result<Value, CoreError> {
        let albums = self
            .get(
                &format!("/artists/{id}/albums"),
                &[
                    ("include_groups", "album,single".to_owned()),
                    ("limit", ARTIST_PAGE.to_string()),
                    ("offset", offset.to_string()),
                ],
            )
            .await?;
        let mut out = parse_page(&albums, offset, |a| item("album", a));
        if offset == 0 {
            let artist = self.get(&format!("/artists/{id}"), &[]).await?;
            out["header"] = item("artist", &artist).unwrap_or(Value::Null);
        }
        Ok(out)
    }

    /// Whether each URI is in the user's library (liked songs, saved albums …).
    pub async fn contains(&self, uris: &[String]) -> Result<Value, CoreError> {
        // At most 40 URIs per call.
        let mut saved = Vec::with_capacity(uris.len());
        for chunk in uris.chunks(40) {
            let v = self
                .get("/me/library/contains", &[("uris", chunk.join(","))])
                .await?;
            let flags = v.as_array().cloned().unwrap_or_default();
            saved.extend((0..chunk.len()).map(|i| flags.get(i).cloned().unwrap_or(json!(false))));
        }
        Ok(json!({ "uris": uris, "saved": saved }))
    }

    /// Adds a URI to the library or removes it.
    pub async fn save(&self, uri: &str, saved: bool) -> Result<Value, CoreError> {
        let method = if saved {
            reqwest::Method::PUT
        } else {
            reqwest::Method::DELETE
        };
        self.request(method, "/me/library", &[("uris", uri.to_owned())], None)
            .await?;
        Ok(json!({ "uri": uri, "saved": saved }))
    }

    /// The user's Spotify Connect devices (phones, computers, speakers …).
    pub async fn devices(&self) -> Result<Value, CoreError> {
        Ok(parse_devices(&self.get("/me/player/devices", &[]).await?))
    }

    /// Moves playback to another device; it keeps playing there.
    pub async fn transfer(&self, device_id: &str) -> Result<Value, CoreError> {
        self.request(
            reqwest::Method::PUT,
            "/me/player",
            &[],
            Some(&json!({ "device_ids": [device_id], "play": true })),
        )
        .await?;
        Ok(json!({ "transferred": device_id }))
    }

    /// Starts playback on the Connect device called `device` (Spotime's engine): a context
    /// (album, playlist, artist) or a list of track URIs, optionally from `offset_uri`.
    pub async fn play_on(
        &self,
        device: &str,
        context: Option<&str>,
        uris: &[String],
        offset_uri: Option<&str>,
    ) -> Result<Value, CoreError> {
        let devices = self.get("/me/player/devices", &[]).await?;
        let id = find_device(&devices, device)
            .ok_or_else(|| CoreError::new("deviceNotFound", "engine not listed as a device"))?;
        let mut body = json!({});
        match context {
            Some(c) => body["context_uri"] = json!(c),
            None => body["uris"] = json!(uris),
        }
        if let Some(o) = offset_uri {
            body["offset"] = json!({ "uri": o });
        }
        self.request(
            reqwest::Method::PUT,
            "/me/player/play",
            &[("device_id", id)],
            Some(&body),
        )
        .await?;
        Ok(json!({ "started": true }))
    }
}

/// `GET /me/player/devices` → `[{id, name, type, active, volume, restricted}]`.
pub(crate) fn parse_devices(v: &Value) -> Value {
    let list: Vec<Value> = v["devices"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|d| d["id"].is_string())
                .map(|d| {
                    json!({
                        "id": d["id"],
                        "name": d["name"].as_str().unwrap_or(""),
                        "type": d["type"].as_str().unwrap_or("Unknown"),
                        "active": d["is_active"].as_bool().unwrap_or(false),
                        "volume": d["volume_percent"],
                        "restricted": d["is_restricted"].as_bool().unwrap_or(false),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    json!({ "devices": list })
}

/// Library and list pages.
const PAGE: u32 = 50;
const ARTIST_PAGE: u32 = 20;

/// A Spotify paging object → `{items, total, offset, next}` (`next`: offset of the next page,
/// or null).
fn parse_page(v: &Value, offset: u32, row: impl Fn(&Value) -> Option<Value>) -> Value {
    let raw = v["items"].as_array().cloned().unwrap_or_default();
    let items: Vec<Value> = raw.iter().filter_map(&row).collect();
    let total = v["total"].as_u64().unwrap_or(0);
    let end = u64::from(offset) + raw.len() as u64;
    let next = if !raw.is_empty() && (end < total || (total == 0 && !v["next"].is_null())) {
        json!(end)
    } else {
        Value::Null
    };
    json!({ "items": items, "total": total, "offset": offset, "next": next })
}

/// A playlist entry: the track is under `item` since Feb 2026 (`track` before).
fn playlist_entry(e: &Value) -> Option<Value> {
    let t = if e["item"].is_object() {
        &e["item"]
    } else {
        &e["track"]
    };
    let kind = t["type"].as_str().unwrap_or("track");
    item(kind, t)
}

pub(crate) fn parse_playlist(v: &Value) -> Value {
    let page = if v["items"].is_object() {
        &v["items"]
    } else {
        &v["tracks"]
    };
    let mut out = parse_page(page, 0, playlist_entry);
    out["header"] = item("playlist", v).unwrap_or(Value::Null);
    // Songs of playlists the user does not own are withheld (still playable as a whole).
    out["itemsHidden"] = json!(!page["items"].is_array());
    out
}

/// Recently played: newest first, each song once.
pub(crate) fn parse_recent(v: &Value) -> Value {
    let mut seen = std::collections::HashSet::new();
    let items: Vec<Value> = v["items"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|e| item("track", &e["track"]))
                .filter(|row| seen.insert(row["uri"].as_str().unwrap_or("").to_owned()))
                .collect()
        })
        .unwrap_or_default();
    json!({ "items": items, "total": items.len(), "offset": 0, "next": null })
}

/// The id of the device named `name`, preferring the active one.
pub(crate) fn find_device(v: &Value, name: &str) -> Option<String> {
    let list = v["devices"].as_array()?;
    let mut ours = list.iter().filter(|d| d["name"].as_str() == Some(name));
    let all: Vec<&Value> = ours.by_ref().collect();
    all.iter()
        .find(|d| d["is_active"].as_bool() == Some(true))
        .or_else(|| all.first())
        .and_then(|d| d["id"].as_str())
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile() {
        let u = parse_me(&json!({"id":"u1","display_name":"Ann",
            "images":[{"url":"https://i/big","width":640},{"url":"https://i/mid","width":300}]}))
        .unwrap();
        assert_eq!(u.name, "Ann");
        assert_eq!(u.image, "https://i/mid");
        let bare = parse_me(&json!({"id":"u2","display_name":null})).unwrap();
        assert_eq!(bare.name, "u2");
        assert!(parse_me(&json!({})).is_err());
    }

    #[test]
    fn search_results() {
        let v = json!({
            "tracks": { "total": 100, "items": [{
                "uri": "spotify:track:t", "name": "Song", "duration_ms": 1000,
                "artists": [{"name": "A"}, {"name": "B"}],
                "album": { "name": "Al", "images": [
                    {"url": "https://i/640", "width": 640},
                    {"url": "https://i/300", "width": 300},
                    {"url": "https://i/64", "width": 64}] }
            }]},
            "playlists": { "total": 2, "items": [null, {
                "uri": "spotify:playlist:p", "name": "Mix",
                "owner": { "display_name": "Bob" }, "images": [] }]}
        });
        let r = parse_search(&v);
        let t = &r["tracks"]["items"][0];
        assert_eq!(t["title"], "Song");
        assert_eq!(t["subtitle"], "A, B");
        assert_eq!(t["image"], "https://i/300");
        assert_eq!(t["album"], "Al");
        assert_eq!(r["tracks"]["total"], 100);
        assert_eq!(r["playlists"]["items"].as_array().unwrap().len(), 1);
        assert_eq!(r["playlists"]["items"][0]["subtitle"], "Bob");
        assert!(r.get("albums").is_none());
    }

    #[test]
    fn errors() {
        assert_eq!(
            api_error(403, br#"{"error":{"status":403,"message":"User not registered in the Developer Dashboard"}}"#).kind,
            "notAllowlisted"
        );
        assert_eq!(api_error(401, b"").kind, "unauthorized");
        assert_eq!(api_error(429, b"").kind, "rateLimited");
    }

    #[test]
    fn pages() {
        let v = json!({"items":[{"track":{"uri":"spotify:track:a","name":"A","artists":[{"name":"X"}],
            "album":{"name":"Al","images":[]},"duration_ms":1000}}],"total":3,"next":"…"});
        let p = parse_page(&v, 0, |e| item("track", &e["track"]));
        assert_eq!(p["items"][0]["title"], "A");
        assert_eq!(p["next"], 1);
        let last = parse_page(&v, 2, |e| item("track", &e["track"]));
        assert!(last["next"].is_null());
    }

    #[test]
    fn playlists() {
        let own = parse_playlist(&json!({"uri":"spotify:playlist:p","name":"Mine",
            "owner":{"display_name":"Ann"},"images":[],
            "items":{"items":[{"item":{"type":"track","uri":"spotify:track:a","name":"A",
                "artists":[],"album":{"images":[]}}},{"item":null}],"total":2}}));
        assert_eq!(own["header"]["title"], "Mine");
        assert_eq!(own["items"].as_array().unwrap().len(), 1);
        assert_eq!(own["itemsHidden"], false);
        let other = parse_playlist(&json!({"uri":"spotify:playlist:q","name":"Theirs",
            "owner":{"display_name":"Bob"},"images":[],"items":{"total":50}}));
        assert_eq!(other["itemsHidden"], true);
    }

    #[test]
    fn device_list() {
        let d = parse_devices(&json!({"devices":[
            {"id":"1","name":"Laptop","type":"Computer","is_active":true,"volume_percent":40},
            {"id":null,"name":"Broken"}]}));
        let list = d["devices"].as_array().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0]["active"], true);
        assert_eq!(list[0]["type"], "Computer");
    }

    #[test]
    fn recent_and_devices() {
        let t = json!({"uri":"spotify:track:a","name":"A","artists":[],"album":{"images":[]}});
        let r = parse_recent(&json!({"items":[{"track":t},{"track":t}]}));
        assert_eq!(r["items"].as_array().unwrap().len(), 1);
        let d = json!({"devices":[{"id":"1","name":"Laptop","is_active":true},
            {"id":"2","name":"Spotime","is_active":false},{"id":"3","name":"Spotime","is_active":true}]});
        assert_eq!(find_device(&d, "Spotime").as_deref(), Some("3"));
        assert_eq!(find_device(&d, "Phone"), None);
    }
}
