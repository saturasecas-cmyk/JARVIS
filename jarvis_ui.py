"""Interfaz futurista de Jarvis.

Solo usa tkinter (viene con Python): sin dependencias y ligera para un PC flojo.
El dibujo del reactor (`draw_hud`) solo usa métodos básicos de un Canvas, así que se
puede probar fuera de Windows. Si la ventana está minimizada no se anima.
"""
import math
import queue
import time

BG = "#030a12"
PANEL = "#06131f"
GRID = "#071a28"
DIM = "#1b4a63"
TEXT = "#cfeaff"
WHITE = "#ffffff"
MONO = "Consolas"

STATES = {
    "offline": {"color": "#ff4d6d", "label": "SIN CONEXIÓN", "speed": 0.15, "amp": 0.0},
    "idle": {"color": "#00d9ff", "label": "EN LÍNEA", "speed": 0.35, "amp": 0.05},
    "listening": {"color": "#35ffb0", "label": "ESCUCHANDO", "speed": 0.6, "amp": 1.0},
    "thinking": {"color": "#ffb347", "label": "PROCESANDO", "speed": 2.4, "amp": 0.25},
    "speaking": {"color": "#00e5ff", "label": "HABLANDO", "speed": 0.8, "amp": 0.85},
}


def _rgb(h):
    h = h.lstrip("#")
    return int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16)


def mix(a, b, t):
    """Mezcla dos colores #rrggbb (t=0 -> a, t=1 -> b)."""
    ra, ga, ba = _rgb(a)
    rb, gb, bb = _rgb(b)
    return "#%02x%02x%02x" % (round(ra + (rb - ra) * t), round(ga + (gb - ga) * t), round(ba + (bb - ba) * t))


def draw_grid(c, w, h):
    c.delete("bg")
    step = 40
    for x in range(0, int(w), step):
        c.create_line(x, 0, x, h, fill=GRID, tags="bg")
    for y in range(0, int(h), step):
        c.create_line(0, y, w, y, fill=GRID, tags="bg")


