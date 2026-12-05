//! Interfaz futurista (egui): reactor central que cambia segun el estado + registro de actividad.
use std::f32::consts::TAU;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Shape, Stroke};

use crate::shared::{Kind, Shared, Status};
use crate::win;

const BG: Color32 = Color32::from_rgb(3, 10, 18);
const PANEL: Color32 = Color32::from_rgb(6, 18, 30);
const DIM: Color32 = Color32::from_rgb(26, 74, 98);
const TEXT: Color32 = Color32::from_rgb(168, 220, 240);

struct Look {
    color: [f32; 3],
    label: &'static str,
    speed: f32,
    amp: f32,
}

fn look(s: Status) -> Look {
    match s {
        Status::Offline => Look { color: [255.0, 70.0, 70.0], label: "SIN CONEXION", speed: 0.2, amp: 0.10 },
        Status::Idle => Look { color: [0.0, 200.0, 255.0], label: "EN ESPERA", speed: 0.6, amp: 0.15 },
        Status::Listening => Look { color: [60.0, 255.0, 160.0], label: "ESCUCHANDO", speed: 1.4, amp: 0.60 },
        Status::Thinking => Look { color: [255.0, 190.0, 50.0], label: "PENSANDO", speed: 2.6, amp: 0.35 },
        Status::Speaking => Look { color: [0.0, 200.0, 255.0], label: "HABLANDO", speed: 1.0, amp: 0.90 },
    }
}

fn kind_color(k: Kind) -> Color32 {
    match k {
        Kind::User => TEXT,
        Kind::Jarvis => Color32::from_rgb(0, 200, 255),
        Kind::Tool => Color32::from_rgb(255, 190, 50),
        Kind::Sys => Color32::from_rgb(63, 122, 150),
        Kind::Err => Color32::from_rgb(255, 90, 90),
    }
}

fn kind_prefix(k: Kind) -> &'static str {
    match k {
        Kind::User => "TU     > ",
        Kind::Jarvis => "JARVIS > ",
        Kind::Tool => "  [] ",
        Kind::Err => "  ! ",
        Kind::Sys => "  . ",
    }
}

fn pt(c: Pos2, a: f32, r: f32) -> Pos2 {
    Pos2::new(c.x + a.cos() * r, c.y + a.sin() * r)
}

fn arc(p: &egui::Painter, c: Pos2, r: f32, start: f32, span: f32, stroke: Stroke) {
    let n = 40;
    let pts: Vec<Pos2> = (0..=n).map(|i| pt(c, start + span * i as f32 / n as f32, r)).collect();
    p.add(Shape::line(pts, stroke));
}

