# Jarvis (gratis, todo en GitHub)

Cerebro y reconocimiento de voz en Cloudflare (gratis) + agente ligero en tu PC con Windows.

**Flujo:** programas en GitHub → GitHub Actions compila el `.exe` → tú lo descargas y lo ejecutas. No necesitas instalar Python ni Node.

## Qué sabe hacer
- **Escucha** "hey Jarvis" (detector local, casi no gasta CPU). Tras el pitido, di tu orden y calla un segundo.
- **Lee** archivos de texto, código y Word (`.docx`) de tu carpeta de usuario.
- **Escribe en el documento que tengas abierto** (Bloc de notas, Word, WordPad, VS Code...) donde esté el cursor.
- **Crea o amplía** archivos de texto en Escritorio, Documentos y Descargas (te pide permiso con una ventana).
- **Abre cualquier app instalada** (por nombre, desde el menú Inicio), archivos, carpetas y páginas web.
- **Toca archivos**: crea carpetas, mueve, copia, renombra y borra (a la Papelera, recuperable) en Escritorio, Documentos y Descargas; mover, renombrar, borrar y cerrar ventanas piden tu permiso con una ventana.
- Lista y cierra ventanas, sube/baja el volumen, pausa música, bloquea el PC, copia/pega/guarda en tu editor.
- Busca archivos (también por todo tu usuario), ordena el escritorio (con permiso) y da info del PC.
- **Habla** con una voz masculina neuronal de Microsoft (`es-ES-AlvaroNeural`, gratis y sin clave; necesita internet). Sin internet o si el servicio falla, usa la voz masculina de Windows. Cambia de voz con la variable `JARVIS_VOICE` (por ejemplo `es-MX-JorgeNeural` o `es-AR-TomasNeural`).

## Modo segundo plano y atajos
Jarvis tiene que estar **corriendo** para oírte (un programa cerrado no puede escuchar el micrófono), pero no hace falta tenerlo a la vista:
- **X** de la ventana = minimizar; Jarvis sigue escuchando. **SALIR** lo cierra de verdad.
- **Ctrl+Alt+J**: escuchar ahora, sin decir "hey Jarvis" (pitido y habla).
- **Ctrl+Alt+H**: mostrar u ocultar la ventana del todo.
- Activa **ARRANQUE: ON** y Jarvis se abre solo, minimizado, al encender Windows.
- Si lo cerraste: **Ctrl+Alt+Shift+J** (atajo del menú Inicio, se crea al abrir Jarvis una vez) lo abre y se pone a escuchar. También sirve `Jarvis.exe --listen`.

## Versión en Rust (ligera)
Hay un segundo programa equivalente escrito en Rust (carpeta `rust/`): un solo `Jarvis.exe` de unos 27 MB, sin carpeta de librerías y con mucha menos memoria que la versión de Python. Misma voz, mismos atajos, mismas herramientas y mismos ajustes (comparte `%APPDATA%\Jarvis\config.json`).
- Descárgalo en **Actions → "Compilar Jarvis Rust (.exe)" → Artifacts → `Jarvis-rust-windows`**.
- **Voz:** la versión de Rust habla con la voz masculina de Windows (sin internet). La voz neuronal natural solo está en la versión de Python.
- No abras a la vez la versión de Python y la de Rust: usan el mismo puerto y la segunda avisa a la primera y se cierra.
- Su interfaz usa OpenGL; si tu tarjeta gráfica es muy antigua y la ventana no abre, usa la versión de Python.

## Instalación
1. En el repo: pestaña **Actions** → "Compilar Jarvis (.exe)" → última ejecución verde → **Artifacts** → descarga `Jarvis-windows` y descomprímelo en una carpeta fija (por ejemplo `C:\Jarvis`).
2. Abre `Jarvis.exe`. La primera vez te pide la dirección del servidor (`jarvis.saturasecas.workers.dev`) y la contraseña; se guardan en tu PC.
3. Di "hey Jarvis", espera el pitido y habla, o escribe abajo en la ventana.
4. Botones de la ventana: **MIC** (activa o apaga la escucha), **ARRANQUE** (abre Jarvis minimizado al encender Windows) y **AJUSTES** (cambiar dirección o contraseña). No muevas la carpeta si activas el arranque.

