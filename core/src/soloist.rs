// SPDX-License-Identifier: GPL-3.0-only
//! Running Soloist: the daemon as a child process, its local WebSocket API (127.0.0.1, port
//! chosen by the OS), and the translation of its events into the player state the UI shows.
//! Soloist's own output names the account and tracks, so it is discarded unless
//! `SPOTIME_ENGINE_LOG=1` is set for debugging.

use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use futures_util::{SinkExt, StreamExt};
use serde::Serialize;
use serde_json::{json, Value};
use tokio::io::AsyncWriteExt;
use tokio::sync::{mpsc, oneshot};
use tokio_tungstenite::tungstenite::Message;

use crate::engine::Paths;
use crate::error::CoreError;

pub const DEVICE_NAME: &str = "Spotime";
/// Exit code of an expired build.
pub const EXIT_EXPIRED: i32 = 10;

/// What the daemon task reports back to the app.
#[derive(Debug)]
pub enum Report {
    /// The WebSocket API is connected.
    Connected,
    /// An event from Soloist.
    Event(Value),
    /// The daemon could not be started or the API not reached.
    Failed(CoreError),
    /// The daemon ended (exit code; None if killed by a signal).
    Exited(Option<i32>),
}

/// A running daemon: send commands, stop it.
pub struct Daemon {
    /// The child's process id once spawned (0 before).
    pid: Arc<AtomicU32>,
    commands: mpsc::UnboundedSender<String>,
    stop: Option<oneshot::Sender<()>>,
}

impl Daemon {
    /// Starts the daemon task; reports arrive through `report`.
    pub fn start(
        paths: Paths,
        api_key: String,
        cache_mb: u32,
        report: impl Fn(Report) + Send + 'static,
    ) -> Daemon {
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
        let (stop_tx, stop_rx) = oneshot::channel();
        let pid = Arc::new(AtomicU32::new(0));
        tokio::spawn(run(
            paths,
            api_key,
            cache_mb,
            cmd_rx,
            stop_rx,
            pid.clone(),
            report,
        ));
        Daemon {
            pid,
            commands: cmd_tx,
            stop: Some(stop_tx),
        }
    }

    /// Sends one command (`{"type":"command","command":…}` plus fields).
    pub fn command(&self, name: &str, fields: Value) {
        let mut msg = json!({ "type": "command", "command": name });
        if let (Some(obj), Value::Object(extra)) = (msg.as_object_mut(), fields) {
            obj.extend(extra);
        }
        let _ = self.commands.send(msg.to_string());
    }

    /// Asks the daemon to end (SIGTERM, then SIGKILL after a grace period).
    pub fn stop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }

    /// The engine's process id while it runs (for the audio resource policy).
    pub fn pid(&self) -> Option<u32> {
        match self.pid.load(Ordering::Relaxed) {
            0 => None,
            pid => Some(pid),
        }
    }

    /// Immediate SIGTERM, for the app's own shutdown (no runtime left to wait in).
    pub fn terminate_now(&mut self) {
        let pid = self.pid.load(Ordering::Relaxed);
        if pid != 0 {
            terminate(pid);
        }
        self.stop();
    }
}

fn terminate(pid: u32) {
    if let Some(pid) = rustix::process::Pid::from_raw(pid as i32) {
        let _ = rustix::process::kill_process(pid, rustix::process::Signal::TERM);
    }
}

