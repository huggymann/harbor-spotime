// SPDX-License-Identifier: GPL-3.0-only
//! OAuth 2.0 Authorization Code with PKCE against accounts.spotify.com, with a loopback
//! listener for the redirects. No client secret anywhere.
//!
//! The sign-in (docs/decisions/0001-login.md) is librespot's: its client ID (the one
//! `SessionConfig::default()` carries), redirect `/login`, scope `streaming` only. Optionally the
//! user's own Developer Dashboard Client ID comes first (redirect `/callback`, Web API scopes);
//! our listener then answers that redirect with a redirect to the playback step.

use std::time::{Duration, Instant};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::Rng;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::error::CoreError;

pub const REDIRECT_PORT: u16 = 5588;
pub const REDIRECT_URI: &str = "http://127.0.0.1:5588/callback";
pub const PLAYBACK_REDIRECT_URI: &str = "http://127.0.0.1:5588/login";
pub const PLAYBACK_SCOPES: &[&str] = &["streaming"];
const AUTHORIZE_URL: &str = "https://accounts.spotify.com/authorize";
const TOKEN_URL: &str = "https://accounts.spotify.com/api/token";
const DEVICE_URL: &str = "https://accounts.spotify.com/oauth2/device/authorize";
const DEVICE_GRANT: &str = "urn:ietf:params:oauth:grant-type:device_code";
/// Web API scopes: everything the later stages need, asked once.
pub const SCOPES: &[&str] = &[
    "user-read-private",
    "streaming",
    "user-library-read",
    "user-library-modify",
    "playlist-read-private",
    "playlist-read-collaborative",
    "playlist-modify-private",
    "playlist-modify-public",
    "user-read-playback-state",
    "user-modify-playback-state",
    "user-read-currently-playing",
    "user-read-recently-played",
    "user-top-read",
    "user-follow-read",
];
/// How long the listener waits for the browser.
pub const LOGIN_TIMEOUT: Duration = Duration::from_secs(600);

/// A Developer Dashboard Client ID: 32 hex digits.
pub fn valid_client_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

fn random_string(len: usize) -> String {
    const CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~";
    let mut rng = rand::rng();
    (0..len)
        .map(|_| CHARS[rng.random_range(0..CHARS.len())] as char)
        .collect()
}

pub struct Pkce {
    pub verifier: String,
    pub challenge: String,
}

impl Pkce {
    pub fn new() -> Self {
        Self::from_verifier(random_string(96))
    }

    pub fn from_verifier(verifier: String) -> Self {
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        Pkce {
            verifier,
            challenge,
        }
    }
}

pub fn random_state() -> String {
    random_string(32)
}

pub fn authorize_url(
    client_id: &str,
    redirect_uri: &str,
    scopes: &[&str],
    challenge: &str,
    state: &str,
) -> String {
    let scope = scopes.join(" ");
    url::Url::parse_with_params(
        AUTHORIZE_URL,
        &[
            ("client_id", client_id),
            ("response_type", "code"),
            ("redirect_uri", redirect_uri),
            ("code_challenge_method", "S256"),
            ("code_challenge", challenge),
            ("state", state),
            ("scope", scope.as_str()),
        ],
    )
    .expect("static URL")
    .to_string()
}

#[derive(Clone)]
pub struct Tokens {
    pub access: String,
    pub refresh: Option<String>,
    // Read when Web API calls renew the token (Stage 3).
    #[allow(dead_code)]
    pub expires_at: Instant,
}

impl std::fmt::Debug for Tokens {
    // Never print the tokens themselves.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tokens")
            .field("refresh", &self.refresh.is_some())
            .finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    expires_in: u64,
    refresh_token: Option<String>,
}

#[derive(Deserialize)]
struct TokenError {
    error: String,
    error_description: Option<String>,
}

