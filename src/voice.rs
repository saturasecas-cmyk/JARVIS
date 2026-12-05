//! Microfono: escucha "hey Jarvis" (o el atajo) y graba la orden hasta que callas.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::SampleFormat;

use crate::shared::{Kind, Shared, Status};
use crate::wake::{WakeWord, FRAME};
use crate::win;

/// Convierte el audio del microfono (cualquier frecuencia/canales) en bloques de 1280 muestras a 16 kHz.
struct Frames {
    rx: Receiver<Vec<f32>>,
    step: f32,
    pos: f32,
    acc: f32,
    cnt: f32,
    out: Vec<f32>,
}

impl Frames {
    fn next(&mut self, timeout: Duration) -> Result<Vec<f32>, String> {
        let deadline = Instant::now() + timeout;
        loop {
            if self.out.len() >= FRAME {
                return Ok(self.out.drain(..FRAME).collect());
            }
            let left = deadline.saturating_duration_since(Instant::now());
            match self.rx.recv_timeout(left.max(Duration::from_millis(1))) {
                Ok(chunk) => {
                    for s in chunk {
                        self.acc += s;
                        self.cnt += 1.0;
                        self.pos += 1.0;
                        if self.pos >= self.step {
                            self.out.push(self.acc / self.cnt * 32767.0);
                            self.acc = 0.0;
                            self.cnt = 0.0;
                            self.pos -= self.step;
                        }
                    }
                }
                Err(RecvTimeoutError::Timeout) => return Err("el microfono no envia audio".into()),
                Err(RecvTimeoutError::Disconnected) => return Err("microfono desconectado".into()),
            }
        }
    }
}

fn downmix<T: Copy>(d: &[T], ch: usize, conv: impl Fn(T) -> f32) -> Vec<f32> {
    d.chunks(ch.max(1)).map(|c| c.iter().map(|x| conv(*x)).sum::<f32>() / c.len() as f32).collect()
}

fn open_mic(dead: Arc<AtomicBool>) -> Result<(cpal::Stream, Frames), String> {
    let host = cpal::default_host();
    let dev = host.default_input_device().ok_or("no hay microfono")?;
    let cfg = dev.default_input_config().map_err(|e| e.to_string())?;
    let rate = cfg.sample_rate().0 as f32;
    let ch = cfg.channels() as usize;
    let fmt = cfg.sample_format();
    let sc: cpal::StreamConfig = cfg.into();
    let (tx, rx) = channel::<Vec<f32>>();
    let err = move |_e: cpal::StreamError| dead.store(true, Ordering::SeqCst);
    let stream = match fmt {
        SampleFormat::F32 => dev.build_input_stream(&sc, move |d: &[f32], _: &cpal::InputCallbackInfo| { let _ = tx.send(downmix(d, ch, |x| x)); }, err, None),
        SampleFormat::I16 => dev.build_input_stream(&sc, move |d: &[i16], _: &cpal::InputCallbackInfo| { let _ = tx.send(downmix(d, ch, |x| x as f32 / 32768.0)); }, err, None),
        SampleFormat::U16 => dev.build_input_stream(&sc, move |d: &[u16], _: &cpal::InputCallbackInfo| { let _ = tx.send(downmix(d, ch, |x| (x as f32 - 32768.0) / 32768.0)); }, err, None),
        other => return Err(format!("formato de audio no soportado: {:?}", other)),
    }
    .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok((stream, Frames { rx, step: rate / 16000.0, pos: 0.0, acc: 0.0, cnt: 0.0, out: Vec::new() }))
}

pub fn wav_b64(samples: &[f32]) -> String {
    let data: Vec<u8> = samples.iter().flat_map(|s| (s.clamp(-32768.0, 32767.0) as i16).to_le_bytes()).collect();
    let mut w = Vec::with_capacity(44 + data.len());
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&16000u32.to_le_bytes());
    w.extend_from_slice(&32000u32.to_le_bytes());
    w.extend_from_slice(&2u16.to_le_bytes());
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&(data.len() as u32).to_le_bytes());
    w.extend_from_slice(&data);
    base64::engine::general_purpose::STANDARD.encode(w)
}

const WAKE_THRESHOLD: f32 = 0.3;

/// Sube el volumen de microfonos flojos (hasta x10) para que el detector oiga bien.
fn agc(f: &[f32]) -> Vec<f32> {
    let r = rms(f);
    let gain = if r > 15.0 && r < 1500.0 { (1500.0 / r).min(10.0) } else { 1.0 };
    f.iter().map(|x| (x * gain).clamp(-32768.0, 32767.0)).collect()
}

