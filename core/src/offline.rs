// SPDX-License-Identifier: GPL-3.0-only
//! Offline playing (Stage 5). No audio is stored by Spotime: Soloist keeps played songs in its
//! own cache and plays them without network. Spotime remembers *what* was played here (title,
//! artist, a small cover) so it can offer those songs when the phone is offline, plays such a
//! list song after song itself (Soloist has no list without the network), and keeps the
//! settings: cache size and "on mobile data only songs played here".

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::error::CoreError;
use crate::soloist::Track;

/// Soloist's cache sizes offered in Settings (MB). Soloist accepts 0 or ≥ 100.
pub const CACHE_SIZES: [u32; 5] = [1024, 2048, 4096, 8192, 16384];
pub const DEFAULT_CACHE_MB: u32 = 4096;
/// The played list keeps the most recent songs only.
const HISTORY_MAX: usize = 1000;
/// A song counts as played to the end from this share of its length.
const COMPLETE_SHARE: f64 = 0.9;

// ---- settings ---------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub cache_mb: u32,
    /// On mobile data, offline mode switches itself on.
    pub data_saver: bool,
    /// Offline mode: only songs played to the end on this phone start, on any network.
    pub offline_mode: bool,
    /// The engine was signed in at least once: without network, Spotime opens anyway.
    pub signed_in_before: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            cache_mb: DEFAULT_CACHE_MB,
            data_saver: false,
            offline_mode: false,
            signed_in_before: false,
        }
    }
}

impl Settings {
    pub fn load(path: &Path) -> Settings {
        std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice::<Settings>(&b).ok())
            .map(|mut s| {
                if !CACHE_SIZES.contains(&s.cache_mb) {
                    s.cache_mb = DEFAULT_CACHE_MB;
                }
                s
            })
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) {
        write_json(path, &json!(self));
    }

    pub fn to_json(&self) -> Value {
        json!({
            "cacheMb": self.cache_mb,
            "cacheSizes": CACHE_SIZES,
            "dataSaver": self.data_saver,
            "offlineMode": self.offline_mode,
        })
    }
}