pub(crate) fn parse_token_response(status: u16, body: &[u8]) -> Result<Tokens, CoreError> {
    if (200..300).contains(&status) {
        let r: TokenResponse = serde_json::from_slice(body)
            .map_err(|_| CoreError::new("badResponse", "unexpected token answer"))?;
        return Ok(Tokens {
            access: r.access_token,
            refresh: r.refresh_token,
            // Renew a minute early.
            expires_at: Instant::now() + Duration::from_secs(r.expires_in.saturating_sub(60)),
        });
    }
    match serde_json::from_slice::<TokenError>(body) {
        Ok(e) => {
            let kind = match e.error.as_str() {
                "invalid_grant" => "invalidGrant",
                "invalid_client" => "invalidClient",
                "invalid_request" => "invalidRequest",
                // Device authorization (RFC 8628) while polling.
                "authorization_pending" => "pending",
                "slow_down" => "slowDown",
                "expired_token" => "loginTimeout",
                "access_denied" => "accessDenied",
                _ => "authFailed",
            };
            Err(CoreError::new(
                kind,
                format!("{}: {}", e.error, e.error_description.unwrap_or_default()),
            ))
        }
        Err(_) => Err(CoreError::new(
            if status == 429 { "rateLimited" } else { "http" },
            format!("token endpoint answered {status}"),
        )),
    }
}

async fn post_token(http: &reqwest::Client, form: &[(&str, &str)]) -> Result<Tokens, CoreError> {
    let resp = http.post(TOKEN_URL).form(form).send().await?;
    let status = resp.status().as_u16();
    let body = resp.bytes().await?;
    parse_token_response(status, &body)
}

pub async fn exchange_code(
    http: &reqwest::Client,
    client_id: &str,
    redirect_uri: &str,
    code: &str,
    verifier: &str,
) -> Result<Tokens, CoreError> {
    post_token(
        http,
        &[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", redirect_uri),
            ("client_id", client_id),
            ("code_verifier", verifier),
        ],
    )
    .await
}

pub async fn refresh(
    http: &reqwest::Client,
    client_id: &str,
    refresh_token: &str,
) -> Result<Tokens, CoreError> {
    let mut tokens = post_token(
        http,
        &[
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
            ("client_id", client_id),
        ],
    )
    .await?;
    // Spotify may or may not rotate the refresh token.
    if tokens.refresh.is_none() {
        tokens.refresh = Some(refresh_token.to_owned());
    }
    Ok(tokens)
}

// ---- device authorization (RFC 8628): code shown here, sign-in on another device ----------

#[derive(Debug, Clone, Deserialize, serde::Serialize)]
pub struct DeviceStart {
    #[serde(skip_serializing)]
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    #[serde(default)]
    pub verification_uri_complete: String,
    pub expires_in: u64,
    #[serde(default = "default_interval")]
    pub interval: u64,
}

fn default_interval() -> u64 {
    5
}

pub(crate) fn parse_device_start(status: u16, body: &[u8]) -> Result<DeviceStart, CoreError> {
    if !(200..300).contains(&status) {
        return Err(match serde_json::from_slice::<TokenError>(body) {
            Ok(e) if e.error == "invalid_client" => CoreError::new(
                "invalidClient",
                "device sign-in not allowed for this client",
            ),
            _ => CoreError::new("http", format!("device sign-in answered {status}")),
        });
    }
    serde_json::from_slice(body)
        .map_err(|_| CoreError::new("badResponse", "unexpected device sign-in answer"))
}

pub async fn start_device(
    http: &reqwest::Client,
    client_id: &str,
    scopes: &[&str],
) -> Result<DeviceStart, CoreError> {
    let scope = scopes.join(" ");
    let resp = http
        .post(DEVICE_URL)
        .form(&[("client_id", client_id), ("scope", scope.as_str())])
        .send()
        .await?;
    let status = resp.status().as_u16();
    let body = resp.bytes().await?;
    parse_device_start(status, &body)
}