fn rms(f: &[f32]) -> f32 {
    (f.iter().map(|x| x * x).sum::<f32>() / f.len().max(1) as f32).sqrt()
}

fn record(frames: &mut Frames) -> Result<Option<String>, String> {
    for _ in 0..2 {
        frames.next(Duration::from_secs(2))?; // descarta el pitido
    }
    let (mut all, mut calib): (Vec<f32>, Vec<f32>) = (Vec::new(), Vec::new());
    let (mut speech, mut silent) = (false, 0);
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(12) {
        let f = frames.next(Duration::from_secs(2))?;
        let r = rms(&f);
        all.extend_from_slice(&f);
        if calib.len() < 4 {
            calib.push(r);
            continue;
        }
        let floor = calib.iter().cloned().fold(f32::MAX, f32::min);
        if r > (450.0f32).max(3.0 * floor) {
            speech = true;
            silent = 0;
        } else if speech {
            silent += 1;
            if silent >= 7 {
                break; // ~0,56 s de silencio
            }
        } else if t0.elapsed() > Duration::from_secs(6) {
            return Ok(None);
        }
    }
    Ok(if speech { Some(wav_b64(&all)) } else { None })
}

pub fn spawn(sh: Arc<Shared>) {
    std::thread::spawn(move || {
        let mut ww = match WakeWord::new() {
            Ok(w) => w,
            Err(e) => {
                sh.log(Kind::Err, &format!("Voz desactivada (falta algo): {}", e));
                if let Ok(mut g) = sh.inner.lock() {
                    g.mic_ok = false;
                }
                sh.mic_on.store(false, Ordering::SeqCst);
                sh.wake();
                return;
            }
        };
        sh.log(Kind::Sys, "Escuchando. Di \"hey Jarvis\" y espera el pitido.");
        let mut was_busy = false;
        let mut last_near = Instant::now() - Duration::from_secs(60);
        let mut recent = 0u32;
        loop {
            let dead = Arc::new(AtomicBool::new(false));
            let (_stream, mut frames) = match open_mic(dead.clone()) {
                Ok(x) => x,
                Err(e) => {
                    sh.log(Kind::Err, &format!("Error de microfono: {}. Reintento en 5 s.", e));
                    std::thread::sleep(Duration::from_secs(5));
                    continue;
                }
            };
            let result: Result<(), String> = (|| loop {
                if dead.load(Ordering::SeqCst) {
                    return Err("el microfono se ha desconectado".into());
                }
                let frame = frames.next(Duration::from_secs(3))?;
                let fired = sh.trigger.swap(false, Ordering::SeqCst);
                if sh.busy.load(Ordering::SeqCst) {
                    was_busy = true;
                    continue;
                }
                if was_busy {
                    ww.reset();
                    was_busy = false;
                    continue;
                }
                if !fired {
                    if !sh.mic_on.load(Ordering::SeqCst) {
                        continue;
                    }
                    let boosted = agc(&frame);
                    let score = ww.feed(&boosted)?;
                    if score >= 0.12 && score < WAKE_THRESHOLD && last_near.elapsed() > Duration::from_secs(4) {
                        last_near = Instant::now();
                        sh.log(Kind::Sys, &format!("Casi te oigo (puntuacion {:.2}, necesito {:.2}). Habla mas cerca o mas claro.", score, WAKE_THRESHOLD));
                    }
                    if score < WAKE_THRESHOLD {
                        recent = 0;
                        continue;
                    }
                    // dos bloques seguidos por encima del umbral (o una puntuacion muy alta)
                    recent += 1;
                    if recent < 2 && score < 0.7 {
                        continue;
                    }
                    recent = 0;
                }
                ww.reset();
                sh.busy.store(true, Ordering::SeqCst);
                sh.set_status(Status::Listening);
                win::beep(880);
                match record(&mut frames) {
                    Ok(Some(audio)) => {
                        sh.set_status(Status::Thinking);
                        sh.submit(serde_json::json!({ "type": "audio", "data": audio }));
                    }
                    Ok(None) => {
                        win::beep(440);
                        sh.busy.store(false, Ordering::SeqCst);
                        sh.set_status(Status::Idle);
                    }
                    Err(e) => {
                        sh.busy.store(false, Ordering::SeqCst);
                        sh.set_status(Status::Idle);
                        return Err(e);
                    }
                }
            })();
            if let Err(e) = result {
                sh.log(Kind::Err, &format!("Error de microfono: {}. Reintento en 5 s.", e));
                sh.busy.store(false, Ordering::SeqCst);
                sh.set_status(Status::Idle);
                std::thread::sleep(Duration::from_secs(5));
            }
        }
    });
}
