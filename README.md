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

## Permisos de Jarvis
- **PC:** RAM/CPU/discos/procesos en vivo, cerrar procesos, ejecutar comandos de PowerShell, portapapeles, abrir y leer cualquier carpeta del disco, escribir en cualquier carpeta salvo Windows y Archivos de programa.
- **Siempre pide confirmación en pantalla** para: escribir/sustituir archivos, mover, renombrar, borrar, cerrar ventanas o procesos, ejecutar comandos y cambiar algo en Google.
- **Nunca toca** claves y contraseñas (`.ssh`, `.aws`, perfiles de navegador, archivos con "password", "token", "secret"...).
- **Internet:** `web_search` y `web_fetch` funcionan ya, sin configurar nada.

## Conectar Google (Drive, Docs, Sheets) — opcional
1. En https://console.cloud.google.com crea un proyecto, activa las APIs *Drive*, *Docs* y *Sheets*, y crea unas credenciales OAuth (tipo "Aplicación web").
2. Con https://developers.google.com/oauthplayground (usando tu propio client id/secret) autoriza los ámbitos `drive`, `documents` y `spreadsheets` y copia el *refresh token*.
3. Guárdalos como secretos del Worker: `GOOGLE_CLIENT_ID`, `GOOGLE_CLIENT_SECRET`, `GOOGLE_REFRESH_TOKEN`.