async fn run(
    paths: Paths,
    api_key: String,
    cache_mb: u32,
    mut cmd_rx: mpsc::UnboundedReceiver<String>,
    mut stop_rx: oneshot::Receiver<()>,
    pid_slot: Arc<AtomicU32>,
    report: impl Fn(Report),
) {
    if let Err(e) = store_key(&paths, &api_key).await {
        report(Report::Failed(e));
        return;
    }
    let _ = tokio::fs::remove_file(paths.data.join("ws.port")).await;
    let _ = tokio::fs::remove_file(paths.data.join("ws.addr")).await;

    let debug = std::env::var_os("SPOTIME_ENGINE_LOG").is_some();
    let output = || {
        if debug {
            Stdio::inherit()
        } else {
            Stdio::null()
        }
    };
    let mut child = match tokio::process::Command::new(&paths.binary)
        .arg("--device-name")
        .arg(DEVICE_NAME)
        .arg("--data-dir")
        .arg(&paths.data)
        .arg("--cache-dir")
        .arg(&paths.cache)
        .arg("--cache-size")
        .arg(cache_mb.to_string())
        .args(["--initial-volume", "100"])
        .args(["--ws", "127.0.0.1:0"])
        .stdin(Stdio::null())
        .stdout(output())
        .stderr(output())
        .kill_on_drop(true)
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            report(Report::Failed(CoreError::new(
                "engineBroken",
                format!("cannot start the engine: {e}"),
            )));
            return;
        }
    };
    let pid = child.id();
    pid_slot.store(pid.unwrap_or(0), Ordering::Relaxed);
    log::info!("engine: started");

    // Wait for the port file while watching the child.
    let deadline = Instant::now() + Duration::from_secs(30);
    let port = loop {
        if let Some(port) = read_port(&paths.data).await {
            break port;
        }
        tokio::select! {
            status = child.wait() => {
                report(Report::Exited(status.ok().and_then(|s| s.code())));
                return;
            }
            _ = &mut stop_rx => {
                shutdown(&mut child, pid).await;
                report(Report::Exited(Some(0)));
                return;
            }
            _ = tokio::time::sleep(Duration::from_millis(200)) => {}
        }
        if Instant::now() > deadline {
            report(Report::Failed(CoreError::new(
                "engineNoApi",
                "the engine did not open its control port",
            )));
            shutdown(&mut child, pid).await;
            report(Report::Exited(None));
            return;
        }
    };

    let url = format!("ws://127.0.0.1:{port}");
    let ws = match tokio_tungstenite::connect_async(url.as_str()).await {
        Ok((ws, _)) => ws,
        Err(e) => {
            report(Report::Failed(CoreError::new(
                "engineNoApi",
                format!("cannot reach the engine: {e}"),
            )));
            shutdown(&mut child, pid).await;
            report(Report::Exited(None));
            return;
        }
    };
    log::info!("engine: control connected");
    report(Report::Connected);
    let (mut sink, mut stream) = ws.split();
    let mut ws_open = true;
    loop {
        tokio::select! {
            status = child.wait() => {
                let code = status.ok().and_then(|s| s.code());
                log::info!("engine: exited ({code:?})");
                report(Report::Exited(code));
                return;
            }
            _ = &mut stop_rx => {
                let _ = sink.close().await;
                shutdown(&mut child, pid).await;
                report(Report::Exited(Some(0)));
                return;
            }
            msg = stream.next(), if ws_open => match msg {
                Some(Ok(Message::Text(text))) => match serde_json::from_str::<Value>(&text) {
                    Ok(v) => report(Report::Event(v)),
                    Err(_) => log::warn!("engine: unreadable event"),
                },
                Some(Ok(_)) => {}
                Some(Err(_)) | None => {
                    log::warn!("engine: control connection closed");
                    ws_open = false;
                }
            },
            cmd = cmd_rx.recv() => match cmd {
                Some(text) if ws_open => {
                    if sink.send(Message::text(text)).await.is_err() {
                        ws_open = false;
                    }
                }
                Some(_) => {}
                None => {
                    shutdown(&mut child, pid).await;
                    report(Report::Exited(Some(0)));
                    return;
                }
            },
        }
    }
}

/// `soloist setup-api-key` reads the key from stdin and keeps it in the data directory
/// (inside the app's sandbox): it never appears on a command line.
async fn store_key(paths: &Paths, api_key: &str) -> Result<(), CoreError> {
    let io = |e: std::io::Error| CoreError::new("engineBroken", format!("engine setup: {e}"));
    tokio::fs::create_dir_all(&paths.data).await.map_err(io)?;
    tokio::fs::create_dir_all(&paths.cache).await.map_err(io)?;
    let mut child = tokio::process::Command::new(&paths.binary)
        .arg("setup-api-key")
        .arg("--data-dir")
        .arg(&paths.data)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(io)?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(format!("{}\n", api_key.trim()).as_bytes())
            .await
            .map_err(io)?;
    }
    let status = tokio::time::timeout(Duration::from_secs(20), child.wait())
        .await
        .map_err(|_| CoreError::new("engineBroken", "engine key setup did not finish"))?
        .map_err(io)?;
    if status.code() == Some(EXIT_EXPIRED) {
        return Err(CoreError::new("engineExpired", "the engine build expired"));
    }
    if !status.success() {
        return Err(CoreError::new(
            "badKey",
            "the engine did not accept the key",
        ));
    }
    Ok(())
}