fn draw_hud(p: &egui::Painter, rect: Rect, col: Color32, rot: f32, amp: f32, t: f32, label: &str) {
    let c = rect.center();
    let r = (rect.width().min(rect.height()) * 0.30).max(40.0);
    let faint = |f: f32| col.gamma_multiply(f);
    p.circle_stroke(c, r * 1.32, Stroke::new(1.0, faint(0.18)));
    // marcas giratorias
    for i in 0..72 {
        let a = rot * 0.25 + i as f32 * TAU / 72.0;
        let len = if i % 6 == 0 { r * 0.09 } else { r * 0.04 };
        p.line_segment([pt(c, a, r * 1.22), pt(c, a, r * 1.22 - len)], Stroke::new(1.0, faint(0.5)));
    }
    // arcos
    arc(p, c, r * 1.08, rot, 1.9, Stroke::new(3.0, faint(0.9)));
    arc(p, c, r * 1.08, rot + 3.3, 1.2, Stroke::new(3.0, faint(0.6)));
    arc(p, c, r * 0.94, -rot * 1.3, 2.4, Stroke::new(2.0, faint(0.8)));
    arc(p, c, r * 0.94, -rot * 1.3 + 3.5, 1.0, Stroke::new(2.0, faint(0.5)));
    p.circle_stroke(c, r * 0.80, Stroke::new(1.0, faint(0.35)));
    // barras de voz
    for i in 0..56 {
        let a = i as f32 * TAU / 56.0;
        let wob = ((t * 7.0 + i as f32 * 0.9).sin() * (t * 3.1 + i as f32 * 0.37).cos()).abs();
        let len = r * (0.03 + 0.17 * amp * wob);
        p.line_segment([pt(c, a, r * 0.62), pt(c, a, r * 0.62 + len)], Stroke::new(2.0, faint(0.85)));
    }
    // nucleo
    let pulse = 1.0 + 0.06 * amp * (t * 3.0).sin();
    p.circle_filled(c, r * 0.34 * pulse, faint(0.14));
    p.circle_stroke(c, r * 0.34 * pulse, Stroke::new(2.0, col));
    let hex: Vec<Pos2> = (0..6).map(|i| pt(c, rot * 0.5 + i as f32 * TAU / 6.0, r * 0.26)).collect();
    p.add(Shape::closed_line(hex, Stroke::new(1.5, faint(0.8))));
    let tri: Vec<Pos2> = (0..3).map(|i| pt(c, -rot * 0.8 + i as f32 * TAU / 3.0, r * 0.17)).collect();
    p.add(Shape::convex_polygon(tri, faint(0.25), Stroke::new(1.5, col)));
    p.circle_filled(c, r * 0.04, Color32::WHITE);
    // cruz
    let s = Stroke::new(1.0, faint(0.25));
    p.line_segment([Pos2::new(c.x - r * 1.45, c.y), Pos2::new(c.x - r * 1.3, c.y)], s);
    p.line_segment([Pos2::new(c.x + r * 1.3, c.y), Pos2::new(c.x + r * 1.45, c.y)], s);
    // textos
    let size = (r * 0.13).max(14.0);
    p.text(Pos2::new(c.x, c.y + r * 1.52), Align2::CENTER_CENTER, "J.A.R.V.I.S", FontId::monospace(size), col);
    p.text(
        Pos2::new(c.x, c.y + r * 1.52 + size * 1.7),
        Align2::CENTER_CENTER,
        format!("//  {}  //", label),
        FontId::monospace((size * 0.55).max(10.0)),
        faint(0.7),
    );
}

pub struct JarvisApp {
    sh: Arc<Shared>,
    color: [f32; 3],
    rot: f32,
    amp: f32,
    input: String,
    history: Vec<String>,
    hist_pos: usize,
    autostart: bool,
    settings: bool,
    s_url: String,
    s_token: String,
    s_msg: String,
}

impl JarvisApp {
    pub fn new(cc: &eframe::CreationContext<'_>, sh: Arc<Shared>) -> Self {
        let _ = sh.ctx.set(cc.egui_ctx.clone());
        let mut v = egui::Visuals::dark();
        v.panel_fill = BG;
        v.window_fill = PANEL;
        v.extreme_bg_color = Color32::from_rgb(4, 16, 26);
        v.override_text_color = Some(TEXT);
        cc.egui_ctx.set_visuals(v);
        let cfg = sh.config.lock().map(|c| c.clone()).unwrap_or_default();
        let first = cfg.url.is_empty() || cfg.token.is_empty();
        JarvisApp {
            color: look(Status::Offline).color,
            rot: 0.0,
            amp: 0.0,
            input: String::new(),
            history: Vec::new(),
            hist_pos: 0,
            autostart: crate::shared::autostart_enabled(),
            settings: first,
            s_url: cfg.url.replace("wss://", "").replace("/ws", ""),
            s_token: cfg.token.clone(),
            s_msg: String::new(),
            sh,
        }
    }

    fn send_input(&mut self) {
        let t = self.input.trim().to_string();
        if t.is_empty() {
            return;
        }
        self.input.clear();
        self.history.push(t.clone());
        self.hist_pos = self.history.len();
        self.sh.log(Kind::User, &t);
        self.sh.submit(serde_json::json!({ "type": "user", "text": t }));
    }