def draw_hud(c, w, h, p):
    """Dibuja el reactor. p: color, label, rot (rad), amp (0-1), t (s)."""
    c.delete("hud")
    col, t, rot, amp = p["color"], p["t"], p["rot"], p["amp"]
    cx, cy = w / 2, h * 0.44
    R = max(60.0, min(w * 0.42, h * 0.34))
    dim, mid = mix(col, BG, 0.72), mix(col, BG, 0.4)
    cos, sin, pi = math.cos, math.sin, math.pi

    def line(x0, y0, x1, y1, **kw):
        c.create_line(x0, y0, x1, y1, tags="hud", **kw)

    def arc(r, start_deg, extent, **kw):
        c.create_arc(cx - r, cy - r, cx + r, cy + r, start=start_deg, extent=extent, style="arc", tags="hud", **kw)

    def disc(r, **kw):
        c.create_oval(cx - r, cy - r, cx + r, cy + r, tags="hud", **kw)

    def poly(r, n, a0, **kw):
        pts = []
        for i in range(n):
            a = a0 + i * 2 * pi / n
            pts += [cx + r * cos(a), cy + r * sin(a)]
        c.create_polygon(*pts, tags="hud", **kw)

    # Marcas exteriores
    n = 60
    for i in range(n):
        a = rot * 0.25 + i * 2 * pi / n
        big = i % 5 == 0
        r1, r2 = R * 0.98, R * (1.05 if big else 1.01)
        line(cx + r1 * cos(a), cy + r1 * sin(a), cx + r2 * cos(a), cy + r2 * sin(a),
             fill=mid if big else dim, width=2 if big else 1)
    disc(R * 0.94, outline=dim, width=1)

    # Anillos
    d = math.degrees(rot)
    for k in range(3):
        arc(R * 0.88, d + k * 120, 80, outline=col, width=4)
    for k in range(18):
        arc(R * 0.76, -d * 0.7 + k * 20, 12, outline=mid, width=2)
    for k in range(2):
        arc(R * 0.62, d * 1.6 + k * 180, 100, outline=col, width=7)

    # Barras de nivel (reaccionan a la voz)
    bars = 48
    r0 = R * 0.46
    for i in range(bars):
        a = i * 2 * pi / bars + rot * 0.1
        lvl = amp * (0.35 + 0.65 * abs(sin(i * 0.55 + t * 6.5) * cos(i * 0.23 - t * 3.1)))
        ln = R * 0.03 + lvl * R * 0.14
        line(cx + r0 * cos(a), cy + r0 * sin(a), cx + (r0 + ln) * cos(a), cy + (r0 + ln) * sin(a),
             fill=mix(col, WHITE, 0.35) if lvl > 0.55 else col, width=3)

    # Núcleo
    core = R * 0.34 * (1 + 0.04 * sin(t * 2.2) + amp * 0.05 * sin(t * 11))
    for k in range(5, 0, -1):
        disc(core * (1 + 0.1 * k), fill=mix(BG, col, 0.05 * (6 - k)), outline="")
    disc(core, fill=mix(BG, col, 0.22), outline=col, width=2)
    poly(core * 0.78, 6, -rot * 0.5, fill="", outline=col, width=2)
    poly(core * 0.45, 3, rot * 0.8, fill=mix(BG, col, 0.55), outline=col, width=1)
    disc(core * 0.12, fill=mix(col, WHITE, 0.75), outline="")

    # Mira exterior
    for k in range(4):
        a = k * pi / 2
        line(cx + R * 1.09 * cos(a), cy + R * 1.09 * sin(a), cx + R * 1.2 * cos(a), cy + R * 1.2 * sin(a), fill=col, width=2)
        line(cx + R * 1.2 * cos(a) - 4 * sin(a), cy + R * 1.2 * sin(a) + 4 * cos(a),
             cx + R * 1.2 * cos(a) + 4 * sin(a), cy + R * 1.2 * sin(a) - 4 * cos(a), fill=col, width=2)

    # Textos
    size = max(14, int(R * 0.13))
    c.create_text(cx, cy + R * 1.34, text="J.A.R.V.I.S", fill=col, font=(MONO, size, "bold"), tags="hud")
    c.create_text(cx, cy + R * 1.34 + size * 1.7, text="//  " + p["label"] + "  //", fill=mid,
                  font=(MONO, max(9, size // 2)), tags="hud")


class JarvisApp:
    """Ventana principal. Habla con el resto del programa por una cola de eventos."""

    def __init__(self, events, on_submit, on_mic, on_autostart, on_settings, mic_ok=True, autostart_on=False, minimized=False):
        import tkinter as tk

        self.tk = tk
        self.events = events
        self.on_submit, self.on_mic, self.on_autostart, self.on_settings = on_submit, on_mic, on_autostart, on_settings
        self.state = "offline"
        self.color = STATES["offline"]["color"]
        self.rot = 0.0
        self.amp = 0.0
        self.last = time.time()
        self.mic_on = mic_ok
        self.mic_ok = mic_ok
        self.autostart_on = autostart_on
        self.history = []
        self.hist_pos = 0

        root = self.root = tk.Tk()
        root.title("J.A.R.V.I.S")
        root.configure(bg=BG)
        root.geometry("1020x640")
        root.minsize(840, 520)

        # Barra superior
        top = tk.Frame(root, bg=BG)
        top.pack(fill="x", padx=18, pady=(12, 0))
        tk.Label(top, text="◢ J.A.R.V.I.S", bg=BG, fg=STATES["idle"]["color"], font=(MONO, 15, "bold")).pack(side="left")
        tk.Label(top, text="   //  ASISTENTE PERSONAL", bg=BG, fg=DIM, font=(MONO, 10)).pack(side="left", pady=(4, 0))
        self.clock = tk.Label(top, text="", bg=BG, fg=DIM, font=(MONO, 11))
        self.clock.pack(side="right")
        tk.Frame(root, bg=DIM, height=1).pack(fill="x", padx=18, pady=(8, 0))

        body = tk.Frame(root, bg=BG)
        body.pack(fill="both", expand=True, padx=18, pady=12)
        body.columnconfigure(0, weight=11)
        body.columnconfigure(1, weight=9)
        body.rowconfigure(0, weight=1)

        self.canvas = tk.Canvas(body, bg=BG, highlightthickness=0)
        self.canvas.grid(row=0, column=0, sticky="nsew")
        self.canvas.bind("<Configure>", lambda e: draw_grid(self.canvas, e.width, e.height))

        # Panel derecho
        side = tk.Frame(body, bg=PANEL, highlightthickness=1, highlightbackground=DIM)
        side.grid(row=0, column=1, sticky="nsew", padx=(14, 0))
        tk.Frame(side, bg=STATES["idle"]["color"], height=2).pack(fill="x")
        tk.Label(side, text="REGISTRO DE ACTIVIDAD", bg=PANEL, fg=DIM, font=(MONO, 9, "bold"), anchor="w").pack(fill="x", padx=12, pady=(10, 4))

        self.log = tk.Text(side, bg=PANEL, fg=TEXT, font=(MONO, 10), wrap="word", bd=0, highlightthickness=0,
                           padx=12, pady=4, state="disabled", cursor="arrow", spacing3=3)
        self.log.pack(fill="both", expand=True)
        self.log.tag_configure("ts", foreground=DIM)
        self.log.tag_configure("user", foreground=TEXT)
        self.log.tag_configure("jarvis", foreground=STATES["idle"]["color"])
        self.log.tag_configure("jarvis_p", foreground=STATES["idle"]["color"], font=(MONO, 10, "bold"))
        self.log.tag_configure("sys", foreground="#3f7a96")
        self.log.tag_configure("tool", foreground=STATES["thinking"]["color"])
        self.log.tag_configure("err", foreground=STATES["offline"]["color"])

        row = tk.Frame(side, bg=PANEL)
        row.pack(fill="x", padx=12, pady=(6, 8))
        tk.Label(row, text="›", bg=PANEL, fg=STATES["idle"]["color"], font=(MONO, 14, "bold")).pack(side="left")
        self.entry = tk.Entry(row, bg="#04101a", fg=WHITE, insertbackground=STATES["idle"]["color"], relief="flat",
                              font=(MONO, 11), highlightthickness=1, highlightbackground=DIM,
                              highlightcolor=STATES["idle"]["color"])
        self.entry.pack(side="left", fill="x", expand=True, padx=(8, 0), ipady=5)
        self.entry.bind("<Return>", self._send)
        self.entry.bind("<Up>", lambda e: self._hist(-1))
        self.entry.bind("<Down>", lambda e: self._hist(1))

        btns = tk.Frame(side, bg=PANEL)
        btns.pack(fill="x", padx=12, pady=(0, 12))
        self.btn_mic = self._button(btns, "", self._toggle_mic)
        self.btn_auto = self._button(btns, "", self._toggle_auto)
        self._button(btns, "AJUSTES", lambda: self.on_settings(self))
        self._button(btns, "SALIR", self.close)
        self._refresh_buttons()

        root.protocol("WM_DELETE_WINDOW", self.minimize)  # la X no cierra: Jarvis sigue escuchando
        self.entry.focus_set()
        if minimized:
            root.iconify()
        self.closing = False
        self.root.after(40, self._pump)
        self.root.after(33, self._tick)

    # ---- widgets ----
    def _button(self, parent, text, cmd):
        b = self.tk.Button(parent, text=text, command=cmd, bg=PANEL, fg=STATES["idle"]["color"], activebackground=STATES["idle"]["color"],
                           activeforeground=BG, relief="flat", bd=0, padx=10, pady=5, font=(MONO, 9, "bold"), cursor="hand2",
                           highlightthickness=1, highlightbackground=DIM)
        b.pack(side="left", padx=(0, 8))
        return b

    def _refresh_buttons(self):
        self.btn_mic.configure(text="MIC: ON" if self.mic_on else ("MIC: OFF" if self.mic_ok else "MIC: N/D"))
        self.btn_auto.configure(text="ARRANQUE: ON" if self.autostart_on else "ARRANQUE: OFF")

    def _toggle_mic(self):
        if not self.mic_ok:
            self.add_log("sys", "El micrófono no está disponible (¿falta el detector de voz?).")
            return
        self.mic_on = not self.mic_on
        self.on_mic(self.mic_on)
        self._refresh_buttons()
        self.add_log("sys", "Micrófono " + ("activado." if self.mic_on else "desactivado."))

    def _toggle_auto(self):
        try:
            self.autostart_on = self.on_autostart(not self.autostart_on)
        except Exception as e:
            self.add_log("err", f"No pude cambiar el arranque automático: {e}")
        self._refresh_buttons()

    def _send(self, _=None):
        text = self.entry.get().strip()
        if not text:
            return
        self.entry.delete(0, "end")
        self.history.append(text)
        self.hist_pos = len(self.history)
        self.add_log("user", text)
        self.on_submit({"type": "user", "text": text})

    def _hist(self, d):
        if not self.history:
            return "break"
        self.hist_pos = max(0, min(len(self.history), self.hist_pos + d))
        self.entry.delete(0, "end")
        if self.hist_pos < len(self.history):
            self.entry.insert(0, self.history[self.hist_pos])
        return "break"

    # ---- registro ----
    def add_log(self, kind, text):
        prefix = {"user": "TÚ     › ", "jarvis": "JARVIS › ", "tool": "  ⚙ ", "err": "  ! ", "sys": "  · "}.get(kind, "  · ")
        lg = self.log
        lg.configure(state="normal")
        lg.insert("end", time.strftime("%H:%M:%S ") , "ts")
        lg.insert("end", prefix, "jarvis_p" if kind == "jarvis" else kind)
        lg.insert("end", text + "\n", kind)
        lines = int(lg.index("end-1c").split(".")[0])
        if lines > 400:
            lg.delete("1.0", f"{lines - 400}.0")
        lg.see("end")
        lg.configure(state="disabled")

    # ---- bucle ----
    def _pump(self):
        try:
            while True:
                ev = self.events.get_nowait()
                if ev[0] == "status" and ev[1] in STATES:
                    self.state = ev[1]
                elif ev[0] == "log":
                    self.add_log(ev[1], ev[2])
                elif ev[0] == "mic_unavailable":
                    self.mic_ok = self.mic_on = False
                    self._refresh_buttons()
                elif ev[0] == "show":
                    self.show()
                elif ev[0] == "toggle":
                    self.toggle()
                elif ev[0] == "quit":
                    return self.close()
        except queue.Empty:
            pass
        if not self.closing:
            self.root.after(40, self._pump)

    def _tick(self):
        if self.closing:
            return
        now = time.time()
        dt = min(0.2, now - self.last)
        self.last = now
        if self.root.state() in ("iconic", "withdrawn"):  # minimizada u oculta: no gastar CPU
            self.root.after(500, self._tick)
            return
        self.clock.configure(text=time.strftime("%d/%m/%Y   %H:%M:%S"))
        self.step(dt, now)
        self.root.after(40, self._tick)

    def step(self, dt, now):
        cfg = STATES[self.state]
        self.color = mix(self.color, cfg["color"], 0.12)
        self.rot += cfg["speed"] * dt
        target = cfg["amp"]
        if self.state == "speaking":
            target *= 0.55 + 0.45 * abs(math.sin(now * 9) * math.sin(now * 5.3))
        self.amp += (target - self.amp) * 0.2
        w, h = self.canvas.winfo_width(), self.canvas.winfo_height()
        if w > 50 and h > 50:
            draw_hud(self.canvas, w, h, {"color": self.color, "label": cfg["label"], "rot": self.rot, "amp": self.amp, "t": now})

    def minimize(self):
        self.root.iconify()

    def show(self):
        self.root.deiconify()
        self.root.lift()
        self.root.attributes("-topmost", True)
        self.root.after(200, lambda: self.root.attributes("-topmost", False))
        self.entry.focus_set()

    def toggle(self):
        if self.root.state() in ("iconic", "withdrawn"):
            self.show()
        else:
            self.root.withdraw()  # oculta del todo; Jarvis sigue escuchando

    def close(self):
        self.closing = True
        try:
            self.root.destroy()
        finally:
            import os
            os._exit(0)

    def run(self):
        self.root.mainloop()


def ask_settings(root, url="", token="", first_run=False):
    """Ventana modal para la dirección y la contraseña. Devuelve (url, token) o None."""
    import tkinter as tk

    result = {}
    win = tk.Toplevel(root)
    win.title("Ajustes de Jarvis")
    win.configure(bg=PANEL)
    win.resizable(False, False)
    win.transient(root)
    cyan = STATES["idle"]["color"]
    tk.Label(win, text="CONEXIÓN" if not first_run else "PRIMERA VEZ: CONECTA CON TU SERVIDOR", bg=PANEL, fg=cyan,
             font=(MONO, 11, "bold")).pack(anchor="w", padx=18, pady=(16, 8))

    def field(label, value, secret=False):
        tk.Label(win, text=label, bg=PANEL, fg=DIM, font=(MONO, 9)).pack(anchor="w", padx=18)
        e = tk.Entry(win, width=46, bg="#04101a", fg=WHITE, insertbackground=cyan, relief="flat", font=(MONO, 11),
                     show="•" if secret else "", highlightthickness=1, highlightbackground=DIM, highlightcolor=cyan)
        e.insert(0, value)
        e.pack(padx=18, pady=(2, 10), ipady=4)
        return e

    e_url = field("Dirección del servidor (ej. jarvis.saturasecas.workers.dev)", url.replace("wss://", "").replace("/ws", ""))
    e_tok = field("Contraseña", token, secret=True)
    msg = tk.Label(win, text="", bg=PANEL, fg=STATES["offline"]["color"], font=(MONO, 9))
    msg.pack(anchor="w", padx=18)

    def save():
        u, k = e_url.get().strip(), e_tok.get().strip()
        if not u or not k:
            msg.configure(text="Rellena los dos campos.")
            return
        result["v"] = (u, k)
        win.destroy()

    row = tk.Frame(win, bg=PANEL)
    row.pack(fill="x", padx=18, pady=(8, 16))
    tk.Button(row, text="GUARDAR", command=save, bg=cyan, fg=BG, activebackground=WHITE, relief="flat", bd=0,
              font=(MONO, 10, "bold"), padx=14, pady=5, cursor="hand2").pack(side="left")
    tk.Button(row, text="CANCELAR", command=win.destroy, bg=PANEL, fg=cyan, relief="flat", bd=0, font=(MONO, 10),
              padx=14, pady=5, cursor="hand2", highlightthickness=1, highlightbackground=DIM).pack(side="left", padx=8)
    win.bind("<Return>", lambda e: save())
    win.update_idletasks()
    x = root.winfo_rootx() + max(0, (root.winfo_width() - win.winfo_width()) // 2)
    y = root.winfo_rooty() + max(0, (root.winfo_height() - win.winfo_height()) // 3)
    win.geometry(f"+{x}+{y}")
    win.grab_set()
    e_url.focus_set()
    root.wait_window(win)
    return result.get("v")
