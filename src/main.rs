#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Jarvis para Windows (puerto a Rust): voz, interfaz futurista, atajos y control del PC.
//!
//!   Jarvis.exe             abrir con interfaz
//!   Jarvis.exe --minimized abrir minimizado (arranque con Windows)
//!   Jarvis.exe --novoice   sin microfono
//!   Jarvis.exe --listen    abrir (o avisar al Jarvis que ya corre) y ponerse a escuchar
//!   Jarvis.exe --selftest  comprobaciones internas (escribe selftest.txt junto al programa)
//!   Atajos globales: Ctrl+Alt+J escuchar ahora, Ctrl+Alt+H mostrar/ocultar la ventana.
mod net;
mod shared;
mod tools;
mod ui;
mod voice;
mod voz;
mod wake;
mod win;

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use shared::{Kind, Shared};

const PORT: u16 = 47653;

fn exe_dir() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())).unwrap_or_default()
}

/// Devuelve true si somos el primer Jarvis. Si ya hay otro, le pasa la orden y devuelve false.
fn single_instance(sh: Arc<Shared>, cmd: &str) -> bool {
    match TcpListener::bind(("127.0.0.1", PORT)) {
        Ok(l) => {
            std::thread::spawn(move || {
                for conn in l.incoming().flatten() {
                    let mut conn = conn;
                    let _ = conn.set_read_timeout(Some(std::time::Duration::from_secs(2)));
                    let mut buf = [0u8; 16];
                    let n = conn.read(&mut buf).unwrap_or(0);
                    match std::str::from_utf8(&buf[..n]).unwrap_or("") {
                        "listen" => sh.listen_now(),
                        "show" => win::show_main(),
                        _ => {}
                    }
                }
            });
            true
        }
        Err(_) => {
            if let Ok(mut s) = TcpStream::connect(("127.0.0.1", PORT)) {
                let _ = s.write_all(cmd.as_bytes());
            }
            false
        }
    }
}

/// Accesos del menu Inicio; el de "escuchar" tiene el atajo Ctrl+Alt+Shift+J aunque Jarvis este cerrado.
fn ensure_shortcuts() {
    let Ok(exe) = std::env::current_exe() else { return };
    let dir = PathBuf::from(std::env::var("APPDATA").unwrap_or_default()).join(r"Microsoft\Windows\Start Menu\Programs");
    let ps = "$sh = New-Object -ComObject WScript.Shell; $s = $sh.CreateShortcut($env:JL); $s.TargetPath = $env:JE; \
              $s.Arguments = $env:JA; $s.WorkingDirectory = Split-Path $env:JE; $s.Description = 'Jarvis'; \
              if ($env:JH) { $s.Hotkey = $env:JH }; $s.Save()";
    for (name, arg, hot) in [("Jarvis.lnk", "", ""), ("Jarvis (escuchar).lnk", "--listen", "CTRL+ALT+SHIFT+J")] {
        let lnk = dir.join(name);
        let _ = win::powershell(
            ps,
            &[("JL", &lnk.display().to_string()), ("JE", &exe.display().to_string()), ("JA", arg), ("JH", hot)],
            30,
        );
    }
}

fn gui_main(args: &[String]) {
    let voice_on = !args.iter().any(|a| a == "--novoice");
    let minimized = args.iter().any(|a| a == "--minimized");
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    let cfg = shared::load_config();
    let sh = Arc::new(Shared::new(cfg, voice_on, tx));

    let cmd = if args.iter().any(|a| a == "--listen") { "listen" } else { "show" };
    if !single_instance(sh.clone(), cmd) {
        return; // ya habia un Jarvis corriendo: le hemos avisado
    }

    // red (hilo con su propio runtime)
    {
        let sh = sh.clone();
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build();
            match rt {
                Ok(rt) => rt.block_on(net::run(sh, rx)),
                Err(e) => sh.log(Kind::Err, &format!("No pude iniciar la red: {}", e)),
            }
        });
    }
    if voice_on {
        win::handsfree_load();
        voice::spawn(sh.clone());
        std::thread::spawn(|| { let _ = voz::init(); });
    }
    // atajos globales
    {
        let (a, s) = (sh.clone(), sh.clone());
        std::thread::spawn(move || {
            let list = vec![
                win::Hotkey { id: 1, mods: win::MODS_CTRL_ALT, vk: 0x4A, name: "Ctrl+Alt+J", action: Box::new(move || a.listen_now()) },
                win::Hotkey { id: 2, mods: win::MODS_CTRL_ALT, vk: 0x48, name: "Ctrl+Alt+H", action: Box::new(win::toggle_main) },
            ];
            win::run_hotkeys(list, |n| s.log(Kind::Err, &format!("No pude registrar el atajo {} (lo usa otro programa?).", n)));
        });
        std::thread::spawn(ensure_shortcuts);
    }
    sh.log(Kind::Sys, "Sistemas iniciando...");
    sh.log(Kind::Sys, "Atajos: Ctrl+Alt+J escuchar - Ctrl+Alt+H mostrar/ocultar. Cerrar la ventana la minimiza; SALIR cierra Jarvis.");
    if args.iter().any(|a| a == "--listen") {
        let b2 = sh.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(4));
            b2.listen_now();
        });
    }

    let viewport = eframe::egui::ViewportBuilder::default()
        .with_title("J.A.R.V.I.S")
        .with_inner_size([1020.0, 640.0])
        .with_min_inner_size([840.0, 520.0]);
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    let sh2 = sh.clone();
    if let Err(e) = eframe::run_native("J.A.R.V.I.S", options, Box::new(move |cc| {
        if minimized {
            cc.egui_ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Minimized(true));
        }
        Ok(Box::new(ui::JarvisApp::new(cc, sh2)))
    })) {
        crash_log(&format!("No pude abrir la ventana: {}", e));
    }
}

