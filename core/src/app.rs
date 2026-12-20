// SPDX-License-Identifier: GPL-3.0-only
//! App state and command handlers. Runs on the core thread only; slow work (download, the
//! engine process) runs in spawned tasks that report back as `Internal` messages. Engine runs
//! carry a generation so reports of a stopped run are ignored.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::mpsc::UnboundedSender;

use crate::engine::{self, Paths, Version};
use crate::error::CoreError;
use crate::runtime::{Config, EventSink, Msg};
use crate::soloist::{self, Daemon, Report};

/// What survives a restart, kept by the bridge in Sailfish Secrets as one opaque JSON string.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Stored {
    /// The user's own Soloist API key (developer.spotify.com/dashboard/soloist).
    api_key: String,
}

pub(crate) enum Internal {
    Progress { received: u64, total: Option<u64> },
    Installed(Result<Version, CoreError>),
    VersionRead(Result<Version, CoreError>),
    Engine { generation: u64, report: Report },
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum EngineState {
    /// Waiting for `init` (the stored key) from the bridge.
    Unknown,
    Missing,
    Downloading,
    /// Installed, not running (no key yet, or stopped).
    Stopped,
    Starting,
    Running,
    Expired,
    Failed,
}

impl EngineState {
    fn name(self) -> &'static str {
        match self {
            EngineState::Unknown => "unknown",
            EngineState::Missing => "missing",
            EngineState::Downloading => "downloading",
            EngineState::Stopped => "stopped",
            EngineState::Starting => "starting",
            EngineState::Running => "running",
            EngineState::Expired => "expired",
            EngineState::Failed => "failed",
        }
    }
}

pub(crate) struct App {
    sink: Box<dyn EventSink>,
    tx: UnboundedSender<Msg>,
    http: reqwest::Client,
    paths: Paths,
    stored: Option<Stored>,
    state: EngineState,
    progress: f64,
    version: Option<Version>,
    error: Option<CoreError>,
    daemon: Option<Daemon>,
    generation: u64,
    player: soloist::State,
}

fn str_arg<'a>(request: &'a Value, key: &str) -> Result<&'a str, CoreError> {
    request
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| CoreError::new("badRequest", format!("missing {key}")))
}

fn u64_arg(request: &Value, key: &str) -> Result<u64, CoreError> {
    request
        .get(key)
        .and_then(Value::as_u64)
        .ok_or_else(|| CoreError::new("badRequest", format!("missing {key}")))
}

/// A plausible Soloist API key: one token, printable ASCII.
fn valid_key(key: &str) -> bool {
    (16..=256).contains(&key.len()) && key.bytes().all(|b| b.is_ascii_graphic())
}

