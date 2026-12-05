//! Estado compartido entre la interfaz, la red, la voz y los atajos.
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use serde_json::Value;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::Notify;

use crate::win;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Status {
    Offline,
    Idle,
    Listening,
    Thinking,
    Speaking,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    User,
    Jarvis,
    Tool,
    Sys,
    Err,
}

#[derive(Clone, Default)]
pub struct Config {
    pub url: String,
    pub token: String,
}

pub struct Inner {
    pub status: Status,
    pub log: VecDeque<(Kind, String, String)>,
    pub mic_ok: bool,
}

pub struct Shared {
    pub inner: Mutex<Inner>,
    pub config: Mutex<Config>,
    pub ctx: OnceLock<eframe::egui::Context>,
    pub mic_on: AtomicBool,
    pub busy: AtomicBool,
    pub trigger: AtomicBool,
    pub voice: bool,
    pub reconnect: Notify,
    pub tx: UnboundedSender<Value>,
}

impl Shared {
    pub fn new(cfg: Config, voice: bool, tx: UnboundedSender<Value>) -> Self {
        Shared {
            inner: Mutex::new(Inner { status: Status::Offline, log: VecDeque::new(), mic_ok: voice }),
            config: Mutex::new(cfg),
            ctx: OnceLock::new(),
            mic_on: AtomicBool::new(voice),
            busy: AtomicBool::new(false),
            trigger: AtomicBool::new(false),
            voice,
            reconnect: Notify::new(),
            tx,
        }
    }

    pub fn wake(&self) {
        if let Some(c) = self.ctx.get() {
            c.request_repaint();
        }
    }

    pub fn log(&self, kind: Kind, text: &str) {
        if let Ok(mut g) = self.inner.lock() {
            g.log.push_back((kind, win::now_hms(), text.to_string()));
            while g.log.len() > 400 {
                g.log.pop_front();
            }
        }
        self.wake();
    }

    pub fn set_status(&self, s: Status) {
        if let Ok(mut g) = self.inner.lock() {
            g.status = s;
        }
        self.wake();
    }

    pub fn status(&self) -> Status {
        self.inner.lock().map(|g| g.status).unwrap_or(Status::Offline)
    }

    pub fn submit(&self, v: Value) {
        let _ = self.tx.send(v);
    }

    pub fn listen_now(&self) {
        if self.voice {
            self.trigger.store(true, Ordering::SeqCst);
        } else {
            self.log(Kind::Err, "El microfono no esta activo.");
        }
    }
}

// ---- configuracion en disco (mismo formato que la version de Python) ----
pub fn config_path() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_default();
    base.join("Jarvis").join("config.json")
}

pub fn normalize_url(u: &str) -> String {
    let mut u = u.trim().trim_end_matches('/').to_string();
    if let Some(r) = u.strip_prefix("https://") {
        u = format!("wss://{}", r);
    } else if let Some(r) = u.strip_prefix("http://") {
        u = format!("ws://{}", r);
    } else if !(u.starts_with("ws://") || u.starts_with("wss://")) {
        u = format!("wss://{}", u);
    }
    if u.ends_with("/ws") {
        u
    } else {
        format!("{}/ws", u)
    }
}

pub fn load_config() -> Config {
    let mut url = String::new();
    let mut token = String::new();
    if let Ok(text) = std::fs::read_to_string(config_path()) {
        if let Ok(v) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) {
            url = v["url"].as_str().unwrap_or("").to_string();
            token = v["token"].as_str().unwrap_or("").to_string();
        }
    }
    if let Ok(u) = std::env::var("JARVIS_URL") {
        if !u.is_empty() {
            url = u;
        }
    }
    if let Ok(t) = std::env::var("JARVIS_TOKEN") {
        if !t.is_empty() {
            token = t;
        }
    }
    Config { url: if url.is_empty() { url } else { normalize_url(&url) }, token }
}

pub fn save_config(url: &str, token: &str) -> std::io::Result<()> {
    let p = config_path();
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    let v = serde_json::json!({ "url": normalize_url(url), "token": token.trim() });
    std::fs::write(p, v.to_string())
}

// ---- arranque con Windows ----
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

pub fn autostart_enabled() -> bool {
    use winreg::enums::*;
    use winreg::RegKey;
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(RUN_KEY, KEY_READ)
        .and_then(|k| k.get_value::<String, _>("Jarvis"))
        .is_ok()
}

pub fn set_autostart(on: bool) -> Result<bool, String> {
    use winreg::enums::*;
    use winreg::RegKey;
    let key = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(RUN_KEY, KEY_SET_VALUE)
        .map_err(|e| e.to_string())?;
    if on {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        key.set_value("Jarvis", &format!("\"{}\" --minimized", exe.display()))
            .map_err(|e| e.to_string())?;
    } else {
        let _ = key.delete_value("Jarvis");
    }
    Ok(on)
}