/// Writes through a temporary file, so a crash never leaves half a file.
fn write_json(path: &Path, value: &Value) {
    let tmp = path.with_extension("tmp");
    let ok = serde_json::to_vec(value)
        .ok()
        .map(|b| std::fs::write(&tmp, b).is_ok() && std::fs::rename(&tmp, path).is_ok())
        .unwrap_or(false);
    if !ok {
        log::warn!("offline: could not save {}", file_name(path));
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

// ---- played on this phone ---------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub uri: String,
    pub title: String,
    pub artists: String,
    #[serde(default)]
    pub album: String,
    /// Remote cover (Spotify's CDN) and its saved copy, if any.
    #[serde(default)]
    pub image: String,
    #[serde(default)]
    pub image_file: Option<String>,
    #[serde(default)]
    pub duration_ms: u64,
    /// Seconds since 1970.
    pub played_at: u64,
    /// Played to (nearly) the end: most likely in Soloist's cache in full.
    #[serde(default)]
    pub complete: bool,
}

#[derive(Debug, Default)]
pub struct History {
    pub entries: Vec<Entry>,
    dirty: bool,
}

impl History {
    pub fn load(path: &Path) -> History {
        let entries = std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice::<Vec<Entry>>(&b).ok())
            .unwrap_or_default();
        History {
            entries,
            dirty: false,
        }
    }

    pub fn save(&mut self, path: &Path) {
        if self.dirty {
            write_json(path, &json!(self.entries));
            self.dirty = false;
        }
    }

    /// A song started: to the top of the list (its "complete" mark is kept).
    pub fn played(&mut self, track: &Track, now: u64) {
        if !track.uri.starts_with("spotify:track:") {
            return;
        }
        let old = self
            .entries
            .iter()
            .position(|e| e.uri == track.uri)
            .map(|i| self.entries.remove(i));
        let image_file = old.as_ref().and_then(|o| {
            if o.image == track.image {
                o.image_file.clone()
            } else {
                None
            }
        });
        self.entries.insert(
            0,
            Entry {
                uri: track.uri.clone(),
                title: track.name.clone(),
                artists: track.artists.clone(),
                album: track.album.clone(),
                image: track.image.clone(),
                image_file,
                duration_ms: track.duration_ms,
                played_at: now,
                complete: old.map(|o| o.complete).unwrap_or(false),
            },
        );
        self.entries.truncate(HISTORY_MAX);
        self.dirty = true;
    }

    /// The playing song reached `position_ms`: marks it complete near its end.
    pub fn progress(&mut self, uri: &str, position_ms: u64, duration_ms: u64) {
        if duration_ms == 0 || (position_ms as f64) < duration_ms as f64 * COMPLETE_SHARE {
            return;
        }
        if let Some(e) = self.entries.iter_mut().find(|e| e.uri == uri) {
            if !e.complete {
                e.complete = true;
                self.dirty = true;
            }
        }
    }

    pub fn set_image_file(&mut self, uri: &str, file: &Path) {
        if let Some(e) = self.entries.iter_mut().find(|e| e.uri == uri) {
            e.image_file = Some(file.to_string_lossy().into_owned());
            self.dirty = true;
        }
    }

    /// For each URI whether it was played to the end here (likely available offline).
    pub fn status(&self, uris: &[String]) -> Vec<bool> {
        uris.iter().map(|u| self.is_complete(u)).collect()
    }

    pub fn is_complete(&self, uri: &str) -> bool {
        self.entries.iter().any(|e| e.uri == uri && e.complete)
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.dirty = true;
    }

    /// The list for the UI, in the shape of a library page.
    pub fn page(&self, only_complete: bool) -> Value {
        let items: Vec<Value> = self
            .entries
            .iter()
            .filter(|e| !only_complete || e.complete)
            .map(|e| {
                let image = match &e.image_file {
                    Some(f) if Path::new(f).is_file() => format!("file://{f}"),
                    _ => e.image.clone(),
                };
                json!({
                    "kind": "track",
                    "uri": e.uri,
                    "title": e.title,
                    "subtitle": e.artists,
                    "album": e.album,
                    "image": image,
                    "durationMs": e.duration_ms,
                    "complete": e.complete,
                })
            })
            .collect();
        json!({ "items": items, "total": items.len(), "offset": 0, "next": null })
    }
}

// ---- covers -------------------------------------------------------------------------------------

/// Where a cover URL is saved, if it is on Spotify's image CDN.
pub fn cover_file(dir: &Path, url: &str) -> Option<PathBuf> {
    let host = url::Url::parse(url).ok()?.host_str()?.to_owned();
    let spotify =
        host == "i.scdn.co" || host.ends_with(".scdn.co") || host.ends_with(".spotifycdn.com");
    if !spotify {
        return None;
    }
    let hash = Sha256::digest(url.as_bytes());
    let name: String = hash[..12].iter().map(|b| format!("{b:02x}")).collect();
    Some(dir.join(format!("{name}.jpg")))
}

/// Downloads a cover (a few dozen KB) unless it is there already.
pub async fn fetch_cover(http: &reqwest::Client, url: &str, file: &Path) -> Result<(), CoreError> {
    if file.is_file() {
        return Ok(());
    }
    let resp = http
        .get(url)
        .timeout(std::time::Duration::from_secs(20))
        .send()
        .await?;
    if !resp.status().is_success() {
        return Err(CoreError::new("http", "cover not available"));
    }
    let bytes = resp.bytes().await?;
    if bytes.len() > 2 * 1024 * 1024 {
        return Err(CoreError::new("badResponse", "cover too large"));
    }
    let io = |e: std::io::Error| CoreError::new("io", e.to_string());
    if let Some(dir) = file.parent() {
        tokio::fs::create_dir_all(dir).await.map_err(io)?;
    }
    let tmp = file.with_extension("tmp");
    tokio::fs::write(&tmp, &bytes).await.map_err(io)?;
    tokio::fs::rename(&tmp, file).await.map_err(io)?;
    Ok(())
}

// ---- a list Spotime plays itself ------------------------------------------------------------------

