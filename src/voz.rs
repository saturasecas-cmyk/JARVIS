//! Voz masculina neuronal (Piper VITS, español de España) sin conexion, via sherpa-onnx.
//! El motor vive en su propio hilo; mientras suena una frase se genera la siguiente.

use sherpa_onnx::{GenerationConfig, OfflineTts, OfflineTtsConfig, OfflineTtsModelConfig, OfflineTtsVitsModelConfig};
use std::path::PathBuf;
use std::sync::mpsc::{channel, sync_channel, Receiver, Sender, SyncSender};
use std::sync::{Mutex, OnceLock};

struct Job {
    text: String,
    done: Sender<bool>,
}

enum Item {
    Wav(Vec<u8>),
    End(Sender<bool>, bool),
}

static ENGINE: OnceLock<Mutex<Sender<Job>>> = OnceLock::new();

pub fn voice_dir() -> Option<PathBuf> {
    let mut cands: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            cands.push(d.join("voz"));
        }
    }
    if let Ok(a) = std::env::var("APPDATA") {
        cands.push(PathBuf::from(a).join("Jarvis").join("voz"));
    }
    cands.into_iter().find(|d| d.join("tokens.txt").exists())
}

fn find_model(dir: &PathBuf) -> Option<PathBuf> {
    std::fs::read_dir(dir).ok()?.filter_map(|e| e.ok()).map(|e| e.path()).find(|p| {
        p.extension().map(|x| x == "onnx").unwrap_or(false)
    })
}

fn load() -> Result<OfflineTts, String> {
    let dir = voice_dir().ok_or("no hay carpeta voz\\ (falta el modelo de voz)")?;
    let model = find_model(&dir).ok_or("falta el .onnx de la voz")?;
    let s = |p: PathBuf| p.to_string_lossy().to_string();
    let cfg = OfflineTtsConfig {
        model: OfflineTtsModelConfig {
            vits: OfflineTtsVitsModelConfig {
                model: Some(s(model)),
                tokens: Some(s(dir.join("tokens.txt"))),
                data_dir: Some(s(dir.join("espeak-ng-data"))),
                noise_scale: 0.667,
                noise_scale_w: 0.8,
                length_scale: 1.0,
                ..Default::default()
            },
            num_threads: 2,
            debug: std::env::var("JARVIS_VOZ_DEBUG").is_ok(),
            ..Default::default()
        },
        ..Default::default()
    };
    OfflineTts::create(&cfg).ok_or_else(|| "sherpa-onnx no pudo cargar la voz".to_string())
}

/// Limpia el texto para hablarlo: sin markdown, enlaces ni emojis.
pub fn clean(text: &str) -> String {
    let mut out = String::new();
    for w in text.split_whitespace() {
        if w.starts_with("http://") || w.starts_with("https://") {
            continue;
        }
        out.push_str(w);
        out.push(' ');
    }
    let out: String = out
        .chars()
        .filter(|c| !matches!(c, '*' | '_' | '`' | '#' | '~' | '|' | '>' | '[' | ']'))
        .filter(|c| c.is_alphanumeric() || c.is_whitespace() || ".,;:!?¡¿()-+%/€$'\"".contains(*c))
        .collect();
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Trocea en frases de longitud razonable.
pub fn sentences(text: &str) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    let mut cur = String::new();
    for c in text.chars() {
        cur.push(c);
        let end = matches!(c, '.' | '!' | '?' | ';' | ':') ;
        if (end && cur.chars().count() > 12) || cur.chars().count() > 220 {
            v.push(cur.trim().to_string());
            cur.clear();
        }
    }
    if !cur.trim().is_empty() {
        v.push(cur.trim().to_string());
    }
    v.into_iter().filter(|s| s.chars().any(|c| c.is_alphanumeric())).collect()
}

pub fn wav_bytes(samples: &[f32], rate: u32) -> Vec<u8> {
    let n = samples.len() as u32 * 2;
    let mut b = Vec::with_capacity(44 + n as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + n).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * 2).to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&n.to_le_bytes());
    for s in samples {
        b.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    b
}

fn synth(tts: &OfflineTts, text: &str) -> Option<(Vec<f32>, u32)> {
    let cfg = GenerationConfig { sid: 0, speed: 1.0, silence_scale: 0.2, num_steps: 5, ..Default::default() };
    let a = tts.generate_with_config::<fn(&[f32], f32) -> bool>(text, &cfg, None)?;
    Some((a.samples().to_vec(), a.sample_rate() as u32))
}