impl App {
    pub fn new(config: &Config, sink: Box<dyn EventSink>, tx: UnboundedSender<Msg>) -> App {
        let http = reqwest::Client::builder()
            .user_agent(concat!("harbour-spotime/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(std::time::Duration::from_secs(20))
            .build()
            .expect("HTTP client");
        App {
            sink,
            tx,
            http,
            paths: Paths::new(&config.data_dir, &config.cache_dir),
            stored: None,
            state: EngineState::Unknown,
            progress: 0.0,
            version: None,
            error: None,
            daemon: None,
            generation: 0,
            player: soloist::State::default(),
        }
    }

    pub fn emit(&self, event: Value) {
        self.sink.emit(&event.to_string());
    }

    /// One request in, its reply event out.
    pub fn handle(&mut self, text: &str) -> Value {
        let request: Value = match serde_json::from_str(text) {
            Ok(v) => v,
            Err(_) => return reply_err(Value::Null, &CoreError::new("badRequest", "not JSON")),
        };
        let id = request.get("id").cloned().unwrap_or(Value::Null);
        let Some(cmd) = request.get("cmd").and_then(Value::as_str) else {
            return reply_err(id, &CoreError::new("badRequest", "missing cmd"));
        };
        match self.dispatch(cmd, &request) {
            Ok(result) => json!({ "event": "reply", "id": id, "ok": true, "result": result }),
            Err(e) => reply_err(id, &e),
        }
    }

    fn dispatch(&mut self, cmd: &str, request: &Value) -> Result<Value, CoreError> {
        match cmd {
            "version" => Ok(json!({ "core": env!("CARGO_PKG_VERSION") })),
            // The bridge's stored secret (or null) at start-up.
            "init" => {
                self.init(request.get("secret").and_then(Value::as_str));
                Ok(json!({}))
            }
            "engineState" => Ok(self.engine_json()),
            "installEngine" => self.install(),
            "setApiKey" => self.set_key(str_arg(request, "key")?),
            "startEngine" => {
                self.start_engine();
                Ok(json!({}))
            }
            "logout" => {
                self.logout();
                Ok(json!({}))
            }
            "playerState" => Ok(self.player.to_json(soloist::now_ms())),
            "play" => {
                let result = self.play(request.get("uri").and_then(Value::as_str));
                if let Err(e) = &result {
                    self.player.error = Some(e.clone());
                    self.emit_player();
                }
                result.map(|_| json!({}))
            }
            "pause" => self.control("pause", json!({})),
            "resume" => self.play(None).map(|_| json!({})),
            "next" => self.control("skip_next", json!({})),
            "previous" => self.control("skip_prev", json!({})),
            "seek" => self.control(
                "seek",
                json!({ "position_ms": u64_arg(request, "positionMs")? }),
            ),
            "setVolume" => {
                let volume = u64_arg(request, "volume")?.min(100);
                self.control("set_volume", json!({ "volume": volume }))
            }
            "setShuffle" => {
                let on = request
                    .get("enabled")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                self.control("set_shuffle", json!({ "enabled": on }))
            }
            "setRepeat" => self.set_repeat(str_arg(request, "mode")?),
            _ => Err(CoreError::new("unknownCommand", "unknown command")),
        }
    }

    // ---- engine ----------------------------------------------------------------------------

    fn init(&mut self, secret: Option<&str>) {
        self.stored = match secret.map(serde_json::from_str::<Stored>) {
            Some(Ok(s)) => Some(s),
            Some(Err(_)) => {
                // Unreadable (e.g. the stored login of the librespot builds): start over.
                self.emit(json!({ "event": "secret", "data": null }));
                None
            }
            None => None,
        };
        if engine::arch().is_none() {
            self.fail(CoreError::new(
                "engineUnsupported",
                "no engine for this CPU",
            ));
            return;
        }
        if !self.paths.installed() {
            self.state = EngineState::Missing;
            self.emit_engine();
            return;
        }
        self.state = EngineState::Starting;
        self.emit_engine();
        let tx = self.tx.clone();
        let binary = self.paths.binary.clone();
        tokio::spawn(async move {
            let v = engine::read_version(&binary).await;
            let _ = tx.send(Msg::Internal(Internal::VersionRead(v)));
        });
    }

    fn install(&mut self) -> Result<Value, CoreError> {
        if self.state == EngineState::Downloading {
            return Ok(json!({}));
        }
        self.stop_engine();
        self.state = EngineState::Downloading;
        self.progress = 0.0;
        self.error = None;
        self.emit_engine();
        let http = self.http.clone();
        let paths = self.paths.clone();
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let mut last = 0u64;
            let progress_tx = tx.clone();
            let result = engine::install(&http, &paths, |received, total| {
                // About one report per 2 %.
                let step = total.map(|t| t / 50).unwrap_or(512 * 1024).max(1);
                if received - last >= step || Some(received) == total {
                    last = received;
                    let _ = progress_tx.send(Msg::Internal(Internal::Progress { received, total }));
                }
            })
            .await;
            let _ = tx.send(Msg::Internal(Internal::Installed(result)));
        });
        Ok(json!({}))
    }