async fn read_port(data: &Path) -> Option<u16> {
    let text = tokio::fs::read_to_string(data.join("ws.port")).await.ok()?;
    text.trim().parse().ok().filter(|p| *p != 0)
}

async fn shutdown(child: &mut tokio::process::Child, pid: Option<u32>) {
    if let Some(pid) = pid {
        terminate(pid);
    }
    if tokio::time::timeout(Duration::from_secs(4), child.wait())
        .await
        .is_err()
    {
        log::warn!("engine: did not stop, killing it");
        let _ = child.kill().await;
    }
}

// ---- links --------------------------------------------------------------------------------

/// A playable URI from a share link (`https://open.spotify.com/track/<id>?si=…`, also with an
/// `intl-xx/` part) or a URI (`spotify:album:<id>`): tracks, albums, playlists, episodes.
pub fn parse_link(input: &str) -> Result<String, CoreError> {
    let (kind, id) = split_link(input)?;
    if matches!(kind.as_str(), "track" | "album" | "playlist" | "episode") {
        Ok(format!("spotify:{kind}:{id}"))
    } else {
        Err(CoreError::new(
            "badLink",
            "not a song, album or playlist link",
        ))
    }
}

/// `(kind, id)` of any Spotify link or URI with a well-formed id (artists included).
pub fn split_link(input: &str) -> Result<(String, String), CoreError> {
    let bad = || CoreError::new("badLink", "not a song, album or playlist link");
    let input = input.trim();
    let (kind, id) = if let Some(rest) = input.strip_prefix("spotify:") {
        let mut parts = rest.split(':');
        match (parts.next(), parts.next(), parts.next()) {
            (Some(k), Some(i), None) => (k.to_owned(), i.to_owned()),
            _ => return Err(bad()),
        }
    } else {
        let url = url::Url::parse(input).map_err(|_| bad())?;
        if url.host_str() != Some("open.spotify.com") {
            return Err(bad());
        }
        let parts: Vec<&str> = url
            .path_segments()
            .map(|s| {
                s.filter(|p| !p.is_empty() && !p.starts_with("intl-"))
                    .collect()
            })
            .unwrap_or_default();
        match parts.as_slice() {
            [k, i] => ((*k).to_owned(), (*i).to_owned()),
            _ => return Err(bad()),
        }
    };
    let known = matches!(
        kind.as_str(),
        "track" | "album" | "playlist" | "episode" | "artist"
    );
    let id_ok = id.len() == 22 && id.bytes().all(|b| b.is_ascii_alphanumeric());
    if known && id_ok {
        Ok((kind, id))
    } else {
        Err(bad())
    }
}

// ---- player state from events -------------------------------------------------------------

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub uri: String,
    pub name: String,
    pub artists: String,
    pub album: String,
    pub image: String,
    pub duration_ms: u64,
}

fn name_of(entity: &Value) -> String {
    entity["decorations"]["identity"]["name"]
        .as_str()
        .unwrap_or("")
        .to_owned()
}

/// Soloist's entity object → what the UI shows.
pub fn track_from(entity: &Value) -> Option<Track> {
    let uri = entity["uri"].as_str().unwrap_or("");
    if uri.is_empty() {
        return None;
    }
    let deco = &entity["decorations"];
    let artists = deco["creators"]
        .as_array()
        .map(|c| {
            c.iter()
                .map(|x| name_of(&x["entity"]))
                .filter(|n| !n.is_empty())
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default();
    let covers = deco["visual_identity"]["cover"].as_array();
    let image = ["large", "xlarge", "default", "small"]
        .iter()
        .find_map(|size| {
            covers?
                .iter()
                .find(|c| c["size"] == *size)
                .and_then(|c| c["url"].as_str())
        })
        .unwrap_or("")
        .to_owned();
    Some(Track {
        uri: uri.to_owned(),
        name: name_of(entity),
        artists,
        album: name_of(&deco["parent"]["entity"]),
        image,
        duration_ms: deco["playback"]["duration_ms"].as_u64().unwrap_or(0),
    })
}

/// Everything the engine told us, kept current by `apply`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct State {
    pub logged_in: bool,
    pub active: bool,
    /// "idle", "playing", "paused", "buffering"
    pub status: String,
    pub track: Option<Track>,
    pub position_ms: u64,
    /// Soloist's clock reading for `position_ms`.
    pub timestamp_ms: u64,
    pub speed: f64,
    pub volume: u64,
    pub shuffle: bool,
    pub repeat: String,
    pub error: Option<CoreError>,
    /// The last `queue_changed`: `{previous: [row], upcoming: [row]}`.
    pub queue: Value,
}

/// One queue entry for the UI: `{uri, title, subtitle, image, source}` (source: context,
/// queue or autoplay).
fn queue_rows(list: &Value) -> Vec<Value> {
    list.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|e| {
                    let t = track_from(&e["item"])?;
                    Some(json!({
                        "uri": t.uri,
                        "title": t.name,
                        "subtitle": t.artists,
                        "image": t.image,
                        "source": e["source"].as_str().unwrap_or("context"),
                    }))
                })
                .collect()
        })
        .unwrap_or_default()
}

