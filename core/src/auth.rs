// SPDX-License-Identifier: GPL-3.0-only
//! OAuth 2.0 Authorization Code with PKCE against accounts.spotify.com for the Web API (library,
//! search), with the user's own Developer Dashboard Client ID. No client secret anywhere.
//!
//! The redirect goes to `http://127.0.0.1:5588/callback`. Signed in on the phone, our loopback
//! listener receives it. Spotify's pages often do not render in Sailfish's browser, so the
//! sign-in can also happen on another device: its browser then fails to open that address, and
//! the user pastes the address into the app (`parse_pasted`).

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
const AUTHORIZE_URL: &str = "https://accounts.spotify.com/authorize";
const TOKEN_URL: &str = "https://accounts.spotify.com/api/token";
/// Web API scopes: everything the later stages need, asked once.
pub const SCOPES: &[&str] = &[
    "user-read-private",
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
/// How long a sign-in waits for the browser.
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

/// Waits for the browser on this phone to come back to `/callback`; returns the code.
pub async fn wait_for_code(listener: &TcpListener, state: &str) -> Result<String, CoreError> {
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
        if let Some(result) = parse_callback(&head, "/callback", state) {
            let text = if result.is_ok() { PAGE_OK } else { PAGE_FAILED };
            respond(&mut stream, "200 OK", text).await;
            return result;
        }
        respond(&mut stream, "404 Not Found", "Not found.").await;
    }
}

/// The address the other device's browser ended on (`http://127.0.0.1:5588/callback?code=…`),
/// pasted by the user; returns the code.
pub fn parse_pasted(text: &str, state: &str) -> Result<String, CoreError> {
    let bad = || CoreError::new("badPaste", "not the address from the end of the sign-in");
    let text = text.trim();
    let start = text.find("/callback?").ok_or_else(bad)?;
    let head = format!("GET {} HTTP/1.1\r\n\r\n", &text[start..]);
    parse_callback(&head, "/callback", state).ok_or_else(bad)?
}

// ---- helper page on the Wi-Fi --------------------------------------------------------------
//
// Spotify's sign-in pages often stay blank in Sailfish's browser, and the sign-in link is too
// long to copy between devices. While a sign-in runs, a small page on the phone's Wi-Fi address
// (random path) offers the link to another device's browser and takes the address that browser
// ends on. Only during a sign-in; nothing else is served.

pub const HELPER_PORT: u16 = 5589;

/// The phone's address on the local network, if any (no packet is sent).
pub fn lan_ip() -> Option<std::net::IpAddr> {
    let socket = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    let ip = socket.local_addr().ok()?.ip();
    match ip {
        std::net::IpAddr::V4(v4) if v4.is_private() => Some(ip),
        _ => None,
    }
}

pub async fn bind_helper() -> Result<TcpListener, CoreError> {
    TcpListener::bind(("0.0.0.0", HELPER_PORT))
        .await
        .map_err(|_| CoreError::new("listenFailed", format!("cannot listen on {HELPER_PORT}")))
}

fn html_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn helper_page(token: &str, auth_url: &str, error: Option<&str>) -> String {
    let error = error
        .map(|e| format!("<p style=\"color:#c00\">{}</p>", html_escape(e)))
        .unwrap_or_default();
    format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width\"><title>Spotime sign-in</title>\
         </head><body style=\"font-family:sans-serif;max-width:40em;margin:3em auto;padding:0 1em\">\
         <h2>Spotime: library sign-in</h2>\
         <p><b>1.</b> <a href=\"{url}\" target=\"_blank\" rel=\"noreferrer\">Sign in with Spotify</a> \
         (opens in a new tab).</p>\
         <p><b>2.</b> After signing in, the new tab shows an error page whose address starts with \
         <code>http://127.0.0.1:5588/callback</code>. Copy that whole address and paste it here:</p>\
         {error}<form method=\"get\" action=\"/{token}/done\">\
         <input name=\"address\" style=\"width:100%;font-size:1em\" autocomplete=\"off\">\
         <p><button type=\"submit\" style=\"font-size:1em\">Done</button></p></form>\
         </body></html>",
        url = html_escape(auth_url),
    )
}

async fn respond_html(stream: &mut TcpStream, status: &str, body: &str) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\n\
         Content-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\
         Referrer-Policy: no-referrer\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes()).await;
    let _ = stream.write_all(body.as_bytes()).await;
    let _ = stream.shutdown().await;
}

