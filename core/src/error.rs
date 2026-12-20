// SPDX-License-Identifier: GPL-3.0-only
//! Errors with a stable `kind` the UI translates; `message` is English detail for support.
//! Messages never contain tokens, e-mail addresses or Client IDs.

use serde_json::{json, Value};

#[derive(Debug, Clone, PartialEq)]
pub struct CoreError {
    pub kind: &'static str,
    pub message: String,
}

impl CoreError {
    pub fn new(kind: &'static str, message: impl Into<String>) -> Self {
        CoreError {
            kind,
            message: message.into(),
        }
    }

    pub fn to_json(&self) -> Value {
        json!({ "kind": self.kind, "message": self.message })
    }
}

impl From<reqwest::Error> for CoreError {
    fn from(e: reqwest::Error) -> Self {
        if e.is_timeout() || e.is_connect() || e.is_request() {
            CoreError::new("network", "no connection to Spotify")
        } else if e.is_decode() {
            CoreError::new("badResponse", "unexpected answer from Spotify")
        } else {
            CoreError::new("network", "request to Spotify failed")
        }
    }
}
