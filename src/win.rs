//! Utilidades de Windows (Win32 directo, sin dependencias pesadas).
use std::process::{Command, Stdio};
use std::os::windows::process::CommandExt;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, SYSTEMTIME};
use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows_sys::Win32::System::Diagnostics::Debug::Beep;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Modo manos libres: Jarvis no pide permiso para nada.
pub static HANDSFREE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn handsfree_file() -> std::path::PathBuf {
    crate::shared::config_path().with_file_name("manoslibres.txt")
}

pub fn handsfree_load() {
    let on = std::fs::read_to_string(handsfree_file()).map(|t| t.trim() == "1").unwrap_or(false);
    HANDSFREE.store(on, std::sync::atomic::Ordering::SeqCst);
}

pub fn handsfree_set(on: bool) {
    HANDSFREE.store(on, std::sync::atomic::Ordering::SeqCst);
    let _ = std::fs::write(handsfree_file(), if on { "1" } else { "0" });
}

pub fn confirm(text: &str) -> bool {
    if HANDSFREE.load(std::sync::atomic::Ordering::SeqCst) {
        return true;
    }
    let t: String = text.chars().take(900).collect();
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            w(&t).as_ptr(),
            w("Jarvis necesita tu permiso").as_ptr(),
            MB_YESNO | MB_ICONQUESTION | MB_SETFOREGROUND | MB_TOPMOST,
        ) == IDYES
    }
}

/// (proceso, titulo) de la ventana activa.
pub fn fg() -> (String, String) {
    unsafe {
        let h = GetForegroundWindow();
        if h.is_null() {
            return (String::new(), String::new());
        }
        let mut buf = [0u16; 256];
        let n = GetWindowTextW(h, buf.as_mut_ptr(), 256);
        let title = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, &mut pid);
        let mut exe = String::new();
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if !p.is_null() {
            let mut b = [0u16; 520];
            let mut size = 520u32;
            if QueryFullProcessImageNameW(p, 0, b.as_mut_ptr(), &mut size) != 0 {
                let full = String::from_utf16_lossy(&b[..size as usize]);
                exe = full.rsplit('\\').next().unwrap_or("").to_lowercase();
            }
            CloseHandle(p);
        }
        (exe, title)
    }
}

pub fn key(vk: u16, scan: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 },
        },
    }
}

pub fn send(inputs: &[INPUT]) {
    unsafe {
        SendInput(inputs.len() as u32, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32);
    }
}

pub fn tap(vk: u16) {
    send(&[key(vk, 0, 0), key(vk, 0, KEYEVENTF_KEYUP)]);
}

pub fn type_chars(text: &str) {
    for ch in text.chars() {
        match ch {
            '\n' => tap(VK_RETURN),
            '\t' => tap(VK_TAB),
            c => {
                let mut b = [0u16; 2];
                for u in c.encode_utf16(&mut b).iter() {
                    send(&[key(0, *u, KEYEVENTF_UNICODE), key(0, *u, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)]);
                }
            }
        }
    }
}

unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> i32 {
    let v = &mut *(lparam as *mut Vec<(isize, String)>);
    if IsWindowVisible(hwnd) != 0 {
        let n = GetWindowTextLengthW(hwnd);
        if n > 0 {
            let mut buf = vec![0u16; n as usize + 1];
            let m = GetWindowTextW(hwnd, buf.as_mut_ptr(), n + 1);
            let title = String::from_utf16_lossy(&buf[..m.max(0) as usize]);
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if title != "Program Manager" && title != "Settings" && pid != std::process::id() {
                v.push((hwnd as isize, title));
            }
        }
    }
    1
}

/// Ventanas visibles con titulo (sin la propia de Jarvis).
pub fn windows() -> Vec<(isize, String)> {
    let mut v: Vec<(isize, String)> = Vec::new();
    unsafe {
        EnumWindows(Some(enum_cb), &mut v as *mut _ as LPARAM);
    }
    v
}

pub fn close_window(hwnd: isize) {
    unsafe {
        PostMessageW(hwnd as HWND, WM_CLOSE, 0, 0);
    }
}

pub fn shell_open(target: &str) -> Result<(), String> {
    unsafe {
        let r = ShellExecuteW(
            std::ptr::null_mut(),
            w("open").as_ptr(),
            w(target).as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        );
        if (r as isize) > 32 {
            Ok(())
        } else {
            Err(format!("Windows no pudo abrirlo (codigo {})", r as isize))
        }
    }
}

pub fn beep(freq: u32) {
    unsafe {
        Beep(freq, 110);
    }
}

pub fn disk_free_total_gb() -> (u64, u64) {
    unsafe {
        let (mut free, mut total, mut tf) = (0u64, 0u64, 0u64);
        GetDiskFreeSpaceExW(w("C:\\").as_ptr(), &mut free, &mut total, &mut tf);
        (free >> 30, total >> 30)
    }
}

pub fn now_hms() -> String {
    unsafe {
        let mut st: SYSTEMTIME = std::mem::zeroed();
        GetLocalTime(&mut st);
        format!("{:02}:{:02}:{:02}", st.wHour, st.wMinute, st.wSecond)
    }
}

pub fn now_full() -> String {
    unsafe {
        let mut st: SYSTEMTIME = std::mem::zeroed();
        GetLocalTime(&mut st);
        format!("{:02}/{:02}/{} {:02}:{:02}:{:02}", st.wDay, st.wMonth, st.wYear, st.wHour, st.wMinute, st.wSecond)
    }
}

// ---- ventana principal de Jarvis (se controla por Win32 para que funcione aunque este oculta) ----
fn main_hwnd() -> HWND {
    unsafe { FindWindowW(std::ptr::null(), w("J.A.R.V.I.S").as_ptr()) }
}