    fn set_key(&mut self, key: &str) -> Result<Value, CoreError> {
        let key = key.trim();
        if !valid_key(key) {
            return Err(CoreError::new(
                "badKey",
                "that does not look like a Soloist key",
            ));
        }
        let stored = Stored {
            api_key: key.to_owned(),
        };
        if self.stored.as_ref() != Some(&stored) {
            let data = serde_json::to_string(&stored).expect("serializable");
            self.emit(json!({ "event": "secret", "data": data }));
            self.stored = Some(stored);
        }
        log::info!("engine: key set");
        self.start_engine();
        Ok(json!({}))
    }

    /// (Re)starts the daemon if it is installed and a key is known.
    fn start_engine(&mut self) {
        self.stop_engine();
        if !self.paths.installed() {
            self.state = EngineState::Missing;
            self.emit_engine();
            return;
        }
        if let Some(v) = &self.version {
            if v.expires_in_days(engine::today()) < 0 {
                self.state = EngineState::Expired;
                self.emit_engine();
                return;
            }
        }
        let Some(stored) = &self.stored else {
            self.state = EngineState::Stopped;
            self.emit_engine();
            return;
        };
        self.generation += 1;
        let generation = self.generation;
        let tx = self.tx.clone();
        self.daemon = Some(Daemon::start(
            self.paths.clone(),
            stored.api_key.clone(),
            move |report| {
                let _ = tx.send(Msg::Internal(Internal::Engine { generation, report }));
            },
        ));
        self.state = EngineState::Starting;
        self.error = None;
        self.emit_engine();
    }

    fn stop_engine(&mut self) {
        // Reports of the old run no longer count.
        self.generation += 1;
        if let Some(mut d) = self.daemon.take() {
            d.stop();
        }
        if self.player != soloist::State::default() {
            self.player = soloist::State::default();
            self.emit_player();
        }
    }

    fn logout(&mut self) {
        self.stop_engine();
        // Soloist's stored login and key file; the engine itself stays installed.
        let data = self.paths.data.clone();
        tokio::spawn(async move {
            // Give the daemon a moment to exit before its directory goes.
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            let _ = tokio::fs::remove_dir_all(&data).await;
        });
        self.stored = None;
        self.emit(json!({ "event": "secret", "data": null }));
        if self.paths.installed() {
            self.state = EngineState::Stopped;
        }
        log::info!("logged out");
        self.emit_engine();
    }

    fn fail(&mut self, e: CoreError) {
        log::warn!("engine: {} ({})", e.kind, e.message);
        self.state = if e.kind == "engineExpired" {
            EngineState::Expired
        } else {
            EngineState::Failed
        };
        self.error = Some(e);
        self.emit_engine();
    }

    // ---- player ----------------------------------------------------------------------------

    fn daemon(&self) -> Result<&Daemon, CoreError> {
        match &self.daemon {
            Some(d) if self.state == EngineState::Running && self.player.logged_in => Ok(d),
            _ => Err(CoreError::new("notReady", "the player is not ready")),
        }
    }

    fn control(&mut self, command: &str, fields: Value) -> Result<Value, CoreError> {
        self.daemon()?.command(command, fields);
        Ok(json!({}))
    }

    fn play(&mut self, link: Option<&str>) -> Result<(), CoreError> {
        let uri = link.map(soloist::parse_link).transpose()?;
        let active = self.player.active;
        let daemon = self.daemon()?;
        // Playback goes to this device: take over as the active Connect device first.
        if !active {
            daemon.command("activate", json!({}));
        }
        match uri {
            Some(uri) => {
                log::info!("player: play a link");
                daemon.command("play", json!({ "uri": uri }));
            }
            None => daemon.command("play", json!({})),
        }
        self.player.error = None;
        Ok(())
    }

    fn set_repeat(&mut self, mode: &str) -> Result<Value, CoreError> {
        let (track, context) = match mode {
            "off" => (false, false),
            "context" => (false, true),
            "track" => (true, false),
            _ => return Err(CoreError::new("badRequest", "mode: off, context or track")),
        };
        let daemon = self.daemon()?;
        // Order matters (Soloist docs): switch the other one off first.
        if track {
            daemon.command("set_repeat_context", json!({ "enabled": false }));
            daemon.command("set_repeat_track", json!({ "enabled": true }));
        } else {
            daemon.command("set_repeat_track", json!({ "enabled": false }));
            daemon.command("set_repeat_context", json!({ "enabled": context }));
        }
        Ok(json!({}))
    }

