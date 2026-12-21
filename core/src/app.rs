// SPDX-License-Identifier: GPL-3.0-only
//! App state and command handlers. Runs on the core thread only; slow work (download, the
//! engine process) runs in spawned tasks that report back as `Internal` messages. Engine runs
//! carry a generation so reports of a stopped run are ignored.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::mpsc::UnboundedSender;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use tokio::net::TcpListener;
use tokio::task::AbortHandle;

use crate::auth::{self, Pkce, Tokens};
use crate::engine::{self, Paths, Version};
use crate::error::CoreError;
use crate::offline::{self, History, LocalList, Settings};
use crate::runtime::{Config, EventSink, Msg};
use crate::soloist::{self, Daemon, Report};
use crate::webapi::{User, WebApi};

/// What survives a restart, kept by the bridge in Sailfish Secrets as one opaque JSON string.
/// Unknown fields (the stored login of the librespot builds) make it unreadable on purpose.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Stored {
    /// The user's own Soloist API key (developer.spotify.com/dashboard/soloist).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    api_key: Option<String>,
    /// The user's own Developer Dashboard Client ID, for the Web API (library, search).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    client_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    web_refresh: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum WebState {
    NoClientId,
    SignedOut,
    SigningIn,
    /// Signed in; the profile may still be loading.
    Ready,
}

impl WebState {
    fn name(self) -> &'static str {
        match self {
            WebState::NoClientId => "noClientId",
            WebState::SignedOut => "signedOut",
            WebState::SigningIn => "signingIn",
            WebState::Ready => "ready",
        }
    }
}

/// A sign-in in progress: what the code exchange needs.
struct PendingLogin {
    verifier: String,
    state: String,
    url: String,
    /// The helper page for another device on the Wi-Fi (`http://<phone>:5589/<token>`).
    helper_url: Option<String>,
    listener: Option<AbortHandle>,
}

pub(crate) enum Internal {
    Progress {
        received: u64,
        total: Option<u64>,
    },
    Installed(Result<Version, CoreError>),
    VersionRead(Result<Version, CoreError>),
    Engine {
        generation: u64,
        report: Report,
    },
    /// The phone's browser came back with a code (or failed).
    WebCode {
        generation: u64,
        result: Result<String, CoreError>,
    },
    /// Code exchanged for tokens (or failed).
    WebTokens {
        generation: u64,
        result: Result<Tokens, CoreError>,
    },
    /// Spotify renewed the refresh token: store it.
    WebRefresh(String),
    WebProfile {
        generation: u64,
        result: Result<User, CoreError>,
    },
    /// Time to look for a newer engine build.
    UpdateCheck,
    UpdateRemote(Result<engine::Remote, CoreError>),
    /// A newer engine build was installed in the background.
    Updated(Result<Version, CoreError>),
    /// A cover of a played song was saved for offline use.
    CoverSaved {
        uri: String,
        file: PathBuf,
    },
    /// The engine's cache was emptied: start it again.
    CacheCleared,
    /// Starting a context through the Web API failed: play this with Soloist alone.
    PlayFallback(Option<String>),
    /// The answer to a Web API request (`search` …), sent on as a `web` event.
    WebResult {
        id: Value,
        result: Result<Value, CoreError>,
    },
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
    stored: Stored,
    state: EngineState,
    progress: f64,
    version: Option<Version>,
    error: Option<CoreError>,
    daemon: Option<Daemon>,
    generation: u64,
    player: soloist::State,
    web: Option<WebApi>,
    web_state: WebState,
    web_generation: u64,
    web_error: Option<CoreError>,
    user: Option<User>,
    login: Option<PendingLogin>,
    /// Kept between sign-ins; an aborted listener task may still hold it a moment.
    listener: Option<Arc<TcpListener>>,
    // Offline playing (Stage 5).
    settings: Settings,
    settings_path: PathBuf,
    history: History,
    history_path: PathBuf,
    covers: PathBuf,
    /// A list Spotime plays song after song itself (offline).
    local: Option<LocalList>,
    online: bool,
    mobile: bool,
    // Engine updates in the background (builds expire 90 days after their build date).
    update_timer: bool,
    updating: bool,
    restart_pending: bool,
}

fn str_arg<'a>(request: &'a Value, key: &str) -> Result<&'a str, CoreError> {
    request
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| CoreError::new("badRequest", format!("missing {key}")))
}

/// Queue entries asked from the engine (broadcasts carry 10).
const QUEUE_LIMIT: u64 = 50;

fn offset_arg(request: &Value) -> u32 {
    request
        .get("offset")
        .and_then(Value::as_u64)
        .unwrap_or(0)
        .min(100_000) as u32
}

/// `spotify:<kind>:<id>` from a link or URI.
fn canonical_uri(input: &str) -> Result<String, CoreError> {
    let (kind, id) = soloist::split_link(input)?;
    Ok(format!("spotify:{kind}:{id}"))
}