/// Songs played one after another by Spotime (offline, Soloist has no list of its own).
#[derive(Debug, Clone, PartialEq)]
pub struct LocalList {
    pub uris: Vec<String>,
    pub index: usize,
    /// The next song was asked for; no second advance until a song change arrives.
    pub waiting: bool,
}

impl LocalList {
    pub fn current(&self) -> Option<&str> {
        self.uris.get(self.index).map(String::as_str)
    }

    /// The next song, or None at the end.
    pub fn advance(&mut self) -> Option<&str> {
        if self.index + 1 < self.uris.len() {
            self.index += 1;
            self.current()
        } else {
            None
        }
    }

    pub fn back(&mut self) -> Option<&str> {
        self.index = self.index.saturating_sub(1);
        self.current()
    }

    /// Follows a song change: true if the song belongs to the list (index moved to it).
    pub fn follow(&mut self, uri: &str) -> bool {
        match self.uris.iter().position(|u| u == uri) {
            Some(i) => {
                self.index = i;
                self.waiting = false;
                true
            }
            None => false,
        }
    }
}

// ---- sizes --------------------------------------------------------------------------------------

/// Bytes below `dir` (files only; links are not followed).
pub fn dir_size(dir: &Path) -> u64 {
    let mut total = 0;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(list) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in list.flatten() {
            match e.file_type() {
                Ok(t) if t.is_dir() => stack.push(e.path()),
                Ok(t) if t.is_file() => total += e.metadata().map(|m| m.len()).unwrap_or(0),
                _ => {}
            }
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(uri: &str) -> Track {
        Track {
            uri: uri.into(),
            name: "Song".into(),
            artists: "Artist".into(),
            album: "Album".into(),
            image: "https://i.scdn.co/image/abc".into(),
            duration_ms: 200_000,
        }
    }

    #[test]
    fn history_order_and_completion() {
        let mut h = History::default();
        h.played(&track("spotify:track:a"), 1);
        h.played(&track("spotify:track:b"), 2);
        h.progress("spotify:track:a", 150_000, 200_000);
        assert!(!h.is_complete("spotify:track:a"));
        h.progress("spotify:track:a", 185_000, 200_000);
        assert!(h.is_complete("spotify:track:a"));
        // Played again: to the top, still complete.
        h.played(&track("spotify:track:a"), 3);
        assert_eq!(h.entries[0].uri, "spotify:track:a");
        assert!(h.entries[0].complete);
        assert_eq!(h.entries.len(), 2);
        // Episodes are not kept.
        h.played(&track("spotify:episode:e"), 4);
        assert_eq!(h.entries.len(), 2);
        let page = h.page(true);
        assert_eq!(page["items"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn settings_round_trip() {
        let dir = std::env::temp_dir().join(format!("spotime-settings-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        assert_eq!(Settings::load(&path), Settings::default());
        let s = Settings {
            cache_mb: 8192,
            data_saver: true,
            offline_mode: true,
            signed_in_before: true,
        };
        s.save(&path);
        assert_eq!(Settings::load(&path), s);
        std::fs::write(&path, br#"{"cacheMb":5}"#).unwrap();
        assert_eq!(Settings::load(&path).cache_mb, DEFAULT_CACHE_MB);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn covers_only_from_spotify() {
        let dir = Path::new("/c");
        assert!(cover_file(dir, "https://i.scdn.co/image/ab67").is_some());
        assert!(cover_file(dir, "https://example.com/x.jpg").is_none());
        assert_eq!(
            cover_file(dir, "https://i.scdn.co/image/ab67"),
            cover_file(dir, "https://i.scdn.co/image/ab67")
        );
    }

    #[test]
    fn local_list() {
        let mut l = LocalList {
            uris: vec!["a".into(), "b".into(), "c".into()],
            index: 0,
            waiting: false,
        };
        assert_eq!(l.advance(), Some("b"));
        assert!(l.follow("c"));
        assert_eq!(l.advance(), None);
        assert_eq!(l.back(), Some("b"));
        assert!(!l.follow("x"));
    }
}