impl State {
    /// Applies one event; true if the auth part (logged in) changed.
    pub fn apply(&mut self, event: &Value) -> bool {
        let before = self.logged_in;
        match event["type"].as_str().unwrap_or("") {
            "auth_state" => {
                self.logged_in = event["logged_in"].as_bool().unwrap_or(false);
                self.active = event["is_active"].as_bool().unwrap_or(false);
                if !self.logged_in {
                    *self = State::default();
                }
            }
            "playback_state" => {
                self.status = event["status"].as_str().unwrap_or("idle").to_owned();
                self.track = track_from(&event["item"]);
                self.position(&event["position"]);
                self.volume = event["volume"].as_u64().unwrap_or(self.volume);
                self.active = event["is_active"].as_bool().unwrap_or(self.active);
                self.options(&event["options"]);
            }
            "track_changed" => self.track = track_from(&event["item"]),
            "playback_changed" => {
                self.status = event["status"].as_str().unwrap_or("idle").to_owned();
                if self.status == "playing" {
                    self.error = None;
                }
            }
            "position_sync" => self.position(&event["position"]),
            "volume_changed" => self.volume = event["volume"].as_u64().unwrap_or(self.volume),
            "device_changed" => self.active = event["is_active"].as_bool().unwrap_or(false),
            "options_changed" => self.options(&event["options"]),
            "queue_changed" => {
                self.queue = json!({
                    "previous": queue_rows(&event["previous"]),
                    "upcoming": queue_rows(&event["upcoming"]),
                })
            }
            "error" => {
                let message = event["message"].as_str().unwrap_or("").to_owned();
                self.error = Some(CoreError::new("engineError", message));
            }
            _ => {}
        }
        before != self.logged_in
    }

    fn position(&mut self, p: &Value) {
        self.position_ms = p["position_ms"].as_u64().unwrap_or(0);
        self.timestamp_ms = p["timestamp_ms"].as_u64().unwrap_or(0);
        self.speed = p["speed"].as_f64().unwrap_or(0.0);
    }

    fn options(&mut self, o: &Value) {
        if let Some(s) = o["shuffle"].as_bool() {
            self.shuffle = s;
        }
        if let Some(r) = o["repeat"].as_str() {
            self.repeat = r.to_owned();
        }
    }

    /// The position now (Soloist's formula: position + elapsed × speed).
    pub fn position_now(&self, now_ms: u64) -> u64 {
        if self.timestamp_ms == 0 || self.speed == 0.0 {
            return self.position_ms;
        }
        let elapsed = now_ms.saturating_sub(self.timestamp_ms) as f64 * self.speed;
        let p = self.position_ms + elapsed as u64;
        match &self.track {
            Some(t) if t.duration_ms > 0 => p.min(t.duration_ms),
            _ => p,
        }
    }

