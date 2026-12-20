# 0001 — Sign-in: Spotify's page inside the app, librespot's login, optional own Client ID

**Context.**
- Spotify no longer accepts username/password from third-party clients (librespot: password
  login "deprecated and no longer supported"); OAuth on Spotify's own page is the only way.
- The user wants to sign in *inside the app* with e-mail + password or the e-mailed code, and
  stay signed in across restarts.
- librespot's access-point session refuses tokens of self-registered apps; it accepts tokens for
  librespot's built-in client ID with scope `streaming`. `GET /me` no longer reports Premium.

**Decision.**
- "Sign in with Spotify" opens Spotify's authorize page for librespot's client ID (from
  `SessionConfig::default()`, PKCE, redirect `http://127.0.0.1:5588/login`, scope `streaming`) in
  a Sailfish WebView page in the app (`WebLoginPage.qml`, Sailjail `WebView`). Spotime never sees
  the password. The system browser stays available under Advanced.
- The session connects; its `type` attribute says Premium/Free. Reusable credentials
  (`username` + `auth_data`, STORED_SPOTIFY_CREDENTIALS) + device ID go to Sailfish Secrets as one
  blob and log in at the next start without any page.
- Web API (profile now, library/search in Stage 3): a token from the session's token provider.
  Optional fallback under Advanced: the user's own Client ID — then its authorization runs first
  (redirect `/callback`, Web API scopes) and redirects on to the playback step; its refresh
  token is stored in the same blob.

**Consequences.**
- One sign-in, no developer setup for most users.
- The session token's Web API quota is shared by all librespot users (per client ID); if
  Spotify throttles it ("too many requests"), the own Client ID is the way out.
- "Continue with Google" may not work in an embedded WebView (Google blocks them); e-mail +
  password and e-mail code do.

## Update 2026-12-19: device-code sign-in is the default

**Observed on the Xperia 10 III (SFOS 5.x):** Spotify's sign-in pages stay white after the e-mail
code, both in the app's WebView and in the Sailfish browser (Gecko is too old for them). The
authorize URL itself is correct (it works in a desktop browser).

**Tested:** `POST https://accounts.spotify.com/oauth2/device/authorize` with librespot's client ID
and scope `streaming` returns a user code and `verification_uri` `https://spotify.com/pair`
(RFC 8628). Spotify allows device authorization only for allowlisted client IDs; librespot's is.

**Decision:** "Sign in with Spotify" uses device authorization: the phone shows the code, the
user signs in at spotify.com/pair on any device with a current browser, the core polls the token
endpoint (`authorization_pending`, `slow_down`, `expired_token`, `access_denied`). The rest
(session, stored credentials, Premium from the session) is unchanged. The web sign-in on the
phone stays under Advanced for when Sailfish's browser engine catches up.

## Update 2026-12-20: Web API scopes in the device sign-in; library via the session

- The session's keymaster token (`hm://keymaster/token/authenticated`) is refused with 403
  ("Invalid request"). The device sign-in therefore asks for the Web API scopes itself
  (Spotify accepts them for librespot's client ID); its refresh token is stored and refreshed
  with that client ID at start.
- `GET /me` with that token answers 429: Spotify counts Web API requests per client ID, and
  every librespot-based player shares this one. Library, search and catalog will use the
  session's own channels (spclient/metadata) in Stage 3; an own Client ID stays optional.
