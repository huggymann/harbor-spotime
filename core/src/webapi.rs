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

    /// GET `path` (below /v1) with query pairs; JSON back. One renewal on 401, one wait on a
    /// short 429.
    pub async fn get(&self, path: &str, query: &[(&str, String)]) -> Result<Value, CoreError> {
        let mut renewed = false;
        let mut waited = false;
        loop {
            let access = self.access(false).await?;
            let resp = self
                .http
                .get(format!("{API}{path}"))
                .query(query)
                .bearer_auth(&access)
                .timeout(Duration::from_secs(20))
                .send()
                .await?;
            let status = resp.status().as_u16();
            let retry_after = resp
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse::<u64>().ok());
            let body = resp.bytes().await?;
            match status {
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
}
