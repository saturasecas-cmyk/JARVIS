# J.A.R.V.I.S

Asistente de voz para Windows hecho 100 % en **Rust**: ligero, rápido y gratis.
Di **"hey Jarvis"** y habla con él; lee y busca tus archivos, escribe en el documento que tengas abierto, abre apps y controla el PC.

- **Cerebro:** Cloudflare Workers AI (Gemma 4) en tu Worker `jarvis` (`worker.js`).
- **Oído:** detección de "hey Jarvis" en local (openWakeWord) + Whisper en Cloudflare.
- **Voz:** neuronal, masculina, español de España (Piper), **sin conexión**. Si falta la carpeta `voz`, usa la voz de Windows.
- **Interfaz:** ventana futurista (egui) con modo segundo plano.

## Instalación
1. En GitHub → **Actions → Compilar Jarvis (.exe)** → último run verde → descarga el artefacto **Jarvis-windows** y descomprímelo.
2. Deja juntos `Jarvis.exe` y la carpeta `voz\` (no las separes).
3. Abre `Jarvis.exe`, pon la URL del Worker y tu token en Ajustes.

## Atajos
- `Ctrl+Alt+J`: hablar ahora (aunque esté en segundo plano).
- `Ctrl+Alt+H`: mostrar/ocultar la ventana.
- Accesos de Inicio: "Jarvis" y "Jarvis (escuchar)" (`Ctrl+Alt+Shift+J`).

## Seguridad
Solo lee/escribe en Escritorio, Documentos y Descargas; bloquea rutas del sistema, claves y contraseñas; pide confirmación para borrar (va a la Papelera), mover, cerrar ventanas y escribir con el teclado.

## Worker
`worker.js` + `wrangler.toml`; secreto `JARVIS_TOKEN`. El flujo `deploy-worker.yml` es opcional.
