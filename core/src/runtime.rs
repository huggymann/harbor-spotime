// SPDX-License-Identifier: GPL-3.0-only
//! The core's own thread: a single-threaded tokio runtime that reads requests from a channel and
//! emits JSON events through an `EventSink`. Nothing here blocks the GUI thread.

use std::thread::JoinHandle;

use serde_json::json;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

use crate::app::{App, Internal};

/// Where events go. Called on the core thread; the bridge forwards to the GUI thread.
pub trait EventSink: Send + 'static {
    fn emit(&self, json: &str);
}

pub(crate) enum Msg {
    Request(String),
    Internal(Internal),
    Quit,
}

/// Start-up settings handed over by the bridge (JSON object).
#[derive(Debug, Default, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    /// App data directory (Sailjail: ~/.local/share/<org>/<app>).
    pub data_dir: String,
    /// Cache directory (Sailjail: ~/.cache/<org>/<app>).
    pub cache_dir: String,
}

pub struct Core {
    tx: UnboundedSender<Msg>,
    thread: Option<JoinHandle<()>>,
}

impl Core {
    pub fn start(config: Config, sink: Box<dyn EventSink>) -> std::io::Result<Core> {
        let (tx, rx) = unbounded_channel();
        let loop_tx = tx.clone();
        let thread = std::thread::Builder::new()
            .name("spotime-core".into())
            .spawn(move || {
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .expect("tokio runtime");
                rt.block_on(run(config, sink, loop_tx, rx));
            })?;
        Ok(Core {
            tx,
            thread: Some(thread),
        })
    }

    /// Queue a request; false if the core has already stopped.
    pub fn send(&self, request: String) -> bool {
        self.tx.send(Msg::Request(request)).is_ok()
    }

    /// Stop the core thread and wait for it. No events are emitted after this returns.
    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        let _ = self.tx.send(Msg::Quit);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Core {
    fn drop(&mut self) {
        self.shutdown();
    }
}

async fn run(
    config: Config,
    sink: Box<dyn EventSink>,
    tx: UnboundedSender<Msg>,
    mut rx: UnboundedReceiver<Msg>,
) {
    let mut app = App::new(&config, sink, tx);
    app.emit(json!({ "event": "started" }));
    while let Some(msg) = rx.recv().await {
        match msg {
            Msg::Quit => break,
            Msg::Request(text) => {
                let reply = app.handle(&text);
                app.emit(reply);
            }
            Msg::Internal(internal) => app.internal(internal),
        }
    }
    app.shutdown().await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::sync::{mpsc, Mutex};

    struct ChanSink(Mutex<mpsc::Sender<String>>);
    impl EventSink for ChanSink {
        fn emit(&self, json: &str) {
            let _ = self.0.lock().unwrap().send(json.to_owned());
        }
    }

    #[test]
    fn thread_round_trip() {
        let (tx, rx) = mpsc::channel();
        let core = Core::start(Config::default(), Box::new(ChanSink(Mutex::new(tx)))).unwrap();
        assert!(core.send(r#"{"id":3,"cmd":"version"}"#.into()));
        let started: Value = serde_json::from_str(&rx.recv().unwrap()).unwrap();
        assert_eq!(started["event"], "started");
        let reply: Value = serde_json::from_str(&rx.recv().unwrap()).unwrap();
        assert_eq!(reply["id"], 3);
        core.stop();
    }
}
