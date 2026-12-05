//! Voz de Jarvis: voz neuronal masculina de Microsoft (es-ES-AlvaroNeural) y, si falla, voz masculina de Windows.
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;

use crate::win;

// Constantes de Microsoft generadas al compilar con la libreria edge-tts, para que no caduquen.
static EDGE: &str = include_str!("../models/edge.json");
const VOICE: &str = "es-ES-AlvaroNeural";
static DOWN_UNTIL: AtomicU64 = AtomicU64::new(0);

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn rand_hex(n: usize) -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let mut out = String::new();
    while out.len() < n {
        let mut h = RandomState::new().build_hasher();
        h.write_u128(SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
        out.push_str(&format!("{:016X}", h.finish()));
    }
    out.truncate(n);
    out
}

fn gec(token: &str) -> String {
    let mut t = now_secs() + 11_644_473_600;
    t -= t % 300;
    let ticks = t * 10_000_000;
    let d = Sha256::digest(format!("{}{}", ticks, token).as_bytes());
    d.iter().map(|b| format!("{:02X}", b)).collect()
}

fn stamp() -> String {
    // "Fri Dec 05 2026 12:00:00 GMT+0000 (Coordinated Universal Time)" (solo importa el formato general)
    let s = now_secs();
    let (days, rem) = (s / 86400, s % 86400);
    let (h, m, sec) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    // fecha civil desde dias (algoritmo de Howard Hinnant)
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if mo <= 2 { y + 1 } else { y };
    let wd = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"][(days % 7) as usize];
    let mn = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][(mo - 1) as usize];
    format!("{} {} {:02} {} {:02}:{:02}:{:02} GMT+0000 (Coordinated Universal Time)", wd, mn, d, y, h, m, sec)
}

fn xml_escape(s: &str) -> String {
    s.chars()
        .filter(|c| *c >= ' ' || *c == '\n' || *c == '\t')
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

async fn synth_async(text: &str) -> Result<Vec<u8>, String> {
    let cfg: Value = serde_json::from_str(EDGE).map_err(|e| e.to_string())?;
    let base = cfg["base_url"].as_str().ok_or("edge.json sin base_url")?;
    let token = cfg["token"].as_str().ok_or("edge.json sin token")?;
    let ver = cfg["sec_version"].as_str().ok_or("edge.json sin sec_version")?;
    let url = format!(
        "wss://{}/edge/v1?TrustedClientToken={}&Sec-MS-GEC={}&Sec-MS-GEC-Version={}&ConnectionId={}",
        base, token, gec(token), ver, rand_hex(32).to_lowercase()
    );
    let mut req = url.into_client_request().map_err(|e| e.to_string())?;
    if let Some(hs) = cfg["headers"].as_object() {
        for (k, v) in hs {
            if let (Ok(name), Ok(val)) = (
                k.parse::<tokio_tungstenite::tungstenite::http::HeaderName>(),
                v.as_str().unwrap_or("").parse::<tokio_tungstenite::tungstenite::http::HeaderValue>(),
            ) {
                req.headers_mut().insert(name, val);
            }
        }
    }
    req.headers_mut().insert("Cookie", format!("muid={};", rand_hex(32)).parse().map_err(|_| "cookie")?);
    let (ws, _) = tokio_tungstenite::connect_async(req).await.map_err(|e| e.to_string())?;
    let (mut w, mut r) = ws.split();
    let ts = stamp();
    w.send(Message::Text(
        format!(
            "X-Timestamp:{}\r\nContent-Type:application/json; charset=utf-8\r\nPath:speech.config\r\n\r\n{{\"context\":{{\"synthesis\":{{\"audio\":{{\"metadataoptions\":{{\"sentenceBoundaryEnabled\":\"false\",\"wordBoundaryEnabled\":\"false\"}},\"outputFormat\":\"audio-24khz-48kbitrate-mono-mp3\"}}}}}}}}\r\n",
            ts
        )
        .into(),
    ))
    .await
    .map_err(|e| e.to_string())?;
    let ssml = format!(
        "<speak version='1.0' xmlns='http://www.w3.org/2001/10/synthesis' xml:lang='es-ES'><voice name='{}'><prosody pitch='+0Hz' rate='+0%' volume='+0%'>{}</prosody></voice></speak>",
        VOICE,
        xml_escape(text)
    );
    w.send(Message::Text(
        format!("X-RequestId:{}\r\nContent-Type:application/ssml+xml\r\nX-Timestamp:{}Z\r\nPath:ssml\r\n\r\n{}", rand_hex(32).to_lowercase(), ts, ssml).into(),
    ))
    .await
    .map_err(|e| e.to_string())?;
    let mut audio: Vec<u8> = Vec::new();
    while let Some(m) = r.next().await {
        match m.map_err(|e| e.to_string())? {
            Message::Text(t) => {
                if t.as_str().contains("Path:turn.end") {
                    break;
                }
            }
            Message::Binary(b) => {
                if b.len() > 2 {
                    let hl = u16::from_be_bytes([b[0], b[1]]) as usize;
                    if b.len() >= 2 + hl && String::from_utf8_lossy(&b[2..2 + hl]).contains("Path:audio") {
                        audio.extend_from_slice(&b[2 + hl..]);
                    }
                }
            }
            Message::Close(_) => break,
            _ => {}
        }
    }
    Ok(audio)
}

/// Pide el MP3 al servicio de voz de Microsoft (hilo propio con su runtime, con limite de tiempo).
pub fn synth(text: &str) -> Result<Vec<u8>, String> {
    let text = text.to_string();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
        rt.block_on(async {
            tokio::time::timeout(Duration::from_secs(20), synth_async(&text)).await.map_err(|_| "tiempo agotado".to_string())?
        })
    })
    .join()
    .map_err(|_| "fallo interno".to_string())?
}

pub fn speak(text: &str) {
    let text: String = text.chars().take(600).collect();
    if now_secs() > DOWN_UNTIL.load(Ordering::SeqCst) {
        match synth(&text) {
            Ok(a) if a.len() > 1000 => {
                if win::play_mp3(&a).is_ok() {
                    return;
                }
            }
            _ => {}
        }
        DOWN_UNTIL.store(now_secs() + 300, Ordering::SeqCst); // no reintentar 5 min: evita esperas en cada respuesta
    }
    win::speak_sapi(&text);
}