Windows pedirá permiso para el micrófono la primera vez: *Configuración → Privacidad → Micrófono → permitir apps de escritorio*. SmartScreen puede avisar de que el `.exe` no está firmado: es normal.

## Interfaz
Reactor central que cambia según lo que hace: azul en espera, verde escuchando, ámbar pensando, azul con barras al hablar y rojo sin conexión. A la derecha, el registro de lo que dices, lo que responde y las herramientas que usa. Minimizada no gasta CPU.

## Ejemplos
- "Hey Jarvis… ¿qué hay en mi escritorio?"
- "Lee el archivo apuntes y resúmelo."
- "Escribe en mi documento: reunión mañana a las diez." (haz clic en el documento antes)
- "Crea un archivo lista.txt con tres ideas para el servidor."

## Seguridad
- Solo lee dentro de tu carpeta de usuario y nunca `.ssh`, `AppData`, ni archivos con nombres como *password*, *token* o *secret*.
- Solo escribe en Escritorio, Documentos y Descargas, nunca sobrescribe, y siempre pide confirmación.
- Solo teclea en apps de la lista `TYPE_ALLOWED` (nunca en terminales ni navegadores) y se detiene si cambias de ventana.
- Abre apps instaladas (accesos del menú Inicio) y archivos normales; nunca ejecuta `.exe`, `.bat`, `.ps1` y similares, ni órdenes arbitrarias de terminal.
- Mover, renombrar, borrar y cerrar ventanas piden confirmación. Borrar va a la Papelera y no toca las carpetas principales ni nada fuera de Escritorio, Documentos y Descargas.
- Los atajos de teclado (copiar, pegar, guardar...) solo se pulsan si el editor activo está en `TYPE_ALLOWED`.
- El texto de los archivos que lee se trata como datos, pero un modelo pequeño puede equivocarse: no le pidas que lea archivos de origen dudoso.
- El audio se envía a tu Worker de Cloudflare solo después de oír "hey Jarvis".
- Nunca subas la contraseña al código.

## Cerebro
Por defecto Jarvis usa **Gemma 4** (el modelo abierto de Google) a través de Workers AI: gratis, sin claves y con llamadas a herramientas. Si falla, usa Llama 3.1 como reserva. El modelo se cambia en `MODEL` de `worker.js`.

### Opcional: Gemini
Con una clave de Gemini (necesita cuenta de Google con la edad verificada) Jarvis usa Gemini en lugar de Gemma:
1. Crea la clave gratis en https://aistudio.google.com/apikey
2. Cloudflare → *Workers & Pages* → `jarvis` → *Settings* → *Variables and Secrets* → *Add* → tipo **Secret**, nombre `GEMINI_API_KEY`, pega la clave.
3. Opcional: variable `GEMINI_MODEL` para cambiar de modelo (por defecto `gemini-2.5-flash`).

Si Gemini falla (clave mala, cupo agotado), Jarvis avisa y sigue con Workers AI. La clave nunca debe ir en el código ni en GitHub.

## Límites
- Con el PC apagado no puede tocar el PC. Para encenderlo hace falta algo siempre encendido en tu red (Wake-on-LAN).
- Workers AI tiene un cupo gratuito diario; si se agota, Jarvis para hasta el día siguiente.
- El modelo (`MODEL` en `worker.js`) es pequeño: a veces se equivoca eligiendo herramientas.

## Desarrollo
- Programa: `jarvis_agent.py` (núcleo) y `jarvis_ui.py` (interfaz, solo tkinter). Para probar sin compilar: `python jarvis_agent.py --console`.
- Servidor: `worker.js` + `wrangler.toml`. La acción "Desplegar Worker" es opcional y solo actúa si creas los secretos `CLOUDFLARE_API_TOKEN`, `CLOUDFLARE_ACCOUNT_ID` y `JARVIS_TOKEN`.
- Agente: `jarvis_agent.py`. Cada herramienta nueva es una función más en `TOOLS` y su descripción en `worker.js`. Atajos: clase `Hotkeys` y `gui_main`.
