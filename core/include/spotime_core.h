/* SPDX-License-Identifier: GPL-3.0-only
 * C ABI of spotime-core (core/src/ffi.rs). Requests and events are JSON objects:
 *   request:  {"id": 1, "cmd": "version", ...}
 *   reply:    {"event": "reply", "id": 1, "ok": true,  "result": {...}}
 *             {"event": "reply", "id": 1, "ok": false, "error": {"kind": "...", "message": "..."}}
 *   others:   {"event": "<name>", ...}   (e.g. "started")
 */
#ifndef SPOTIME_CORE_H
#define SPOTIME_CORE_H

#ifdef __cplusplus
extern "C" {
#endif

/* Called on the core's own thread; json is valid only during the call. */
typedef void (*spotime_event_cb)(const char *json, void *user_data);

/* 0 ok, -1 bad arguments, -2 already running, -3 no thread. */
int spotime_core_start(const char *config_json, spotime_event_cb callback, void *user_data);
/* 0 queued, -1 bad arguments, -2 not running. */
int spotime_core_send(const char *request_json);
/* Stops and joins the core thread; no callback runs after it returns. */
void spotime_core_stop(void);

#ifdef __cplusplus
}
#endif

#endif