    fn settings_window(&mut self, ctx: &egui::Context) {
        let mut open = self.settings;
        let mut save = false;
        let mut cancel = false;
        egui::Window::new("AJUSTES DE CONEXION").open(&mut open).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            ui.label("Direccion del servidor (ej. jarvis.saturasecas.workers.dev)");
            ui.add(egui::TextEdit::singleline(&mut self.s_url).desired_width(380.0));
            ui.add_space(6.0);
            ui.label("Contrasena");
            ui.add(egui::TextEdit::singleline(&mut self.s_token).password(true).desired_width(380.0));
            if !self.s_msg.is_empty() {
                ui.colored_label(kind_color(Kind::Err), &self.s_msg);
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("GUARDAR").clicked() {
                    save = true;
                }
                if ui.button("CANCELAR").clicked() {
                    cancel = true;
                }
            });
        });
        if save {
            if self.s_url.trim().is_empty() || self.s_token.trim().is_empty() {
                self.s_msg = "Rellena los dos campos.".into();
            } else {
                match crate::shared::save_config(&self.s_url, &self.s_token) {
                    Ok(_) => {
                        let cfg = crate::shared::load_config();
                        if let Ok(mut c) = self.sh.config.lock() {
                            *c = cfg;
                        }
                        self.sh.log(Kind::Sys, "Ajustes guardados.");
                        self.sh.reconnect.notify_one();
                        self.settings = false;
                        self.s_msg.clear();
                    }
                    Err(e) => self.s_msg = format!("No pude guardar: {}", e),
                }
            }
        } else if cancel || !open {
            self.settings = false;
        }
    }
}

