// SPDX-License-Identifier: GPL-3.0-only
//! spotime-core: everything that is not UI. The Qt bridge talks to it only through the C ABI in
//! `ffi.rs` (JSON requests in, JSON events out); see `include/spotime_core.h`.
#![deny(unsafe_code)]

mod app;
// OAuth (PKCE, device code, refresh) and the Web API: unused until Stage 3 brings library and
// search with the user's own Client ID; kept with their tests.
#[allow(dead_code)]
mod auth;
mod engine;
mod error;
pub mod ffi;
mod logging;
mod offline;
mod runtime;
mod soloist;
#[allow(dead_code)]
mod webapi;

pub use runtime::{Core, EventSink};