    // ---- internal messages -----------------------------------------------------------------

    pub fn internal(&mut self, msg: Internal) {
        match msg {
            Internal::Progress { received, total } => {
                if self.state == EngineState::Downloading {
                    self.progress = total
                        .filter(|t| *t > 0)
                        .map(|t| received as f64 / t as f64)
                        .unwrap_or(0.0);
                    self.emit_engine();
                }
            }
            Internal::Installed(result) | Internal::VersionRead(result) => match result {
                Ok(v) => {
                    log::info!(
                        "engine: version {}, expires in {} days",
                        v.version,
                        v.expires_in_days(engine::today())
                    );
                    self.version = Some(v);
                    self.start_engine();
                }
                Err(e) => self.fail(e),
            },
            Internal::Engine { generation, report } => {
                if generation == self.generation {
                    self.engine_report(report);
                }
            }
        }
    }

    fn engine_report(&mut self, report: Report) {
        match report {
            Report::Connected => {
                self.state = EngineState::Running;
                self.emit_engine();
            }
            Report::Event(event) => {
                let kind = event["type"].as_str().unwrap_or("").to_owned();
                let auth_changed = self.player.apply(&event);
                if auth_changed {
                    log::info!(
                        "engine: {}",
                        if self.player.logged_in {
                            "signed in"
                        } else {
                            "waiting for pairing"
                        }
                    );
                }
                if auth_changed || kind == "auth_state" || kind == "device_changed" {
                    self.emit_engine();
                }
                if kind != "auth_state" {
                    self.emit_player();
                }
            }
            Report::Failed(e) => self.fail(e),
            Report::Exited(code) => {
                self.daemon = None;
                self.player = soloist::State::default();
                self.emit_player();
                match code {
                    Some(soloist::EXIT_EXPIRED) => {
                        self.fail(CoreError::new("engineExpired", "the engine build expired"))
                    }
                    _ if self.state == EngineState::Failed => self.emit_engine(),
                    code => self.fail(CoreError::new(
                        "engineStopped",
                        format!("the engine stopped (code {code:?})"),
                    )),
                }
            }
        }
    }

    // ---- events ----------------------------------------------------------------------------

    fn engine_json(&self) -> Value {
        json!({
            "state": self.state.name(),
            "progress": self.progress,
            "version": self.version.as_ref().map(|v| v.version.clone()),
            "expiresInDays": self.version.as_ref().map(|v| v.expires_in_days(engine::today())),
            "hasKey": self.stored.is_some(),
            "loggedIn": self.player.logged_in,
            "active": self.player.active,
            "deviceName": soloist::DEVICE_NAME,
            "error": self.error.as_ref().map(CoreError::to_json),
        })
    }

    fn emit_engine(&self) {
        let mut event = self.engine_json();
        event["event"] = json!("engine");
        self.emit(event);
    }

    fn emit_player(&self) {
        let mut event = self.player.to_json(soloist::now_ms());
        event["event"] = json!("player");
        self.emit(event);
    }

    pub async fn shutdown(&mut self) {
        if let Some(mut d) = self.daemon.take() {
            d.terminate_now();
            // A moment for Soloist to close its session cleanly.
            tokio::time::sleep(std::time::Duration::from_millis(800)).await;
        }
    }
}