/// Polls until the user confirmed the code on another device (or it expired).
pub async fn poll_device(
    http: &reqwest::Client,
    client_id: &str,
    start: &DeviceStart,
) -> Result<Tokens, CoreError> {
    let mut interval = start.interval.max(1);
    let deadline = Instant::now() + Duration::from_secs(start.expires_in);
    loop {
        tokio::time::sleep(Duration::from_secs(interval)).await;
        if Instant::now() > deadline {
            return Err(CoreError::new("loginTimeout", "the code expired"));
        }
        let result = post_token(
            http,
            &[
                ("grant_type", DEVICE_GRANT),
                ("device_code", start.device_code.as_str()),
                ("client_id", client_id),
            ],
        )
        .await;
        match result {
            Ok(tokens) => return Ok(tokens),
            Err(e) if e.kind == "pending" => {}
            Err(e) if e.kind != "slowDown" && e.kind != "network" => {
                log::warn!("device sign-in: poll answered {} ({})", e.kind, e.message);
                return Err(e);
            }
            Err(e) if e.kind == "slowDown" => interval += 5,
            // A short network drop must not end the sign-in.
            Err(_) => log::warn!("device sign-in: poll failed on the network, retrying"),
        }
    }
}

// ---- loopback listener ---------------------------------------------------------------------

pub fn bind_listener() -> Result<TcpListener, CoreError> {
    let std = std::net::TcpListener::bind(("127.0.0.1", REDIRECT_PORT)).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AddrInUse {
            CoreError::new("portInUse", format!("port {REDIRECT_PORT} is in use"))
        } else {
            CoreError::new("listenFailed", format!("cannot listen on {REDIRECT_PORT}"))
        }
    })?;
    std.set_nonblocking(true)
        .map_err(|_| CoreError::new("listenFailed", "cannot set up the listener"))?;
    TcpListener::from_std(std).map_err(|_| CoreError::new("listenFailed", "cannot set up listener"))
}

/// The request target of an HTTP request head.
fn request_target(head: &str) -> Option<(&str, &str)> {
    let target = head.lines().next()?.split_whitespace().nth(1)?;
    Some(target.split_once('?').unwrap_or((target, "")))
}

/// What the browser brought to `path`. `None`: another path (favicon etc.).
pub(crate) fn parse_callback(
    head: &str,
    path: &str,
    expected_state: &str,
) -> Option<Result<String, CoreError>> {
    let (target_path, query) = request_target(head)?;
    if target_path != path {
        return None;
    }
    let (mut code, mut state, mut error) = (None, None, None);
    for (k, v) in url::form_urlencoded::parse(query.as_bytes()) {
        match k.as_ref() {
            "code" => code = Some(v.into_owned()),
            "state" => state = Some(v.into_owned()),
            "error" => error = Some(v.into_owned()),
            _ => {}
        }
    }
    if state.as_deref() != Some(expected_state) {
        return Some(Err(CoreError::new(
            "stateMismatch",
            "callback from another sign-in attempt",
        )));
    }
    if let Some(error) = error {
        let kind = if error == "access_denied" {
            "accessDenied"
        } else {
            "authFailed"
        };
        return Some(Err(CoreError::new(kind, error)));
    }
    Some(code.ok_or_else(|| CoreError::new("badCallback", "callback without code")))
}

const PAGE_OK: &str = "Signed in. You can close this tab and return to Spotime.";
const PAGE_FAILED: &str = "Sign-in did not work. Return to Spotime for details.";

async fn respond(stream: &mut TcpStream, status: &str, text: &str) {
    let body = format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width\"><title>Spotime</title></head>\
         <body style=\"font-family:sans-serif;text-align:center;padding-top:30vh\">\
         <h2>Spotime</h2><p>{text}</p></body></html>"
    );
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\n\
         Content-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes()).await;
    let _ = stream.write_all(body.as_bytes()).await;
    let _ = stream.shutdown().await;
}