/// A list of 1–100 URIs.
fn uri_list(request: &Value, key: &str) -> Result<Vec<String>, CoreError> {
    let list = request
        .get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| CoreError::new("badRequest", format!("{key} missing")))?;
    if list.is_empty() || list.len() > 100 {
        return Err(CoreError::new("badRequest", format!("1–100 {key}")));
    }
    list.iter()
        .map(|v| canonical_uri(v.as_str().unwrap_or("")))
        .collect()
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
        // reqwest takes the process's rustls provider (core/Cargo.toml): ring, as before.
        // Err only means it is installed already. Deprecated since rustls 0.23.48 only for
        // lacking post-quantum key exchange; aws-lc-rs (which has it) needs cmake and a large
        // C build that Chum's OBS cannot do.
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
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
            stored: Stored::default(),
            state: EngineState::Unknown,
            progress: 0.0,
            version: None,
            error: None,
            daemon: None,
            generation: 0,
            player: soloist::State::default(),
            web: None,
            web_state: WebState::NoClientId,
            web_generation: 0,
            web_error: None,
            user: None,
            login: None,
            listener: None,
            settings: Settings::load(&Path::new(&config.data_dir).join("settings.json")),
            settings_path: Path::new(&config.data_dir).join("settings.json"),
            history: History::load(&Path::new(&config.data_dir).join("history.json")),
            history_path: Path::new(&config.data_dir).join("history.json"),
            covers: Path::new(&config.cache_dir).join("covers"),
            local: None,
            online: true,
            mobile: false,
            update_timer: false,
            updating: false,
            restart_pending: false,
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
            "settings" => Ok(self.settings.to_json()),
            "setSettings" => self.set_settings(request),
            "cacheUsage" => {
                let id = request.get("id").cloned().unwrap_or(Value::Null);
                let cache = self.paths.cache.clone();
                let tx = self.tx.clone();
                tokio::spawn(async move {
                    let bytes = tokio::task::spawn_blocking(move || offline::dir_size(&cache))
                        .await
                        .unwrap_or(0);
                    let result = Ok(json!({ "bytes": bytes }));
                    let _ = tx.send(Msg::Internal(Internal::WebResult { id, result }));
                });
                Ok(json!({ "pending": true }))
            }
            "clearCache" => self.clear_cache(),
            "history" => {
                let only = request
                    .get("onlyComplete")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                Ok(self.history.page(only))
            }
            "forgetHistory" => {
                self.history.clear();
                self.history.save(&self.history_path);
                Ok(json!({}))
            }
            "playList" => self.play_list(request),
            "offlineStatus" => {
                let uris: Vec<String> = request
                    .get("uris")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(|v| v.as_str().map(str::to_owned))
                            .collect()
                    })
                    .unwrap_or_default();
                Ok(json!({ "uris": uris, "offline": self.history.status(&uris) }))
            }
            "network" => {
                let before = self.offline_only();
                self.online = request
                    .get("online")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                self.mobile = request
                    .get("mobile")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if before != self.offline_only() {
                    self.emit_engine();
                }
                Ok(json!({}))
            }
            "next" => {
                if self.local.is_some() {
                    let uri = self
                        .local
                        .as_mut()
                        .and_then(|l| l.advance().map(str::to_owned));
                    self.play_local(uri);
                    Ok(json!({}))
                } else {
                    self.control("skip_next", json!({}))
                }
            }
            "queue" => self.control("get_queue", json!({ "limit": QUEUE_LIMIT })),
            "addToQueue" => {
                let uri = canonical_uri(str_arg(request, "uri")?)?;
                if !uri.starts_with("spotify:track:") {
                    return Err(CoreError::new("badLink", "only songs can be queued"));
                }
                self.control("add_to_queue", json!({ "uri": uri }))
            }
            "previous" => {
                if self.local.is_some() && self.player.position_now(soloist::now_ms()) < 3000 {
                    let uri = self
                        .local
                        .as_mut()
                        .and_then(|l| l.back().map(str::to_owned));
                    self.play_local(uri);
                    Ok(json!({}))
                } else if self.local.is_some() {
                    self.control("seek", json!({ "position_ms": 0 }))
                } else {
                    self.control("skip_prev", json!({}))
                }
            }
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
            "webState" => Ok(self.web_json()),
            "setClientId" => self.set_client_id(str_arg(request, "clientId")?),
            "webLogin" => self.web_login(),
            "webLoginPaste" => self.web_login_paste(str_arg(request, "url")?),
            "webCancel" => {
                self.web_cancel(None);
                Ok(json!({}))
            }
            "webLogout" => {
                self.web_logout();
                Ok(json!({}))
            }
            // Answered by a `web` event with the same id.
            "search" => {
                let q = str_arg(request, "query")?.trim().to_owned();
                if q.is_empty() {
                    return Err(CoreError::new("badRequest", "empty query"));
                }
                let types = request
                    .get("types")
                    .and_then(Value::as_str)
                    .unwrap_or("track,album,artist,playlist")
                    .to_owned();
                let offset = request.get("offset").and_then(Value::as_u64).unwrap_or(0) as u32;
                let id = request.get("id").cloned().unwrap_or(Value::Null);
                self.web_request(id, move |api| async move {
                    api.search(&q, &types, offset).await
                })
            }
            "library" => {
                let section = str_arg(request, "section")?.to_owned();
                let offset = offset_arg(request);
                let id = request.get("id").cloned().unwrap_or(Value::Null);
                self.web_request(
                    id,
                    move |api| async move { api.library(&section, offset).await },
                )
            }
            "playlist" | "album" | "artist" => {
                let (kind, item) = soloist::split_link(str_arg(request, "uri")?)?;
                if kind != cmd {
                    return Err(CoreError::new("badLink", "wrong kind of link"));
                }
                let offset = offset_arg(request);
                let id = request.get("id").cloned().unwrap_or(Value::Null);
                self.web_request(id, move |api| async move {
                    match kind.as_str() {
                        "playlist" => api.playlist(&item, offset).await,
                        "album" => api.album(&item, offset).await,
                        _ => api.artist(&item, offset).await,
                    }
                })
            }
            "libraryContains" => {
                let uris = uri_list(request, "uris")?;
                let id = request.get("id").cloned().unwrap_or(Value::Null);
                self.web_request(id, move |api| async move { api.contains(&uris).await })
            }
            "librarySave" => {
                let uri = canonical_uri(str_arg(request, "uri")?)?;
                let saved = request
                    .get("saved")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                let id = request.get("id").cloned().unwrap_or(Value::Null);
                self.web_request(id, move |api| async move { api.save(&uri, saved).await })
            }
            "playContext" => self.play_context(request),
            "devices" => {
                let id = request.get("id").cloned().unwrap_or(Value::Null);
                self.web_request(id, |api| async move { api.devices().await })
            }
            "transfer" => {
                let device = str_arg(request, "device")?.to_owned();
                if device.is_empty() || device.len() > 128 {
                    return Err(CoreError::new("badRequest", "bad device id"));
                }
                self.local = None;
                let id = request.get("id").cloned().unwrap_or(Value::Null);
                self.web_request(id, move |api| async move { api.transfer(&device).await })
            }
            // Back to this phone: Soloist takes over as the active device and keeps playing.
            "playHere" => {
                if self.saver_blocks(&[], true) {
                    return Err(Self::saver_error());
                }
                self.daemon()?.command("activate", json!({}));
                Ok(json!({}))
            }
            _ => Err(CoreError::new("unknownCommand", "unknown command")),
        }
    }

    /// Plays an album/playlist/artist, or a list of songs, from a given song: through the Web
    /// API on the engine's Connect device (Soloist itself only starts a URI from the top).
    /// Falls back to Soloist with the song alone (or the context) if that fails.
    fn play_context(&mut self, request: &Value) -> Result<Value, CoreError> {
        let context = request
            .get("context")
            .and_then(Value::as_str)
            .map(canonical_uri)
            .transpose()?;
        let uris = match request.get("uris") {
            Some(_) => uri_list(request, "uris")?,
            None => Vec::new(),
        };
        let offset = request
            .get("offset")
            .and_then(Value::as_str)
            .map(canonical_uri)
            .transpose()?;
        if context.is_none() && uris.is_empty() {
            return Err(CoreError::new("badRequest", "nothing to play"));
        }
        if self.saver_blocks(&uris, context.is_some()) {
            return Err(Self::saver_error());
        }
        self.local = None;
        let fallback = offset
            .clone()
            .or_else(|| {
                context
                    .clone()
                    .filter(|c| !c.starts_with("spotify:artist:"))
            })
            .or_else(|| uris.first().cloned());
        let Some(api) = self.web.clone() else {
            // No library sign-in: Soloist alone.
            self.play(fallback.as_deref())?;
            return Ok(json!({ "started": true }));
        };
        let was_active = self.player.active;
        let daemon = self.daemon()?;
        // Make the engine the active device first, so it is listed and takes over.
        if !was_active {
            daemon.command("activate", json!({}));
        }
        let tx = self.tx.clone();
        tokio::spawn(async move {
            if !was_active {
                tokio::time::sleep(std::time::Duration::from_millis(700)).await;
            }
            let result = api
                .play_on(
                    soloist::DEVICE_NAME,
                    context.as_deref(),
                    &uris,
                    offset.as_deref(),
                )
                .await;
            if let Err(e) = result {
                log::warn!("player: start through the Web API failed ({})", e.kind);
                let _ = tx.send(Msg::Internal(Internal::PlayFallback(fallback)));
            }
        });
        self.player.error = None;
        Ok(json!({ "started": true }))
    }

    // ---- engine updates ----------------------------------------------------------------------

    /// Looks for a newer build a minute after start, then twice a day.
    fn start_update_timer(&mut self) {
        if self.update_timer {
            return;
        }
        self.update_timer = true;
        let tx = self.tx.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            loop {
                if tx.send(Msg::Internal(Internal::UpdateCheck)).is_err() {
                    return;
                }
                tokio::time::sleep(std::time::Duration::from_secs(12 * 3600)).await;
            }
        });
    }

    fn days_left(&self) -> i64 {
        self.version
            .as_ref()
            .map(|v| v.expires_in_days(engine::today()))
            .unwrap_or(0)
    }

    /// A HEAD request (no download): on Wi-Fi, or on any network in the last week.
    fn update_check(&mut self) {
        if self.updating || self.state == EngineState::Downloading || !self.online {
            return;
        }
        if self.mobile && self.days_left() > 7 {
            return;
        }
        let (http, tx) = (self.http.clone(), self.tx.clone());
        tokio::spawn(async move {
            let r = engine::remote(&http).await;
            let _ = tx.send(Msg::Internal(Internal::UpdateRemote(r)));
        });
    }

    fn update_remote(&mut self, result: Result<engine::Remote, CoreError>) {
        let remote = match result {
            Ok(r) => r,
            Err(e) => {
                log::info!("engine: update check failed ({})", e.kind);
                return;
            }
        };
        let Some(build_day) = self.version.as_ref().map(|v| v.build_day) else {
            return;
        };
        let tag = engine::installed_tag(&self.paths);
        if !engine::is_newer(&remote, tag.as_deref(), build_day) {
            if tag.is_none() && !remote.tag.is_empty() {
                // Same build as installed: remember its tag for the next checks.
                engine::save_tag(&self.paths, &remote.tag);
            }
            log::info!("engine: up to date");
            return;
        }
        log::info!("engine: a newer build is available, downloading in the background");
        self.updating = true;
        let (http, paths, tx) = (self.http.clone(), self.paths.clone(), self.tx.clone());
        tokio::spawn(async move {
            // The running engine keeps its file; the new one takes its place on disk.
            let result = engine::install(&http, &paths, |_, _| {}).await;
            let _ = tx.send(Msg::Internal(Internal::Updated(result)));
        });
    }

    // ---- offline ---------------------------------------------------------------------------

    /// Only songs available offline may start: offline mode, or on mobile data with
    /// "offline mode on mobile data".
    fn offline_only(&self) -> bool {
        self.settings.offline_mode || (self.online && self.mobile && self.settings.data_saver)
    }

    fn saver_blocks(&self, uris: &[String], context: bool) -> bool {
        self.offline_only() && (context || uris.iter().any(|u| !self.history.is_complete(u)))
    }

    fn saver_error() -> CoreError {
        CoreError::new("offlineOnly", "offline mode: only songs available offline")
    }

    fn set_settings(&mut self, request: &Value) -> Result<Value, CoreError> {
        let mut restart = false;
        if let Some(mb) = request.get("cacheMb").and_then(Value::as_u64) {
            let mb = u32::try_from(mb).unwrap_or(0);
            if !offline::CACHE_SIZES.contains(&mb) {
                return Err(CoreError::new("badRequest", "unsupported cache size"));
            }
            restart = mb != self.settings.cache_mb && self.daemon.is_some();
            self.settings.cache_mb = mb;
        }
        if let Some(on) = request.get("dataSaver").and_then(Value::as_bool) {
            self.settings.data_saver = on;
        }
        if let Some(on) = request.get("offlineMode").and_then(Value::as_bool) {
            self.settings.offline_mode = on;
        }
        self.settings.save(&self.settings_path);
        self.emit_engine();
        if restart {
            // Soloist takes the size at start only.
            self.start_engine();
        }
        Ok(self.settings.to_json())
    }

    fn clear_cache(&mut self) -> Result<Value, CoreError> {
        self.local = None;
        self.stop_engine();
        self.state = EngineState::Starting;
        self.emit_engine();
        let cache = self.paths.cache.clone();
        let tx = self.tx.clone();
        tokio::spawn(async move {
            // Give the daemon a moment to exit before its cache goes.
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            let _ = tokio::fs::remove_dir_all(&cache).await;
            let _ = tx.send(Msg::Internal(Internal::CacheCleared));
        });
        Ok(json!({}))
    }

    /// Plays `uris` from `index` song after song, Spotime itself (works without network).
    fn play_list(&mut self, request: &Value) -> Result<Value, CoreError> {
        let uris = uri_list(request, "uris")?;
        if uris.iter().any(|u| !u.starts_with("spotify:track:")) {
            return Err(CoreError::new("badLink", "only songs"));
        }
        let index = (request.get("index").and_then(Value::as_u64).unwrap_or(0) as usize)
            .min(uris.len() - 1);
        if self.saver_blocks(&uris[index..=index], false) {
            return Err(Self::saver_error());
        }
        self.daemon()?;
        let first = uris[index].clone();
        self.local = Some(LocalList {
            uris,
            index,
            waiting: false,
        });
        self.play_local(Some(first));
        Ok(json!({ "started": true }))
    }

    /// Starts one song of the local list (None: the list is over).
    fn play_local(&mut self, uri: Option<String>) {
        let Some(uri) = uri else {
            self.local = None;
            return;
        };
        let active = self.player.active;
        let Some(daemon) = &self.daemon else {
            return;
        };
        if !active {
            daemon.command("activate", json!({}));
        }
        daemon.command("play", json!({ "uri": uri }));
        if let Some(l) = &mut self.local {
            l.waiting = true;
        }
        self.player.error = None;
    }

    /// Whether the current song is within `margin_ms` of its end.
    fn near_end(&self, margin_ms: u64) -> bool {
        match &self.player.track {
            Some(t) if t.duration_ms > 0 => {
                self.player.position_now(soloist::now_ms()) + margin_ms >= t.duration_ms
            }
            _ => false,
        }
    }

    /// Played list, covers, the local list's next song, "signed in before".
    fn after_engine_event(&mut self, before_uri: Option<String>, before_near_end: bool) {
        if self.player.logged_in && !self.settings.signed_in_before {
            self.settings.signed_in_before = true;
            self.settings.save(&self.settings_path);
        }
        let now = soloist::now_ms();
        let track = self.player.track.clone();
        let changed = track.as_ref().map(|t| &t.uri) != before_uri.as_ref();
        if let (true, Some(t)) = (changed, &track) {
            self.history.played(t, now / 1000);
            if let Some(file) = offline::cover_file(&self.covers, &t.image) {
                if !file.is_file() && self.online {
                    let (http, url, uri, tx) = (
                        self.http.clone(),
                        t.image.clone(),
                        t.uri.clone(),
                        self.tx.clone(),
                    );
                    tokio::spawn(async move {
                        if offline::fetch_cover(&http, &url, &file).await.is_ok() {
                            let _ = tx.send(Msg::Internal(Internal::CoverSaved { uri, file }));
                        }
                    });
                }
            }
            // The local list: follow it, replace Spotify's autoplay with its next song, or end
            // it when something else was chosen.
            if let Some(l) = &mut self.local {
                if !l.follow(&t.uri) {
                    if before_near_end && before_uri.as_deref() == l.current() {
                        let next = l.advance().map(str::to_owned);
                        self.play_local(next);
                    } else if !l.waiting {
                        self.local = None;
                    }
                }
            }
        }
        // Offline only: a song that is not available offline (Spotify's autoplay, a song
        // started from another device) would stream: stop it.
        if let (true, Some(t)) = (changed, &track) {
            let playing = matches!(self.player.status.as_str(), "playing" | "buffering");
            if self.offline_only()
                && self.player.active
                && playing
                && !self.history.is_complete(&t.uri)
                && t.uri.starts_with("spotify:track:")
            {
                log::info!("offline: stopped a song that is not available offline");
                if let Some(d) = &self.daemon {
                    d.command("pause", json!({}));
                }
                self.local = None;
                self.player.error = Some(Self::saver_error());
            }
        }
        if let Some(t) = &track {
            self.history
                .progress(&t.uri, self.player.position_now(now), t.duration_ms);
        }
        // The local list's song ended: on to the next one.
        let ended = matches!(self.player.status.as_str(), "idle" | "paused") && self.near_end(1500);
        let at_current = match (&self.local, &track) {
            (Some(l), Some(t)) => !l.waiting && l.current() == Some(t.uri.as_str()),
            _ => false,
        };
        if ended && at_current {
            let next = self
                .local
                .as_mut()
                .and_then(|l| l.advance().map(str::to_owned));
            self.play_local(next);
        }
        self.history.save(&self.history_path);
        if self.restart_pending && matches!(self.player.status.as_str(), "paused" | "idle") {
            self.restart_pending = false;
            log::info!("engine: restarting with the new build");
            self.start_engine();
        }
    }

    // ---- engine ----------------------------------------------------------------------------

    fn init(&mut self, secret: Option<&str>) {
        self.stored = match secret.map(serde_json::from_str::<Stored>) {
            Some(Ok(s)) => s,
            Some(Err(_)) => {
                // Unreadable (e.g. the stored login of the librespot builds): start over.
                self.emit(json!({ "event": "secret", "data": null }));
                Stored::default()
            }
            None => Stored::default(),
        };
        self.web_restore();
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
        if self.stored.api_key.as_deref() != Some(key) {
            self.stored.api_key = Some(key.to_owned());
            self.save_stored();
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
        let Some(api_key) = self.stored.api_key.clone() else {
            self.state = EngineState::Stopped;
            self.emit_engine();
            return;
        };
        self.generation += 1;
        let generation = self.generation;
        let tx = self.tx.clone();
        self.daemon = Some(Daemon::start(
            self.paths.clone(),
            api_key,
            self.settings.cache_mb,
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
        self.web_cancel(None);
        self.web = None;
        self.user = None;
        self.web_error = None;
        self.stored = Stored::default();
        self.web_state = WebState::NoClientId;
        self.emit(json!({ "event": "secret", "data": null }));
        self.emit_web();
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
        if let Some(u) = &uri {
            let blocks = if u.starts_with("spotify:track:") {
                self.saver_blocks(std::slice::from_ref(u), false)
            } else {
                self.saver_blocks(&[], true)
            };
            if blocks {
                return Err(Self::saver_error());
            }
            self.local = None;
        }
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

    // ---- library and search: the Web API with the user's own Client ID ----------------------

    fn save_stored(&self) {
        let data = if self.stored == Stored::default() {
            Value::Null
        } else {
            json!(serde_json::to_string(&self.stored).expect("serializable"))
        };
        self.emit(json!({ "event": "secret", "data": data }));
    }

    fn make_api(&self, client_id: String, tokens: Tokens) -> WebApi {
        let tx = self.tx.clone();
        WebApi::new(self.http.clone(), client_id, tokens, move |refresh| {
            let _ = tx.send(Msg::Internal(Internal::WebRefresh(refresh)));
        })
    }

    /// At start: a stored refresh token signs in again without any page.
    fn web_restore(&mut self) {
        self.web_generation += 1;
        self.web = None;
        self.user = None;
        self.web_error = None;
        self.web_state = match (&self.stored.client_id, &self.stored.web_refresh) {
            (None, _) => WebState::NoClientId,
            (Some(_), None) => WebState::SignedOut,
            (Some(cid), Some(refresh)) => {
                let tokens = Tokens {
                    access: String::new(),
                    refresh: Some(refresh.clone()),
                    // Expired: the first request renews it.
                    expires_at: Instant::now(),
                };
                self.web = Some(self.make_api(cid.clone(), tokens));
                self.load_profile();
                WebState::Ready
            }
        };
        self.emit_web();
    }

    fn load_profile(&self) {
        let Some(api) = self.web.clone() else { return };
        let tx = self.tx.clone();
        let generation = self.web_generation;
        tokio::spawn(async move {
            let result = api.me().await;
            let _ = tx.send(Msg::Internal(Internal::WebProfile { generation, result }));
        });
    }

    fn set_client_id(&mut self, client_id: &str) -> Result<Value, CoreError> {
        let client_id = client_id.trim();
        if !auth::valid_client_id(client_id) {
            return Err(CoreError::new("invalidClientId", "not a Client ID"));
        }
        if self.stored.client_id.as_deref() != Some(client_id) {
            self.web_cancel(None);
            self.stored.client_id = Some(client_id.to_owned());
            // A refresh token belongs to the Client ID it was issued for.
            self.stored.web_refresh = None;
            self.save_stored();
            self.web_restore();
        }
        Ok(json!({}))
    }

    /// Starts a sign-in: returns the page to open (here or on another device) and listens on
    /// the phone for the browser's return.
    fn web_login(&mut self) -> Result<Value, CoreError> {
        let client_id = self
            .stored
            .client_id
            .clone()
            .ok_or_else(|| CoreError::new("invalidClientId", "no Client ID yet"))?;
        self.web_cancel(None);
        let listener = match &self.listener {
            Some(l) => l.clone(),
            None => {
                let l = Arc::new(auth::bind_listener()?);
                self.listener = Some(l.clone());
                l
            }
        };
        let pkce = Pkce::new();
        let state = auth::random_state();
        let url = auth::authorize_url(
            &client_id,
            auth::REDIRECT_URI,
            auth::SCOPES,
            &pkce.challenge,
            &state,
        );
        self.web_generation += 1;
        let generation = self.web_generation;
        let tx = self.tx.clone();
        let wait_state = state.clone();
        // The helper page on the Wi-Fi, when the phone has a local address.
        let token = auth::random_state()[..12].to_owned();
        let helper_url =
            auth::lan_ip().map(|ip| format!("http://{ip}:{}/{token}", auth::HELPER_PORT));
        let helper_auth_url = url.clone();
        let task = tokio::spawn(async move {
            let helper = async {
                match auth::bind_helper().await {
                    Ok(l) => auth::serve_helper(&l, &token, &helper_auth_url, &wait_state).await,
                    Err(e) => {
                        log::warn!("sign-in helper: {}", e.message);
                        std::future::pending().await
                    }
                }
            };
            let both = async {
                tokio::select! {
                    r = auth::wait_for_code(&listener, &wait_state) => r,
                    r = helper => r,
                }
            };
            let result = tokio::time::timeout(auth::LOGIN_TIMEOUT, both)
                .await
                .unwrap_or_else(|_| Err(CoreError::new("loginTimeout", "sign-in took too long")));
            let _ = tx.send(Msg::Internal(Internal::WebCode { generation, result }));
        });
        self.login = Some(PendingLogin {
            verifier: pkce.verifier,
            state,
            url: url.clone(),
            helper_url,
            listener: Some(task.abort_handle()),
        });
        self.web_state = WebState::SigningIn;
        self.web_error = None;
        log::info!("library: sign-in started");
        self.emit_web();
        Ok(json!({ "url": url }))
    }

    fn web_login_paste(&mut self, text: &str) -> Result<Value, CoreError> {
        let login = self
            .login
            .as_ref()
            .ok_or_else(|| CoreError::new("badPaste", "no sign-in in progress"))?;
        let code = auth::parse_pasted(text, &login.state)?;
        self.web_exchange(code);
        Ok(json!({}))
    }

    fn web_exchange(&mut self, code: String) {
        let (Some(login), Some(client_id)) = (self.login.as_mut(), self.stored.client_id.clone())
        else {
            return;
        };
        if let Some(l) = login.listener.take() {
            l.abort();
        }
        let verifier = login.verifier.clone();
        let http = self.http.clone();
        let tx = self.tx.clone();
        let generation = self.web_generation;
        tokio::spawn(async move {
            let result =
                auth::exchange_code(&http, &client_id, auth::REDIRECT_URI, &code, &verifier).await;
            let _ = tx.send(Msg::Internal(Internal::WebTokens { generation, result }));
        });
    }

    fn web_signed_in(&mut self, tokens: Tokens) {
        let Some(client_id) = self.stored.client_id.clone() else {
            return;
        };
        self.login = None;
        self.listener = None;
        self.stored.web_refresh = tokens.refresh.clone();
        self.save_stored();
        self.web = Some(self.make_api(client_id, tokens));
        self.web_state = WebState::Ready;
        self.web_error = None;
        log::info!("library: signed in");
        self.load_profile();
        self.emit_web();
    }

    /// Ends a sign-in in progress (with the reason, if it failed).
    fn web_cancel(&mut self, error: Option<CoreError>) {
        if let Some(mut login) = self.login.take() {
            if let Some(l) = login.listener.take() {
                l.abort();
            }
            self.web_generation += 1;
            if let Some(e) = &error {
                log::warn!("library: sign-in failed: {} ({})", e.kind, e.message);
            }
            self.web_error = error;
            if self.web_state == WebState::SigningIn {
                self.web_state = if self.stored.client_id.is_some() {
                    WebState::SignedOut
                } else {
                    WebState::NoClientId
                };
            }
            self.emit_web();
        }
    }

    /// A refresh token Spotify no longer accepts: sign in again.
    fn web_failed(&mut self, e: CoreError) {
        log::warn!("library: {} ({})", e.kind, e.message);
        if matches!(e.kind, "invalidGrant" | "invalidClient") {
            self.web = None;
            self.user = None;
            self.stored.web_refresh = None;
            self.save_stored();
            self.web_state = WebState::SignedOut;
        }
        self.web_error = Some(e);
    }

    fn web_logout(&mut self) {
        self.web_cancel(None);
        self.web_generation += 1;
        self.web = None;
        self.user = None;
        self.web_error = None;
        if self.stored.web_refresh.take().is_some() {
            self.save_stored();
        }
        self.web_state = if self.stored.client_id.is_some() {
            WebState::SignedOut
        } else {
            WebState::NoClientId
        };
        self.emit_web();
    }

    /// Runs a Web API call in a task; the answer goes out as `{"event":"web","id":…}`.
    fn web_request<F, Fut>(&self, id: Value, call: F) -> Result<Value, CoreError>
    where
        F: FnOnce(WebApi) -> Fut + Send + 'static,
        Fut: std::future::Future<Output = Result<Value, CoreError>> + Send,
    {
        let api = self
            .web
            .clone()
            .ok_or_else(|| CoreError::new("webNotReady", "library not signed in"))?;
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let result = call(api).await;
            let _ = tx.send(Msg::Internal(Internal::WebResult { id, result }));
        });
        Ok(json!({ "pending": true }))
    }

    fn web_json(&self) -> Value {
        json!({
            "state": self.web_state.name(),
            "clientId": self.stored.client_id,
            "redirectUri": auth::REDIRECT_URI,
            "user": self.user,
            "loginUrl": self.login.as_ref().map(|l| l.url.clone()),
            "helperUrl": self.login.as_ref().and_then(|l| l.helper_url.clone()),
            "error": self.web_error.as_ref().map(CoreError::to_json),
        })
    }

    fn emit_web(&self) {
        let mut event = self.web_json();
        event["event"] = json!("webState");
        self.emit(event);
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
                    self.start_update_timer();
                }
                Err(e) => self.fail(e),
            },
            Internal::UpdateCheck => self.update_check(),
            Internal::UpdateRemote(result) => self.update_remote(result),
            Internal::Updated(result) => {
                self.updating = false;
                match result {
                    Ok(v) => {
                        log::info!("engine: updated to {} in the background", v.version);
                        let urgent = self
                            .version
                            .as_ref()
                            .map(|old| old.expires_in_days(engine::today()) <= 3)
                            .unwrap_or(true);
                        self.version = Some(v);
                        let playing =
                            matches!(self.player.status.as_str(), "playing" | "buffering");
                        if self.daemon.is_none() || (urgent && !playing) {
                            self.start_engine();
                        } else if urgent {
                            self.restart_pending = true;
                        }
                        // Otherwise the new build runs from the next app start on.
                        self.emit_engine();
                    }
                    Err(e) => log::warn!("engine: background update failed ({})", e.kind),
                }
            }
            Internal::Engine { generation, report } => {
                if generation == self.generation {
                    self.engine_report(report);
                }
            }
            Internal::WebCode { generation, result } => {
                if generation == self.web_generation {
                    match result {
                        Ok(code) => self.web_exchange(code),
                        Err(e) => self.web_cancel(Some(e)),
                    }
                }
            }
            Internal::WebTokens { generation, result } => {
                if generation == self.web_generation {
                    match result {
                        Ok(tokens) => self.web_signed_in(tokens),
                        Err(e) => self.web_cancel(Some(e)),
                    }
                }
            }
            Internal::WebRefresh(refresh) => {
                if self.web.is_some() && self.stored.web_refresh.as_deref() != Some(&refresh) {
                    self.stored.web_refresh = Some(refresh);
                    self.save_stored();
                }
            }
            Internal::WebProfile { generation, result } => {
                if generation == self.web_generation {
                    match result {
                        Ok(user) => {
                            log::info!("library: profile loaded");
                            self.user = Some(user);
                            self.web_error = None;
                        }
                        Err(e) => self.web_failed(e),
                    }
                    self.emit_web();
                }
            }
            Internal::CoverSaved { uri, file } => {
                self.history.set_image_file(&uri, &file);
                self.history.save(&self.history_path);
            }
            Internal::CacheCleared => {
                log::info!("offline: cache cleared");
                self.start_engine();
            }
            Internal::PlayFallback(uri) => {
                if let Err(e) = self.play(uri.as_deref()) {
                    self.player.error = Some(e);
                }
                self.emit_player();
            }
            Internal::WebResult { id, result } => {
                if let Err(e) = &result {
                    if matches!(e.kind, "invalidGrant" | "invalidClient") {
                        self.web_failed(e.clone());
                        self.emit_web();
                    }
                }
                let event = match result {
                    Ok(r) => json!({ "event": "web", "id": id, "ok": true, "result": r }),
                    Err(e) => {
                        json!({ "event": "web", "id": id, "ok": false, "error": e.to_json() })
                    }
                };
                self.emit(event);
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
                let before_uri = self.player.track.as_ref().map(|t| t.uri.clone());
                let before_near_end = self.near_end(1500);
                let auth_changed = self.player.apply(&event);
                self.after_engine_event(before_uri, before_near_end);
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
                match kind.as_str() {
                    "auth_state" => {}
                    "queue_changed" => self.emit_queue(),
                    _ => self.emit_player(),
                }
                // A new song moves the queue; ask for more than the 10 entries a broadcast has.
                if kind == "track_changed" {
                    if let Some(d) = &self.daemon {
                        d.command("get_queue", json!({ "limit": QUEUE_LIMIT }));
                    }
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
            "hasKey": self.stored.api_key.is_some(),
            "signedInBefore": self.settings.signed_in_before,
            "offlineOnly": self.offline_only(),
            "offlineMode": self.settings.offline_mode,
            "updating": self.updating,
            "loggedIn": self.player.logged_in,
            "active": self.player.active,
            "deviceName": soloist::DEVICE_NAME,
            // Lets the bridge claim the "player" audio resource for the engine's stream.
            "pid": self.daemon.as_ref().and_then(Daemon::pid),
            "error": self.error.as_ref().map(CoreError::to_json),
        })
    }

    fn emit_engine(&self) {
        let mut event = self.engine_json();
        event["event"] = json!("engine");
        self.emit(event);
    }

    fn emit_queue(&self) {
        let mut event = if self.player.queue.is_object() {
            self.player.queue.clone()
        } else {
            json!({ "previous": [], "upcoming": [] })
        };
        event["event"] = json!("queue");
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
        assert_eq!(
            stored.api_key.as_deref(),
            Some("spak_abcdefghijklmnopqrstuvwxyz")
        );
        // Not installed: no engine run, but the key is known.
        let engine = ev.iter().rfind(|e| e["event"] == "engine").unwrap();
        assert_eq!(engine["state"], "missing");
        assert_eq!(
            app.handle(r#"{"id":4,"cmd":"engineState"}"#)["result"]["hasKey"],
            true
        );
    }

    #[test]
    fn library_sign_in_steps() {
        let (mut app, rx) = app();
        app.handle(
            r#"{"id":1,"cmd":"init","secret":"{\"apiKey\":\"spak_abcdefghijklmnopqrstuvwxyz\"}"}"#,
        );
        let web = events(&rx)
            .into_iter()
            .rfind(|e| e["event"] == "webState")
            .unwrap();
        assert_eq!(web["state"], "noClientId");
        assert_eq!(
            app.handle(r#"{"id":2,"cmd":"webLogin"}"#)["error"]["kind"],
            "invalidClientId"
        );
        assert_eq!(
            app.handle(r#"{"id":3,"cmd":"setClientId","clientId":"nope"}"#)["error"]["kind"],
            "invalidClientId"
        );
        let r = app.handle(
            r#"{"id":4,"cmd":"setClientId","clientId":"0123456789abcdef0123456789abcdef"}"#,
        );
        assert_eq!(r["ok"], true);
        let ev = events(&rx);
        // Stored together with the Soloist key.
        let secret = ev.iter().rfind(|e| e["event"] == "secret").unwrap();
        let stored: Stored = serde_json::from_str(secret["data"].as_str().unwrap()).unwrap();
        assert!(stored.api_key.is_some());
        assert_eq!(
            stored.client_id.as_deref(),
            Some("0123456789abcdef0123456789abcdef")
        );
        let web = ev.iter().rfind(|e| e["event"] == "webState").unwrap();
        assert_eq!(web["state"], "signedOut");
        // Not signed in: no search, no paste.
        assert_eq!(
            app.handle(r#"{"id":5,"cmd":"search","query":"x"}"#)["error"]["kind"],
            "webNotReady"
        );
        assert_eq!(
            app.handle(r#"{"id":6,"cmd":"webLoginPaste","url":"x"}"#)["error"]["kind"],
            "badPaste"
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