fn reply_err(id: Value, e: &CoreError) -> Value {
    json!({ "event": "reply", "id": id, "ok": false, "error": e.to_json() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{mpsc, Mutex};

    struct ChanSink(Mutex<mpsc::Sender<String>>);
    impl EventSink for ChanSink {
        fn emit(&self, json: &str) {
            let _ = self.0.lock().unwrap().send(json.to_owned());
        }
    }

    fn app() -> (App, mpsc::Receiver<String>) {
        let (tx, rx) = mpsc::channel();
        let (itx, _irx) = tokio::sync::mpsc::unbounded_channel();
        let config = Config {
            data_dir: "/nonexistent".to_owned(),
            cache_dir: "/nonexistent".to_owned(),
        };
        (
            App::new(&config, Box::new(ChanSink(Mutex::new(tx))), itx),
            rx,
        )
    }

    fn events(rx: &mpsc::Receiver<String>) -> Vec<Value> {
        rx.try_iter()
            .map(|s| serde_json::from_str(&s).unwrap())
            .collect()
    }

    #[test]
    fn version_and_errors() {
        let (mut app, _) = app();
        let r = app.handle(r#"{"id":7,"cmd":"version"}"#);
        assert_eq!(r["id"], 7);
        assert!(r["result"]["core"].is_string());
        assert_eq!(app.handle("nope")["error"]["kind"], "badRequest");
        assert_eq!(
            app.handle(r#"{"id":2,"cmd":"x"}"#)["error"]["kind"],
            "unknownCommand"
        );
    }

    #[test]
    fn init_without_engine() {
        let (mut app, rx) = app();
        app.handle(r#"{"id":1,"cmd":"init","secret":null}"#);
        let ev = events(&rx);
        let engine = ev.iter().find(|e| e["event"] == "engine").unwrap();
        // The test host may be a CPU Spotify builds no engine for (i686 SDK toolchain).
        let expected = if engine::arch().is_some() {
            "missing"
        } else {
            "failed"
        };
        assert_eq!(engine["state"], expected);
        assert_eq!(engine["hasKey"], false);
        // An old librespot login is dropped.
        app.handle(r#"{"id":2,"cmd":"init","secret":"{\"deviceId\":\"x\"}"}"#);
        assert!(events(&rx)
            .iter()
            .any(|e| e["event"] == "secret" && e["data"].is_null()));
    }

    #[test]
    fn key_is_stored_and_forgotten() {
        let (mut app, rx) = app();
        app.handle(r#"{"id":1,"cmd":"init","secret":null}"#);
        let _ = events(&rx);
        let r = app.handle(r#"{"id":2,"cmd":"setApiKey","key":"short"}"#);
        assert_eq!(r["error"]["kind"], "badKey");
        let r =
            app.handle(r#"{"id":3,"cmd":"setApiKey","key":" spak_abcdefghijklmnopqrstuvwxyz "}"#);
        assert_eq!(r["ok"], true);
        let ev = events(&rx);
        let secret = ev.iter().find(|e| e["event"] == "secret").unwrap();
        let stored: Stored = serde_json::from_str(secret["data"].as_str().unwrap()).unwrap();
        assert_eq!(stored.api_key, "spak_abcdefghijklmnopqrstuvwxyz");
        // Not installed: no engine run, but the key is known.
        let engine = ev.iter().rfind(|e| e["event"] == "engine").unwrap();
        assert_eq!(engine["state"], "missing");
        assert_eq!(
            app.handle(r#"{"id":4,"cmd":"engineState"}"#)["result"]["hasKey"],
            true
        );
    }

    #[test]
    fn player_needs_the_engine() {
        let (mut app, rx) = app();
        let r = app.handle(r#"{"id":1,"cmd":"play","uri":"spotify:track:4uLU6hMCjMI75M1A2tKUQC"}"#);
        assert_eq!(r["error"]["kind"], "notReady");
        let r = app.handle(r#"{"id":2,"cmd":"play","uri":"hello"}"#);
        assert_eq!(r["error"]["kind"], "badLink");
        assert!(events(&rx).iter().any(|e| e["event"] == "player"));
        assert_eq!(
            app.handle(r#"{"id":3,"cmd":"pause"}"#)["error"]["kind"],
            "notReady"
        );
        assert_eq!(
            app.handle(r#"{"id":4,"cmd":"setRepeat","mode":"x"}"#)["error"]["kind"],
            "badRequest"
        );
        assert_eq!(
            app.handle(r#"{"id":5,"cmd":"playerState"}"#)["result"]["state"],
            "stopped"
        );
    }
}
