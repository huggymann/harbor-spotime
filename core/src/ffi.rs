// SPDX-License-Identifier: GPL-3.0-only
//! C ABI, mirrored by `include/spotime_core.h`. The only module allowed to use `unsafe`.
#![allow(unsafe_code)]

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::sync::Mutex;

use crate::runtime::{Config, Core, EventSink};

/// `void callback(const char *json, void *user_data)`: called on the core's thread; `json` is
/// valid only during the call.
pub type EventCallback = extern "C" fn(*const c_char, *mut c_void);

static CORE: Mutex<Option<Core>> = Mutex::new(None);

struct CallbackSink {
    callback: EventCallback,
    // The bridge's object; it outlives the core (spotime_core_stop joins the thread).
    user_data: usize,
}

impl EventSink for CallbackSink {
    fn emit(&self, json: &str) {
        if let Ok(text) = CString::new(json) {
            (self.callback)(text.as_ptr(), self.user_data as *mut c_void);
        }
    }
}

/// # Safety
/// `ptr` must be null or a valid NUL-terminated string.
unsafe fn read_str(ptr: *const c_char) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    CStr::from_ptr(ptr).to_str().ok().map(str::to_owned)
}

/// Starts the core. Returns 0 on success, -1 on bad arguments, -2 if already running,
/// -3 if the thread could not be started.
///
/// # Safety
/// `config_json` must be null or a valid NUL-terminated UTF-8 string.
#[no_mangle]
pub unsafe extern "C" fn spotime_core_start(
    config_json: *const c_char,
    callback: Option<EventCallback>,
    user_data: *mut c_void,
) -> c_int {
    crate::logging::init();
    let Some(callback) = callback else { return -1 };
    let config: Config = match read_str(config_json) {
        None => Config::default(),
        Some(text) => match serde_json::from_str(&text) {
            Ok(c) => c,
            Err(_) => return -1,
        },
    };
    let mut guard = CORE.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_some() {
        return -2;
    }
    let sink = CallbackSink {
        callback,
        user_data: user_data as usize,
    };
    match Core::start(config, Box::new(sink)) {
        Ok(core) => {
            *guard = Some(core);
            0
        }
        Err(_) => -3,
    }
}

/// Queues a JSON request. Returns 0 if queued, -1 on bad arguments, -2 if not running.
///
/// # Safety
/// `request_json` must be a valid NUL-terminated UTF-8 string.
#[no_mangle]
pub unsafe extern "C" fn spotime_core_send(request_json: *const c_char) -> c_int {
    let Some(text) = read_str(request_json) else {
        return -1;
    };
    let guard = CORE.lock().unwrap_or_else(|e| e.into_inner());
    match guard.as_ref() {
        Some(core) if core.send(text) => 0,
        _ => -2,
    }
}

/// Stops the core and waits for its thread; no callback runs after this returns.
#[no_mangle]
pub extern "C" fn spotime_core_stop() {
    let core = CORE.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(core) = core {
        core.stop();
    }
}
