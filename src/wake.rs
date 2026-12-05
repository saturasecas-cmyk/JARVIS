//! Detector de "hey Jarvis": mismo pipeline que openWakeWord (melspectrograma -> embedding -> clasificador),
//! con los modelos ONNX incrustados y ejecutados por tract (Rust puro, sin DLL).
use std::collections::VecDeque;
use tract_onnx::prelude::*;

static MEL_MODEL: &[u8] = include_bytes!("../models/melspectrogram.onnx");
static EMB_MODEL: &[u8] = include_bytes!("../models/embedding_model.onnx");
static CLF_MODEL: &[u8] = include_bytes!("../models/hey_jarvis_v0.1.onnx");

pub const FRAME: usize = 1280; // 80 ms a 16 kHz
const WINDOW: usize = FRAME + 160 * 3;

type Runner = Box<dyn Fn(&[f32]) -> Result<Vec<f32>, String> + Send>;

fn load(bytes: &'static [u8], shape: Vec<usize>) -> Result<Runner, String> {
    let model = tract_onnx::onnx()
        .model_for_read(&mut std::io::Cursor::new(bytes))
        .map_err(|e| e.to_string())?
        .with_input_fact(0, f32::fact(shape.clone()).into())
        .map_err(|e| e.to_string())?
        .into_optimized()
        .map_err(|e| e.to_string())?
        .into_runnable()
        .map_err(|e| e.to_string())?;
    Ok(Box::new(move |data: &[f32]| {
        let t = Tensor::from_shape(&shape, data).map_err(|e| e.to_string())?;
        let out = model.run(tvec!(t.into())).map_err(|e| e.to_string())?;
        Ok(out[0].as_slice::<f32>().map_err(|e| e.to_string())?.to_vec())
    }))
}

pub struct WakeWord {
    mel: Runner,
    emb: Runner,
    clf: Runner,
    raw: VecDeque<f32>,
    mel_buf: VecDeque<[f32; 32]>,
    feats: VecDeque<[f32; 96]>,
    mute: u32,
}

impl WakeWord {
    pub fn new() -> Result<Self, String> {
        let mut w = WakeWord {
            mel: load(MEL_MODEL, vec![1, WINDOW])?,
            emb: load(EMB_MODEL, vec![1, 76, 32, 1])?,
            clf: load(CLF_MODEL, vec![1, 16, 96])?,
            raw: VecDeque::new(),
            mel_buf: VecDeque::new(),
            feats: VecDeque::new(),
            mute: 0,
        };
        w.reset();
        w.mute = 0; // el silencio tras reset() solo se aplica despues de una deteccion
        Ok(w)
    }

    /// Vacia los buffers y no detecta nada durante ~1,5 s.
    pub fn reset(&mut self) {
        self.raw.clear();
        self.mel_buf = (0..76).map(|_| [1.0f32; 32]).collect();
        self.feats = (0..16).map(|_| [0.0f32; 96]).collect();
        self.mute = 20;
    }

    /// Procesa 1280 muestras (16 kHz, valores de i16) y devuelve la probabilidad de "hey Jarvis".
    pub fn feed(&mut self, frame: &[f32]) -> Result<f32, String> {
        self.raw.extend(frame.iter().copied());
        while self.raw.len() > WINDOW {
            self.raw.pop_front();
        }
        if self.raw.len() < WINDOW {
            return Ok(0.0);
        }
        let input: Vec<f32> = self.raw.iter().copied().collect();
        let mel = (self.mel)(&input)?;
        for row in mel.chunks_exact(32) {
            let mut r = [0.0f32; 32];
            for (d, s) in r.iter_mut().zip(row) {
                *d = s / 10.0 + 2.0;
            }
            self.mel_buf.push_back(r);
        }
        while self.mel_buf.len() > 76 {
            self.mel_buf.pop_front();
        }
        let flat: Vec<f32> = self.mel_buf.iter().flat_map(|r| r.iter().copied()).collect();
        let e = (self.emb)(&flat)?;
        if e.len() < 96 {
            return Err(format!("embedding de tamano inesperado: {}", e.len()));
        }
        let mut v = [0.0f32; 96];
        v.copy_from_slice(&e[..96]);
        self.feats.push_back(v);
        while self.feats.len() > 16 {
            self.feats.pop_front();
        }
        let f: Vec<f32> = self.feats.iter().flat_map(|r| r.iter().copied()).collect();
        let s = (self.clf)(&f)?;
        let score = s.first().copied().unwrap_or(0.0);
        if self.mute > 0 {
            self.mute -= 1;
            return Ok(0.0);
        }
        Ok(score)
    }
}

/// Lee un WAV PCM 16 bits y lo devuelve a 16 kHz mono (valores i16 como f32). Solo para pruebas.
pub fn read_wav_16k(path: &str) -> Result<Vec<f32>, String> {
    let b = std::fs::read(path).map_err(|e| e.to_string())?;
    if b.len() < 44 || &b[0..4] != b"RIFF" {
        return Err("no es un WAV".into());
    }
    let (mut pos, mut rate, mut ch, mut bits) = (12usize, 16000u32, 1u16, 16u16);
    while pos + 8 <= b.len() {
        let id = &b[pos..pos + 4];
        let size = u32::from_le_bytes([b[pos + 4], b[pos + 5], b[pos + 6], b[pos + 7]]) as usize;
        let body = pos + 8;
        if id == b"fmt " {
            ch = u16::from_le_bytes([b[body + 2], b[body + 3]]);
            rate = u32::from_le_bytes([b[body + 4], b[body + 5], b[body + 6], b[body + 7]]);
            bits = u16::from_le_bytes([b[body + 14], b[body + 15]]);
        } else if id == b"data" {
            if bits != 16 {
                return Err(format!("WAV de {} bits no soportado", bits));
            }
            let end = (body + size).min(b.len());
            let samples: Vec<f32> = b[body..end]
                .chunks_exact(2 * ch as usize)
                .map(|c| i16::from_le_bytes([c[0], c[1]]) as f32)
                .collect();
            let step = rate as f32 / 16000.0;
            let n = (samples.len() as f32 / step) as usize;
            return Ok((0..n).map(|i| samples[((i as f32) * step) as usize]).collect());
        }
        pos = body + size + (size & 1);
    }
    Err("WAV sin datos".into())
}