fn player(rx: Receiver<Item>) {
    while let Ok(it) = rx.recv() {
        match it {
            Item::Wav(b) => crate::win::play_wav(&b),
            Item::End(done, ok) => {
                let _ = done.send(ok);
            }
        }
    }
}

fn engine(rx: Receiver<Job>, ready: Sender<Result<(), String>>) {
    let tts = match load() {
        Ok(t) => {
            let _ = ready.send(Ok(()));
            t
        }
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    let (ptx, prx): (SyncSender<Item>, Receiver<Item>) = sync_channel(1);
    std::thread::spawn(move || player(prx));
    while let Ok(job) = rx.recv() {
        let mut ok = false;
        for s in sentences(&clean(&job.text)) {
            if let Some((smp, rate)) = synth(&tts, &s) {
                ok = true;
                if ptx.send(Item::Wav(wav_bytes(&smp, rate))).is_err() {
                    break;
                }
            }
        }
        let _ = ptx.send(Item::End(job.done, ok));
    }
}

/// Arranca el motor (una sola vez). Devuelve error si la voz no se pudo cargar.
pub fn init() -> Result<(), String> {
    if ENGINE.get().is_some() {
        return Ok(());
    }
    let (jtx, jrx) = channel::<Job>();
    let (rtx, rrx) = channel();
    std::thread::spawn(move || engine(jrx, rtx));
    match rrx.recv() {
        Ok(Ok(())) => {
            let _ = ENGINE.set(Mutex::new(jtx));
            Ok(())
        }
        Ok(Err(e)) => Err(e),
        Err(_) => Err("el motor de voz se cerro al arrancar".into()),
    }
}

/// Habla con la voz neuronal; si no esta disponible usa la voz de Windows.
pub fn speak(text: &str) {
    let ok = (|| {
        init().ok()?;
        let (dtx, drx) = channel();
        ENGINE.get()?.lock().ok()?.send(Job { text: text.to_string(), done: dtx }).ok()?;
        drx.recv().ok()
    })()
    .unwrap_or(false);
    if !ok {
        crate::win::speak_sapi(text);
    }
}

/// Para la prueba: sintetiza y devuelve (segundos de audio, segundos de calculo, wav).
pub fn selftest_synth(text: &str) -> Result<(f32, f32, Vec<u8>), String> {
    let t0 = std::time::Instant::now();
    let tts = load()?;
    let carga = t0.elapsed().as_secs_f32();
    let t1 = std::time::Instant::now();
    let mut diag = String::new();
    for (name, t, cfg) in [
        ("hola/def", "Hola", GenerationConfig::default()),
        ("hola/sid0", "Hola", GenerationConfig { sid: 0, speed: 1.0, ..Default::default() }),
        ("hola mundo/full", "Hola mundo.", GenerationConfig { sid: 0, speed: 1.0, silence_scale: 0.2, num_steps: 5, ..Default::default() }),
        ("hello", "Hello world", GenerationConfig { sid: 0, speed: 1.0, silence_scale: 0.2, ..Default::default() }),
    ] {
        let r = tts.generate_with_config::<fn(&[f32], f32) -> bool>(t, &cfg, None);
        diag.push_str(&format!("[{}: {}] ", name, r.map(|a| a.samples().len().to_string()).unwrap_or("None".into())));
    }
    let dir = voice_dir().map(|d| d.display().to_string()).unwrap_or_default();
    let (smp, rate) = synth(&tts, text).ok_or_else(|| {
        let ls: Vec<String> = std::fs::read_dir(&dir).map(|r| r.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().to_string()).collect()).unwrap_or_default();
        format!("no genero audio {} (rate {}, voces {}, idioma '{}', carpeta {} = {:?})", diag, tts.sample_rate(), tts.num_speakers(), tts.lang(), dir, ls)
    })?;
    let calc = t1.elapsed().as_secs_f32();
    let dur = smp.len() as f32 / rate as f32;
    let peak = smp.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    if dur < 0.3 || peak < 0.02 {
        return Err(format!("audio vacio (dur {:.2}s, pico {:.3})", dur, peak));
    }
    let _ = carga;
    Ok((dur, calc, wav_bytes(&smp, rate)))
}