async fn read_head(stream: &mut TcpStream) -> Option<String> {
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    let read = async {
        loop {
            let n = stream.read(&mut chunk).await.ok()?;
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&chunk[..n]);
            if buf.windows(4).any(|w| w == b"\r\n\r\n") || buf.len() > 16 * 1024 {
                break;
            }
        }
        Some(())
    };
    tokio::time::timeout(Duration::from_secs(10), read)
        .await
        .ok()??;
    String::from_utf8(buf).ok()
}

async fn respond_redirect(stream: &mut TcpStream, location: &str) {
    let head = format!(
        "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\n\
         Connection: close\r\nCache-Control: no-store\r\n\r\n"
    );
    let _ = stream.write_all(head.as_bytes()).await;
    let _ = stream.shutdown().await;
}

/// One trip through the sign-in page. With `web_state` (the user's own Client ID): `/callback`
/// is answered with a redirect to `playback_url`, whose answer lands on `/login`. Without:
/// the sign-in starts at `playback_url` and only `/login` is expected.
/// Returns (web code, playback code).
pub async fn wait_for_codes(
    listener: &TcpListener,
    web_state: Option<&str>,
    playback_url: &str,
    playback_state: &str,
) -> Result<(Option<String>, String), CoreError> {
    let mut web_code: Option<String> = None;
    loop {
        let (mut stream, _) = listener
            .accept()
            .await
            .map_err(|_| CoreError::new("listenFailed", "listener failed"))?;
        let Some(head) = read_head(&mut stream).await else {
            log::warn!("sign-in listener: unreadable request");
            continue;
        };
        // The path only: the query carries the authorization code.
        let path = request_target(&head).map(|(p, _)| p).unwrap_or("?");
        log::info!("sign-in listener: request for {path}");
        if let Some(state) = web_state {
            if let Some(result) = parse_callback(&head, "/callback", state) {
                match result {
                    Ok(code) => {
                        web_code = Some(code);
                        respond_redirect(&mut stream, playback_url).await;
                        continue;
                    }
                    Err(e) => {
                        respond(&mut stream, "200 OK", PAGE_FAILED).await;
                        return Err(e);
                    }
                }
            }
        }
        if let Some(result) = parse_callback(&head, "/login", playback_state) {
            let result = match result {
                Ok(_) if web_state.is_some() && web_code.is_none() => {
                    Err(CoreError::new("badCallback", "playback step came first"))
                }
                Ok(playback) => Ok((web_code.take(), playback)),
                Err(e) => Err(e),
            };
            let text = if result.is_ok() { PAGE_OK } else { PAGE_FAILED };
            respond(&mut stream, "200 OK", text).await;
            return result;
        }
        respond(&mut stream, "404 Not Found", "Not found.").await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_rfc7636_example() {
        let p = Pkce::from_verifier("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk".into());
        assert_eq!(p.challenge, "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        let fresh = Pkce::new();
        assert!((43..=128).contains(&fresh.verifier.len()));
    }

    #[test]
    fn client_id_check() {
        assert!(valid_client_id("0123456789abcdef0123456789ABCDEF"));
        assert!(!valid_client_id("0123456789abcdef0123456789abcde"));
        assert!(!valid_client_id("0123456789abcdef0123456789abcdeg"));
    }

    #[test]
    fn url_has_everything() {
        let u = url::Url::parse(&authorize_url("abc", REDIRECT_URI, SCOPES, "chal", "st")).unwrap();
        let q: std::collections::HashMap<_, _> = u.query_pairs().into_owned().collect();
        assert_eq!(q["client_id"], "abc");
        assert_eq!(q["redirect_uri"], REDIRECT_URI);
        assert_eq!(q["code_challenge_method"], "S256");
        assert_eq!(q["state"], "st");
        assert!(q["scope"].contains("streaming"));
    }

    #[test]
    fn callback_parsing() {
        let ok = "GET /callback?code=AQB%2Fx&state=s1 HTTP/1.1\r\nHost: x\r\n\r\n";
        assert_eq!(
            parse_callback(ok, "/callback", "s1").unwrap().unwrap(),
            "AQB/x"
        );
        assert!(parse_callback(ok, "/login", "s1").is_none());
        assert_eq!(
            parse_callback(ok, "/callback", "s2")
                .unwrap()
                .unwrap_err()
                .kind,
            "stateMismatch"
        );
        let denied = "GET /callback?error=access_denied&state=s1 HTTP/1.1\r\n\r\n";
        assert_eq!(
            parse_callback(denied, "/callback", "s1")
                .unwrap()
                .unwrap_err()
                .kind,
            "accessDenied"
        );
        assert!(parse_callback("GET /favicon.ico HTTP/1.1\r\n\r\n", "/callback", "s1").is_none());
    }

    #[test]
    fn device_answers() {
        let d = parse_device_start(
            200,
            br#"{"device_code":"dc","user_code":"UJ4TH3","verification_uri":"https://spotify.com/pair","verification_uri_complete":"https://spotify.com/pair?code=UJ4TH3","expires_in":3599,"interval":5}"#,
        )
        .unwrap();
        assert_eq!(d.user_code, "UJ4TH3");
        // The device code never goes to the UI.
        assert!(!serde_json::to_string(&d).unwrap().contains("dc"));
        let pending = parse_token_response(400, br#"{"error":"authorization_pending"}"#);
        assert_eq!(pending.unwrap_err().kind, "pending");
        let slow = parse_token_response(400, br#"{"error":"slow_down"}"#);
        assert_eq!(slow.unwrap_err().kind, "slowDown");
    }

    #[test]
    fn token_answers() {
        let t = parse_token_response(
            200,
            br#"{"access_token":"a","token_type":"Bearer","expires_in":3600,"refresh_token":"r","scope":"x"}"#,
        )
        .unwrap();
        assert_eq!(t.access, "a");
        assert_eq!(t.refresh.as_deref(), Some("r"));
        assert!(!format!("{t:?}").contains("\"a\""));
        let e = parse_token_response(
            400,
            br#"{"error":"invalid_grant","error_description":"Refresh token revoked"}"#,
        )
        .unwrap_err();
        assert_eq!(e.kind, "invalidGrant");
        assert_eq!(
            parse_token_response(502, b"<html>").unwrap_err().kind,
            "http"
        );
    }

    async fn get(port: u16, path: &str) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        s.write_all(format!("GET {path} HTTP/1.1\r\n\r\n").as_bytes())
            .await
            .unwrap();
        let mut r = String::new();
        s.read_to_string(&mut r).await.unwrap();
        r
    }

    #[tokio::test(flavor = "current_thread")]
    async fn listener_round_trip() {
        // A free port of our own instead of 5588, so tests can run while the app does.
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let browser = tokio::spawn(async move {
            assert!(get(port, "/favicon.ico").await.starts_with("HTTP/1.1 404"));
            let r = get(port, "/callback?code=W&state=S1").await;
            assert!(r.starts_with("HTTP/1.1 302"));
            assert!(r.contains("Location: https://example.invalid/b"));
            assert!(get(port, "/login?code=P&state=S2")
                .await
                .contains("Signed in"));
        });
        let codes = wait_for_codes(&listener, Some("S1"), "https://example.invalid/b", "S2")
            .await
            .unwrap();
        assert_eq!(codes, (Some("W".to_string()), "P".to_string()));
        browser.await.unwrap();
    }

    #[tokio::test(flavor = "current_thread")]
    async fn listener_playback_only() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let browser = tokio::spawn(async move {
            assert!(get(port, "/login?code=P&state=S2")
                .await
                .contains("Signed in"));
        });
        let codes = wait_for_codes(&listener, None, "https://example.invalid/b", "S2")
            .await
            .unwrap();
        assert_eq!(codes, (None, "P".to_string()));
        browser.await.unwrap();
    }
}
