//! Conexion WebSocket con el Worker de Cloudflare (mismo protocolo que la version de Python).
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;

use crate::shared::{Kind, Shared, Status};
use crate::{tools, win};

fn short_args(args: &Value) -> String {
    let first = args.as_object().and_then(|o| o.values().next()).map(|v| match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    });
    match first {
        Some(s) if s.chars().count() > 48 => format!("{}...", s.chars().take(45).collect::<String>()),
        Some(s) => s,
        None => String::new(),
    }
}

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn exchange(
    sh: &Arc<Shared>,
    write: &mut futures_util::stream::SplitSink<Ws, Message>,
    read: &mut futures_util::stream::SplitStream<Ws>,
    item: &Value,
    started: &mut bool,
) -> Result<(), String> {
    write.send(Message::Text(item.to_string().into())).await.map_err(|e| e.to_string())?;
    loop {
        let m = read.next().await.ok_or("conexion cerrada")?.map_err(|e| e.to_string())?;
        let text = match m {
            Message::Text(t) => t.to_string(),
            Message::Close(_) => return Err("conexion cerrada".into()),
            _ => continue,
        };
        let Ok(msg) = serde_json::from_str::<Value>(&text) else { continue };
        *started = true;
        match msg["type"].as_str().unwrap_or("") {
            "tool_call" => {
                let name = msg["name"].as_str().unwrap_or("").to_string();
                let args = msg.get("args").cloned().unwrap_or(json!({}));
                sh.log(Kind::Tool, format!("{} {}", name, short_args(&args)).trim());
                let (n2, a2) = (name.clone(), args.clone());
                let result = tokio::task::spawn_blocking(move || tools::run_tool(&n2, &a2))
                    .await
                    .unwrap_or_else(|_| format!("Error ejecutando {}.", name));
                let reply = json!({ "type": "tool_result", "id": msg["id"], "result": result });
                write.send(Message::Text(reply.to_string().into())).await.map_err(|e| e.to_string())?;
            }
            "note" => sh.log(Kind::Err, &format!("Aviso: {}", msg["text"].as_str().unwrap_or(""))),
            "heard" => sh.log(Kind::User, msg["text"].as_str().unwrap_or("")),
            "say" => {
                let t = msg["text"].as_str().unwrap_or("").to_string();
                sh.log(Kind::Jarvis, &t);
                if sh.voice {
                    sh.set_status(Status::Speaking);
                    let _ = tokio::task::spawn_blocking(move || crate::voz::speak(&t)).await;
                }
                return Ok(());
            }
            _ => {}
        }
    }
}

async fn session(
    sh: &Arc<Shared>,
    cfg_url: &str,
    token: &str,
    rx: &mut UnboundedReceiver<Value>,
    stash: &mut Option<Value>,
) -> Result<(), String> {
    let mut req = cfg_url.into_client_request().map_err(|e| e.to_string())?;
    req.headers_mut().insert("Authorization", format!("Bearer {}", token).parse().map_err(|_| "contrasena con caracteres no validos")?);
    let (ws, _) = tokio_tungstenite::connect_async(req).await.map_err(|e| e.to_string())?;
    let (mut write, mut read) = ws.split();
    sh.log(Kind::Sys, "Conectado a Jarvis.");
    sh.set_status(Status::Idle);
    let mut ping = tokio::time::interval(Duration::from_secs(30));
    loop {
        let item = if let Some(i) = stash.take() {
            i
        } else {
            loop {
                tokio::select! {
                    i = rx.recv() => match i { Some(i) => break i, None => return Ok(()) },
                    m = read.next() => match m {
                        None => return Err("conexion cerrada".into()),
                        Some(Err(e)) => return Err(e.to_string()),
                        Some(Ok(Message::Close(_))) => return Err("conexion cerrada".into()),
                        Some(Ok(_)) => {}
                    },
                    _ = ping.tick() => { write.send(Message::Ping(Vec::<u8>::new().into())).await.map_err(|e| e.to_string())?; }
                    _ = sh.reconnect.notified() => return Ok(()),
                }
            }
        };
        sh.busy.store(true, Ordering::SeqCst);
        sh.set_status(Status::Thinking);
        let mut started = false;
        let res = exchange(sh, &mut write, &mut read, &item, &mut started).await;
        sh.busy.store(false, Ordering::SeqCst);
        sh.set_status(Status::Idle);
        if let Err(e) = res {
            if !started {
                *stash = Some(item); // reintentar al reconectar
            }
            return Err(e);
        }
    }
}

pub async fn run(sh: Arc<Shared>, mut rx: UnboundedReceiver<Value>) {
    let mut stash: Option<Value> = None;
    loop {
        let cfg = sh.config.lock().map(|c| c.clone()).unwrap_or_default();
        if cfg.url.is_empty() || cfg.token.is_empty() {
            sh.reconnect.notified().await;
            continue;
        }
        match session(&sh, &cfg.url, &cfg.token, &mut rx, &mut stash).await {
            Ok(()) => continue,
            Err(e) => {
                let msg = if e.contains("401") { "contrasena incorrecta: revisala en AJUSTES".to_string() } else { e };
                sh.set_status(Status::Offline);
                sh.log(Kind::Err, &format!("Conexion perdida ({}). Reintentando en 5 s...", msg));
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_secs(5)) => {}
                    _ = sh.reconnect.notified() => {}
                }
            }
        }
    }
}