pub fn show_main() {
    unsafe {
        let h = main_hwnd();
        if !h.is_null() {
            ShowWindow(h, SW_SHOW);
            ShowWindow(h, SW_RESTORE);
            SetForegroundWindow(h);
        }
    }
}

pub fn hide_main() {
    unsafe {
        let h = main_hwnd();
        if !h.is_null() {
            ShowWindow(h, SW_HIDE);
        }
    }
}

pub fn toggle_main() {
    unsafe {
        let h = main_hwnd();
        if h.is_null() {
            return;
        }
        if IsWindowVisible(h) != 0 && IsIconic(h) == 0 {
            hide_main();
        } else {
            show_main();
        }
    }
}

// ---- atajos globales ----
pub struct Hotkey {
    pub id: i32,
    pub mods: u32,
    pub vk: u32,
    pub name: &'static str,
    pub action: Box<dyn Fn() + Send>,
}

/// Registra los atajos y bloquea escuchando el bucle de mensajes (llamar desde un hilo propio).
pub fn run_hotkeys(list: Vec<Hotkey>, on_fail: impl Fn(&str)) {
    unsafe {
        for h in &list {
            if RegisterHotKey(std::ptr::null_mut(), h.id, h.mods | MOD_NOREPEAT, h.vk) == 0 {
                on_fail(h.name);
            }
        }
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            if msg.message == WM_HOTKEY {
                if let Some(h) = list.iter().find(|h| h.id as usize == msg.wParam) {
                    (h.action)();
                }
            }
        }
    }
}

pub fn hotkey_selftest() -> bool {
    unsafe {
        let ok = RegisterHotKey(std::ptr::null_mut(), 0x7001, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 0x87) != 0;
        UnregisterHotKey(std::ptr::null_mut(), 0x7001);
        ok
    }
}

pub const MODS_CTRL_ALT: u32 = MOD_CONTROL | MOD_ALT;
pub const MODS_CTRL_ALT_SHIFT: u32 = MOD_CONTROL | MOD_ALT | MOD_SHIFT;

// ---- PowerShell (sin ventana, con limite de tiempo) ----
pub fn powershell(script: &str, envs: &[(&str, &str)], secs: u64) -> Result<(i32, String), String> {
    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-NonInteractive", "-Command", script])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .creation_flags(0x0800_0000);
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let deadline = Instant::now() + Duration::from_secs(secs);
    loop {
        match child.try_wait() {
            Ok(Some(st)) => {
                let mut err = String::new();
                if let Some(mut s) = child.stderr.take() {
                    use std::io::Read;
                    let _ = s.read_to_string(&mut err);
                }
                return Ok((st.code().unwrap_or(-1), err));
            }
            Ok(None) => {
                if Instant::now() > deadline {
                    let _ = child.kill();
                    return Err("PowerShell tardo demasiado".into());
                }
                std::thread::sleep(Duration::from_millis(40));
            }
            Err(e) => return Err(e.to_string()),
        }
    }
}

/// Voz masculina de Windows (sin conexion).
pub fn speak_sapi(text: &str) {
    let ps = "Add-Type -AssemblyName System.Speech; $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; $s.Rate = 0; \
              try { $s.SelectVoiceByHints([System.Speech.Synthesis.VoiceGender]::Male, [System.Speech.Synthesis.VoiceAge]::NotSet, 0, [System.Globalization.CultureInfo]'es-ES') } \
              catch { try { $s.SelectVoiceByHints([System.Speech.Synthesis.VoiceGender]::Male) } catch {} }; \
              $s.Speak($env:JARVIS_SAY)";
    let t: String = text.chars().take(600).collect();
    let _ = powershell(ps, &[("JARVIS_SAY", &t)], 90);
}

/// Reproduce un WAV en memoria y espera a que termine.
pub fn play_wav(bytes: &[u8]) {
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_MEMORY, SND_NODEFAULT};
    unsafe {
        PlaySoundW(bytes.as_ptr() as *const u16, std::ptr::null_mut(), SND_MEMORY | SND_NODEFAULT);
    }
}

/// PowerShell capturando la salida (stdout + stderr), con limite de tiempo.
pub fn powershell_out(script: &str, envs: &[(&str, &str)], secs: u64) -> Result<(i32, String), String> {
    use std::io::Read;
    let full = format!("[Console]::OutputEncoding=[Text.Encoding]::UTF8; $ProgressPreference='SilentlyContinue'; {}", script);
    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-NonInteractive", "-Command", &full])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(0x0800_0000);
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let mut so = child.stdout.take().ok_or("sin stdout")?;
    let mut se = child.stderr.take().ok_or("sin stderr")?;
    let t1 = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = so.read_to_end(&mut b);
        String::from_utf8_lossy(&b).to_string()
    });
    let t2 = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = se.read_to_end(&mut b);
        String::from_utf8_lossy(&b).to_string()
    });
    let deadline = Instant::now() + Duration::from_secs(secs);
    loop {
        match child.try_wait() {
            Ok(Some(st)) => {
                let out = t1.join().unwrap_or_default();
                let err = t2.join().unwrap_or_default();
                let mut text = out.trim().to_string();
                if !err.trim().is_empty() {
                    text.push_str("\n[errores] ");
                    text.push_str(err.trim());
                }
                return Ok((st.code().unwrap_or(-1), text));
            }
            Ok(None) => {
                if Instant::now() > deadline {
                    let _ = child.kill();
                    return Err("el comando tardo demasiado y se cancelo".into());
                }
                std::thread::sleep(Duration::from_millis(40));
            }
            Err(e) => return Err(e.to_string()),
        }
    }
}
