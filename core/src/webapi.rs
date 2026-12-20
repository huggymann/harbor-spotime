// SPDX-License-Identifier: GPL-3.0-only
//! Spotify Web API client (api.spotify.com). Stage 1: the user's profile.

use serde::{Deserialize, Serialize};

use crate::error::CoreError;

const API: &str = "https://api.spotify.com/v1";

/// The profile as the UI gets it.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct User {
    pub id: String,
    pub name: String,
    /// "premium", "free", "open", or "" when Spotify leaves it out.
    pub product: String,
    pub image: String,
}

#[derive(Deserialize)]
struct Image {
    url: String,
}

#[derive(Deserialize)]
struct MeResponse {
    id: String,
    display_name: Option<String>,
    product: Option<String>,
    #[serde(default)]
    images: Vec<Image>,
}

pub(crate) fn api_error(status: u16, body: &[u8]) -> CoreError {
    let text = String::from_utf8_lossy(body);
    match status {
        401 => CoreError::new("unauthorized", "access token rejected"),
        // Development-mode apps only admit the users listed in the dashboard.
        403 if text.contains("not registered") || text.contains("User not") => CoreError::new(
            "notAllowlisted",
            "account not added to the app's user list in the Developer Dashboard",
        ),
        403 => CoreError::new("forbidden", "Spotify refused the request"),
        429 => CoreError::new("rateLimited", "too many requests"),
        _ => CoreError::new("http", format!("Web API answered {status}")),
    }
}

pub(crate) fn parse_me(body: &[u8]) -> Result<User, CoreError> {
    let me: MeResponse = serde_json::from_slice(body)
        .map_err(|_| CoreError::new("badResponse", "unexpected profile answer"))?;
    Ok(User {
        name: me
            .display_name
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| me.id.clone()),
        id: me.id,
        product: me.product.unwrap_or_default(),
        // Spotify lists the largest first.
        image: me
            .images
            .into_iter()
            .next()
            .map(|i| i.url)
            .unwrap_or_default(),
    })
}

pub async fn me(http: &reqwest::Client, access: &str) -> Result<User, CoreError> {
    let resp = http
        .get(format!("{API}/me"))
        .bearer_auth(access)
        .send()
        .await?;
    let status = resp.status().as_u16();
    let body = resp.bytes().await?;
    if !(200..300).contains(&status) {
        return Err(api_error(status, &body));
    }
    parse_me(&body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile() {
        let u = parse_me(
            br#"{"id":"u1","display_name":"Ann","product":"premium",
            "images":[{"url":"https://i/big","height":300},{"url":"https://i/small"}]}"#,
        )
        .unwrap();
        assert_eq!(u.name, "Ann");
        assert_eq!(u.product, "premium");
        assert_eq!(u.image, "https://i/big");
        let bare = parse_me(br#"{"id":"u2","display_name":null}"#).unwrap();
        assert_eq!(bare.name, "u2");
        assert_eq!(bare.product, "");
    }

    #[test]
    fn errors() {
        assert_eq!(
            api_error(403, br#"{"error":{"status":403,"message":"User not registered in the Developer Dashboard"}}"#).kind,
            "notAllowlisted"
        );
        assert_eq!(api_error(401, b"").kind, "unauthorized");
    }
}