    pub fn to_json(&self, now_ms: u64) -> Value {
        let state = match self.status.as_str() {
            "playing" => "playing",
            "paused" => "paused",
            "buffering" => "loading",
            _ => "stopped",
        };
        json!({
            "state": state,
            "positionMs": self.position_now(now_ms),
            "track": self.track,
            "volume": self.volume,
            "shuffle": self.shuffle,
            "repeat": if self.repeat.is_empty() { "off" } else { self.repeat.as_str() },
            "active": self.active,
            "error": self.error.as_ref().map(CoreError::to_json),
        })
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "4uLU6hMCjMI75M1A2tKUQC";

    #[test]
    fn links() {
        for (link, uri) in [
            (
                format!("https://open.spotify.com/track/{ID}?si=abc"),
                format!("spotify:track:{ID}"),
            ),
            (
                format!("https://open.spotify.com/intl-de/album/{ID}"),
                format!("spotify:album:{ID}"),
            ),
            (
                format!("https://open.spotify.com/playlist/{ID}"),
                format!("spotify:playlist:{ID}"),
            ),
            (
                format!("  spotify:episode:{ID}\n"),
                format!("spotify:episode:{ID}"),
            ),
        ] {
            assert_eq!(parse_link(&link).unwrap(), uri, "{link}");
        }
        for bad in [
            format!("https://open.spotify.com/artist/{ID}"),
            format!("https://example.com/track/{ID}"),
            "spotify:track:short".to_owned(),
            format!("spotify:user:x:playlist:{ID}"),
            "hello".to_owned(),
        ] {
            assert_eq!(parse_link(&bad).unwrap_err().kind, "badLink", "{bad}");
        }
    }

    fn entity() -> Value {
        json!({
            "uri": "spotify:track:abc",
            "entity_type": "track",
            "decorations": {
                "identity": { "name": "Song" },
                "visual_identity": { "cover": [
                    { "url": "https://i.scdn.co/image/s", "size": "small" },
                    { "url": "https://i.scdn.co/image/l", "size": "large" }
                ]},
                "parent": { "entity": { "uri": "spotify:album:x", "decorations": { "identity": { "name": "Album" } } } },
                "creators": [
                    { "entity": { "decorations": { "identity": { "name": "A" } } } },
                    { "entity": { "decorations": { "identity": { "name": "B" } } } }
                ],
                "playback": { "duration_ms": 201030 }
            }
        })
    }

    #[test]
    fn track_metadata() {
        let t = track_from(&entity()).unwrap();
        assert_eq!(t.name, "Song");
        assert_eq!(t.artists, "A, B");
        assert_eq!(t.album, "Album");
        assert_eq!(t.image, "https://i.scdn.co/image/l");
        assert_eq!(t.duration_ms, 201030);
        assert!(track_from(&json!({ "uri": "" })).is_none());
    }

    #[test]
    fn queue() {
        let mut s = State::default();
        s.apply(&json!({ "type": "queue_changed",
            "previous": [{ "uid": "a", "source": "context", "item": entity() }],
            "upcoming": [{ "uid": "b", "source": "queue", "item": entity() }, { "uid": "c", "item": {} }] }));
        assert_eq!(s.queue["previous"].as_array().unwrap().len(), 1);
        assert_eq!(s.queue["upcoming"].as_array().unwrap().len(), 1);
        assert_eq!(s.queue["upcoming"][0]["source"], "queue");
        assert!(s.queue["upcoming"][0]["title"].is_string());
    }

    #[test]
    fn events() {
        let mut s = State::default();
        assert!(s.apply(&json!({ "type": "auth_state", "logged_in": true, "is_active": false, "device_name": "Spotime" })));
        s.apply(&json!({
            "type": "playback_state", "status": "playing", "item": entity(),
            "position": { "position_ms": 1000, "timestamp_ms": 50_000, "speed": 1.0 },
            "volume": 100, "is_active": true,
            "options": { "shuffle": true, "repeat": "context" }
        }));
        assert!(s.active && s.shuffle);
        assert_eq!(s.position_now(52_000), 3000);
        let j = s.to_json(52_000);
        assert_eq!(j["state"], "playing");
        assert_eq!(j["repeat"], "context");
        assert_eq!(j["track"]["name"], "Song");
        s.apply(&json!({ "type": "playback_changed", "status": "paused" }));
        s.apply(&json!({ "type": "position_sync", "position": { "position_ms": 4000, "timestamp_ms": 60_000, "speed": 0.0 } }));
        assert_eq!(s.position_now(99_000), 4000);
        assert_eq!(s.to_json(0)["state"], "paused");
        // Never past the end.
        s.apply(&json!({ "type": "position_sync", "position": { "position_ms": 200_000, "timestamp_ms": 1, "speed": 1.0 } }));
        assert_eq!(s.position_now(1_000_000), 201_030);
        s.apply(&json!({ "type": "error", "message": "command requires authentication" }));
        assert_eq!(s.to_json(0)["error"]["kind"], "engineError");
        assert!(s.apply(&json!({ "type": "auth_state", "logged_in": false })));
        assert_eq!(s, State::default());
    }
}