fn crash_log(text: &str) {
    let p = shared::config_path().with_file_name("crash.txt");
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(p, text);
}

// ------------------------------------------------------------------ pruebas
extern "C" {
    fn freopen(path: *const std::os::raw::c_char, mode: *const std::os::raw::c_char, stream: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
    fn __acrt_iob_func(i: u32) -> *mut std::ffi::c_void;
}

/// Redirige el stderr de C (donde escribe sherpa-onnx) a un fichero junto al programa.
fn redirect_c_stderr() {
    let path = exe_dir().join("voz_log.txt");
    if let Ok(c) = std::ffi::CString::new(path.to_string_lossy().as_bytes()) {
        unsafe {
            freopen(c.as_ptr(), b"w\0".as_ptr() as *const _, __acrt_iob_func(2));
        }
    }
}

fn selftest(extra_wav: Option<&str>) -> i32 {
    redirect_c_stderr();
    let mut lines: Vec<String> = Vec::new();
    let mut ok = true;
    let mut step = |name: &str, r: Result<String, String>| match r {
        Ok(s) => lines.push(format!("OK     {}: {}", name, s)),
        Err(e) => {
            ok = false;
            lines.push(format!("FALLO  {}: {}", name, e));
        }
    };
    step("voz (hey Jarvis)", (|| {
        let mut w = wake::WakeWord::new()?;
        let mut max = 0.0f32;
        for _ in 0..6 {
            max = max.max(w.feed(&vec![0.0f32; wake::FRAME])?);
        }
        Ok(format!("modelos cargados, silencio = {:.3}", max))
    })());
    if let Some(path) = extra_wav {
        step("voz con audio real", (|| {
            let samples = wake::read_wav_16k(path)?;
            let mut w = wake::WakeWord::new()?;
            let mut max = 0.0f32;
            let mut padded: Vec<f32> = vec![0.0; wake::FRAME * 8];
            padded.extend_from_slice(&samples);
            padded.extend(std::iter::repeat(0.0).take(wake::FRAME * 12));
            for ch in padded.chunks_exact(wake::FRAME) {
                max = max.max(w.feed(ch)?);
            }
            if max >= 0.5 {
                Ok(format!("detectado, puntuacion maxima {:.3}", max))
            } else {
                Ok(format!("NO detectado (informativo), puntuacion maxima {:.3}", max))
            }
        })());
    }
    step("voz neuronal (Piper)", (|| {
        let (dur, calc, wav) = voz::selftest_synth("Hola, soy Jarvis. Todos los sistemas funcionan con normalidad, señor.")?;
        let _ = std::fs::write(exe_dir().join("voz_prueba.wav"), &wav);
        Ok(format!("{:.1}s de audio en {:.1}s de calculo (x{:.1} tiempo real)", dur, calc, dur / calc.max(0.001)))
    })());
    step("atajos", if win::hotkey_selftest() { Ok("atajos globales disponibles".into()) } else { Err("RegisterHotKey fallo".into()) });
    step("ventanas y apps", Ok(format!("{} ventanas, {} apps en Inicio", win::windows().len(), tools::start_app_count())));
    step("papelera", (|| {
        let d = std::env::temp_dir().join(format!("jarvis_prueba_{}", std::process::id()));
        std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
        let f = d.join("jarvis_prueba.txt");
        std::fs::write(&f, "x").map_err(|e| e.to_string())?;
        tools::recycle(&f)?;
        let gone = !f.exists();
        let _ = std::fs::remove_dir_all(&d);
        if gone { Ok("Papelera funciona".into()) } else { Err("no se envio a la Papelera".into()) }
    })());
    step("seguridad de rutas", (|| {
        for bad in [".ssh\\id_rsa", "contrasenas.txt", "Documentos\\.aws\\credentials"] {
            if tools::resolve(bad, false).is_ok() {
                return Err(format!("acepto una ruta peligrosa: {}", bad));
            }
        }
        if tools::resolve("C:\\Windows\\prueba.txt", true).is_ok() {
            return Err("permite escribir dentro de Windows".into());
        }
        tools::resolve("Documentos\\prueba.txt", true).map(|p| format!("rutas peligrosas rechazadas; ejemplo valido: {}", p.display()))
    })());
    step("herramientas", {
        let out = tools::run_tool("system_info", &serde_json::json!({}));
        if out.starts_with("Error") { Err(out) } else { Ok(out) }
    });
    step("configuracion", Ok(format!("{}", shared::config_path().display())));
    let text = lines.join("\n");
    let _ = std::fs::write(exe_dir().join("selftest.txt"), &text);
    if ok { 0 } else { 1 }
}

fn main() {
    std::panic::set_hook(Box::new(|info| crash_log(&format!("{}", info))));
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--selftest") {
        let wav = args.iter().position(|a| a == "--wav").and_then(|i| args.get(i + 1)).map(|s| s.as_str());
        let code = selftest(wav.filter(|p| Path::new(p).exists()));
        std::process::exit(code);
    }
    gui_main(&args);
}