impl eframe::App for JarvisApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // La X no cierra Jarvis: lo minimiza y sigue escuchando.
        if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
        let status = self.sh.status();
        let lk = look(status);
        let dt = ctx.input(|i| i.stable_dt).min(0.2);
        let t = ctx.input(|i| i.time) as f32;
        for k in 0..3 {
            self.color[k] += (lk.color[k] - self.color[k]) * 0.12;
        }
        self.rot += lk.speed * dt;
        let mut target = lk.amp;
        if status == Status::Speaking {
            target *= 0.55 + 0.45 * ((t * 9.0).sin() * (t * 5.3).sin()).abs();
        }
        self.amp += (target - self.amp) * 0.2;
        let col = Color32::from_rgb(self.color[0] as u8, self.color[1] as u8, self.color[2] as u8);

        let mut do_mic = false;
        let mut do_auto = false;
        let mut do_hf = false;
        let mut do_settings = false;
        let mut do_quit = false;
        let mut do_send = false;

        egui::TopBottomPanel::top("top").frame(egui::Frame::none().fill(BG).inner_margin(egui::Margin::symmetric(18, 10))).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("J.A.R.V.I.S").color(col).monospace().strong().size(18.0));
                ui.label(RichText::new("   //  ASISTENTE PERSONAL").color(DIM).monospace());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(win::now_full()).color(DIM).monospace());
                });
            });
        });

        egui::SidePanel::right("log").default_width(420.0).min_width(300.0).resizable(true)
            .frame(egui::Frame::none().fill(PANEL).inner_margin(egui::Margin::same(12)))
            .show(ctx, |ui| {
                ui.label(RichText::new("REGISTRO DE ACTIVIDAD").color(DIM).monospace().small().strong());
                ui.add_space(4.0);
                let h = (ui.available_height() - 86.0).max(60.0);
                egui::ScrollArea::vertical().max_height(h).auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
                    if let Ok(g) = self.sh.inner.lock() {
                        for (k, ts, text) in g.log.iter() {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(ts).color(DIM).monospace().size(11.0));
                                ui.label(RichText::new(format!("{}{}", kind_prefix(*k), text)).color(kind_color(*k)).monospace().size(12.0));
                            });
                        }
                    }
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let r = ui.add(egui::TextEdit::singleline(&mut self.input).desired_width(f32::INFINITY).hint_text("Escribe una orden y pulsa Enter"));
                    if r.has_focus() {
                        if ui.input(|i| i.key_pressed(egui::Key::ArrowUp)) && self.hist_pos > 0 {
                            self.hist_pos -= 1;
                            self.input = self.history[self.hist_pos].clone();
                        }
                        if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) && self.hist_pos < self.history.len() {
                            self.hist_pos += 1;
                            self.input = self.history.get(self.hist_pos).cloned().unwrap_or_default();
                        }
                    }
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        do_send = true;
                        r.request_focus();
                    }
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let mic_ok = self.sh.inner.lock().map(|g| g.mic_ok).unwrap_or(false);
                    let mic_on = self.sh.mic_on.load(Ordering::SeqCst);
                    let mic_txt = if mic_on { "MIC: ON" } else if mic_ok { "MIC: OFF" } else { "MIC: N/D" };
                    do_mic = ui.button(mic_txt).clicked();
                    do_auto = ui.button(if self.autostart { "ARRANQUE: ON" } else { "ARRANQUE: OFF" }).clicked();
                    let hf = crate::win::HANDSFREE.load(Ordering::SeqCst);
                    let hf_txt = if hf { egui::RichText::new("MANOS LIBRES: ON").color(egui::Color32::from_rgb(255, 90, 70)) } else { egui::RichText::new("MANOS LIBRES: OFF") };
                    do_hf = ui.button(hf_txt).clicked();
                    do_settings = ui.button("AJUSTES").clicked();
                    do_quit = ui.button("SALIR").clicked();
                });
            });

        egui::CentralPanel::default().frame(egui::Frame::none().fill(BG)).show(ctx, |ui| {
            let rect = ui.available_rect_before_wrap();
            draw_hud(&ui.painter_at(rect), rect, col, self.rot, self.amp, t, lk.label);
        });

        if do_send {
            self.send_input();
        }
        if do_mic {
            let ok = self.sh.inner.lock().map(|g| g.mic_ok).unwrap_or(false);
            if !ok {
                self.sh.log(Kind::Sys, "El microfono no esta disponible (falta el detector de voz).");
            } else {
                let now = !self.sh.mic_on.load(Ordering::SeqCst);
                self.sh.mic_on.store(now, Ordering::SeqCst);
                self.sh.log(Kind::Sys, if now { "Microfono activado." } else { "Microfono desactivado." });
            }
        }
        if do_hf {
            if crate::win::HANDSFREE.load(Ordering::SeqCst) {
                crate::win::handsfree_set(false);
                self.sh.log(Kind::Sys, "Manos libres desactivado: vuelvo a pedir permiso.");
            } else if crate::win::confirm("MODO MANOS LIBRES\n\nJarvis hara TODO sin pedirte permiso: ejecutar comandos, borrar a la Papelera, mover y escribir archivos, cerrar programas y editar en Google.\n\nSigue sin tocar claves ni contrasenas.\n\n¿Activarlo?") {
                crate::win::handsfree_set(true);
                self.sh.log(Kind::Sys, "MANOS LIBRES activado: Jarvis no pedira permiso para nada.");
            }
        }
        if do_auto {
            match crate::shared::set_autostart(!self.autostart) {
                Ok(v) => self.autostart = v,
                Err(e) => self.sh.log(Kind::Err, &format!("No pude cambiar el arranque automatico: {}", e)),
            }
        }
        if do_settings {
            self.settings = true;
        }
        if self.settings {
            self.settings_window(ctx);
        }
        if do_quit {
            std::process::exit(0);
        }

        // animacion ~25 fps; si esta minimizada o en segundo plano no se pide mas dibujo
        let minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        if !minimized {
            ctx.request_repaint_after(std::time::Duration::from_millis(40));
        }
    }
}