/// Serves the helper page until the other device hands in a valid address; returns the code.
pub async fn serve_helper(
    listener: &TcpListener,
    token: &str,
    auth_url: &str,
    state: &str,
) -> Result<String, CoreError> {
    let page = format!("/{token}");
    let done = format!("/{token}/done");
    loop {
        let (mut stream, _) = listener
            .accept()
            .await
            .map_err(|_| CoreError::new("listenFailed", "helper failed"))?;
        let Some(head) = read_head(&mut stream).await else {
            continue;
        };
        let Some((path, query)) = request_target(&head) else {
            continue;
        };
        if path == page {
            log::info!("sign-in helper: page opened");
            respond_html(&mut stream, "200 OK", &helper_page(token, auth_url, None)).await;
        } else if path == done {
            let address = url::form_urlencoded::parse(query.as_bytes())
                .find(|(k, _)| k == "address")
                .map(|(_, v)| v.into_owned())
                .unwrap_or_default();
            match parse_pasted(&address, state) {
                Ok(code) => {
                    respond(
                        &mut stream,
                        "200 OK",
                        "Done. Spotime finishes the sign-in now; you can close this tab.",
                    )
                    .await;
                    return Ok(code);
                }
                Err(e) if e.kind == "accessDenied" => {
                    respond(&mut stream, "200 OK", PAGE_FAILED).await;
                    return Err(e);
                }
                Err(_) => {
                    let msg = "That is not the address from the end of the sign-in. Try again.";
                    respond_html(
                        &mut stream,
                        "200 OK",
                        &helper_page(token, auth_url, Some(msg)),
                    )
                    .await;
                }
            }
        } else {
            respond(&mut stream, "404 Not Found", "Not found.").await;
        }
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
        assert!(q["scope"].contains("user-library-read"));
    }

    #[test]
    fn callback_parsing() {
        let ok = "GET /callback?code=AQB%2Fx&state=s1 HTTP/1.1\r\nHost: x\r\n\r\n";
        assert_eq!(
            parse_callback(ok, "/callback", "s1").unwrap().unwrap(),
            "AQB/x"
        );
        assert!(parse_callback(ok, "/other", "s1").is_none());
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
            assert!(get(port, "/callback?code=W&state=S1")
                .await
                .contains("Signed in"));
        });
        assert_eq!(wait_for_code(&listener, "S1").await.unwrap(), "W");
        browser.await.unwrap();
    }

    #[test]
    fn pasted_address() {
        let url = "http://127.0.0.1:5588/callback?code=AQB%2Fx&state=s1";
        assert_eq!(parse_pasted(url, "s1").unwrap(), "AQB/x");
        assert_eq!(parse_pasted(&format!("  {url}\n"), "s1").unwrap(), "AQB/x");
        // Without the scheme, as some address bars copy it.
        assert_eq!(
            parse_pasted("127.0.0.1:5588/callback?code=C&state=s1", "s1").unwrap(),
            "C"
        );
        assert_eq!(parse_pasted(url, "s2").unwrap_err().kind, "stateMismatch");
        assert_eq!(parse_pasted("hello", "s1").unwrap_err().kind, "badPaste");
        assert_eq!(
            parse_pasted(
                "http://127.0.0.1:5588/callback?error=access_denied&state=s1",
                "s1"
            )
            .unwrap_err()
            .kind,
            "accessDenied"
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn helper_page_round_trip() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let browser = tokio::spawn(async move {
            assert!(get(port, "/other").await.starts_with("HTTP/1.1 404"));
            let page = get(port, "/T0K").await;
            // The sign-in link, HTML-escaped.
            assert!(page.contains("https://accounts.example/a?x=1&amp;y=2"));
            let bad = get(port, "/T0K/done?address=hello").await;
            assert!(bad.contains("not the address"));
            let ok = get(
                port,
                "/T0K/done?address=http%3A%2F%2F127.0.0.1%3A5588%2Fcallback%3Fcode%3DC9%26state%3DS",
            )
            .await;
            assert!(ok.contains("Done."));
        });
        let code = serve_helper(&listener, "T0K", "https://accounts.example/a?x=1&y=2", "S")
            .await
            .unwrap();
        assert_eq!(code, "C9");
        browser.await.unwrap();
    }
}
