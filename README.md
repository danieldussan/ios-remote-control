<p align="center"><img src="assets/icon.svg" alt="iOS Remote Control" width="96"></p>

<h1 align="center">iOS Remote Control</h1>

<p align="center">
  Ve y controla tu iPhone desde el escritorio o desde cualquier navegador de tu red privada, sin instalar nada en el teléfono.
</p>

<p align="center"><a href="README.en.md">English</a> · Español</p>

<p align="center"><img src="docs/screenshot.png" alt="Captura de iOS Remote Control mostrando un iPhone" width="720"></p>

## Qué es

Una app de escritorio (Linux, Windows, macOS) que muestra la pantalla de un iPhone en directo y permite tocarla, deslizar, escribir y usar los botones físicos. El mismo panel se puede abrir desde otro dispositivo (por ejemplo un Android) por [Tailscale](https://tailscale.com), con HTTPS y clave de acceso.

No hay aplicación en el iPhone: el vídeo y el control los ofrece el propio iOS a través de los servicios de desarrollador, y el navegador decodifica el HEVC con WebCodecs. Todo el protocolo lo implementa [`pymobiledevice3`](https://github.com/doronz88/pymobiledevice3); este proyecto añade el agente que lo orquesta, el panel y la app empaquetada.

## Características

- **Visor y control completo**: vídeo, toques, deslizamientos, teclado, portapapeles y botones físicos.
- **Dos formas de conectar**
  - **USB**: el iPhone conectado a este equipo.
  - **Red / Tailscale (sin cable)**: tras emparejar una vez por USB, el agente alcanza el iPhone por su IP de Tailscale. El agente puede correr en cualquier equipo de la tailnet.
- **Asistente de modo desarrollador**: detecta si está apagado y guía paso a paso (Ajustes, reinicio, desbloqueo, confirmación). Es un puerto a Python de [ios-dev-mode](https://github.com/danieldussan/ios-dev-mode).
- **Acceso remoto** con un clic: publica el panel por HTTPS en tu tailnet y muestra dirección, clave y QR.
- **Portable**: el agente se compila a un binario único que Tauri empaqueta como sidecar. El usuario no instala Python, Node ni `pymobiledevice3`.
- **Sin root**: usa el túnel en espacio de usuario de `pymobiledevice3`.
- **Reconexión automática** si el iPhone se desconecta, y panel en español, inglés y portugués.

## Requisitos

| | |
|---|---|
| iPhone | **iOS 27 o superior** (el visor `serve-web` de `pymobiledevice3` lo exige). Modo desarrollador activo (la app te ayuda a activarlo). |
| Linux | Para USB: paquete `usbmuxd`. |
| Windows | Para USB: iTunes o "Apple Devices" (aportan el servicio `usbmuxd`). |
| macOS | Nada extra. |
| Acceso remoto | [Tailscale](https://tailscale.com) en el equipo y en el dispositivo desde el que mires, con HTTPS habilitado en tu tailnet. |

El modo de red no necesita `usbmuxd`, pero sí un emparejamiento previo por USB.

## Instalación

Descarga el instalador de tu sistema desde [Releases](../../releases): `.deb` o `.AppImage` (Linux), `.exe` (Windows), `.dmg` (macOS, Apple Silicon).

> Las apps no están firmadas: macOS mostrará el aviso de Gatekeeper y Windows el de SmartScreen.

**Linux, instalación nativa** (recomendada fuera de Debian/Ubuntu, p. ej. Arch o Fedora): usa el WebKitGTK de tu sistema y deja lanzador, iconos y el comando `ios-remote-control` en tu usuario, sin root.

```bash
scripts/build-desktop.sh --bundles deb      # compila la app (una vez)
scripts/install-linux.sh                    # instala en ~/.local
scripts/install-linux.sh --uninstall        # la quita
```

Con `--system` (como root) instala en `/usr/local`. Requiere `webkit2gtk-4.1` y `gtk3`. El `.AppImage` de Releases es una alternativa portable, pero empaqueta su propio WebKit y en distros rodantes con Wayland puede fallar.

Estado de las plataformas: **Linux está probado de punta a punta**. Windows y macOS tienen su pipeline de compilación en GitHub Actions, pero ni ese pipeline se ha ejecutado aún ni la app se ha probado en esos sistemas.

## Uso

1. Conecta el iPhone por USB, desbloquéalo y toca **Confiar**.
2. Abre la app. Si el modo desarrollador está apagado verás el asistente: pulsa **Activar** y sigue los pasos en el iPhone.
3. Cuando todo esté listo aparece el visor. Toca, desliza y escribe como si tuvieras el teléfono en la mano.

Consejo: pon el **Bloqueo automático** del iPhone en "Nunca" mientras lo controlas; con la pantalla apagada el vídeo se detiene.

### Conectar sin cable (Tailscale)

1. En **Conexión**, elige *Red / Tailscale* y pulsa **Emparejar por USB** (una sola vez, con el iPhone enchufado).
2. Elige tu iPhone en la lista de la tailnet (o escribe su IP `100.x.y.z`) y **Guardar y conectar**.
3. Ya puedes desenchufar el cable. Necesitas el iPhone con Tailscale activo y la pantalla encendida.

### Controlarlo desde otro dispositivo (Android, otro PC…)

1. En **Conexión → Acceso remoto** pulsa **Activar acceso remoto**.
2. En el otro dispositivo instala Tailscale con la misma cuenta y abre la dirección que muestra la app (del tipo `https://<tu-equipo>.<tailnet>.ts.net:8444`).
3. Escanea el QR (inicia sesión solo) o pega la clave de acceso.

### Que lo controle tu IA (MCP)

El agente incluye un servidor [MCP](https://modelcontextprotocol.io) por stdio con `screenshot`, `tap`, `swipe`, `type_text`, `press_key`, `press_button`, `list_apps` y `launch_app`. Por ejemplo, en Claude Code:

```bash
claude mcp add iphone -- uv run --directory /ruta/al/repo/agent python -m ios_agent mcp
```

Usa la conexión configurada en la app (USB o red). Si la app está abierta (puerto 8765), toques y teclado van por la sesión de su visor, así que ves en vivo lo que hace la IA; si no, abre una sesión propia. El modo desarrollador y la DeveloperDiskImage deben estar listos (abrir la app una vez tras reiniciar el iPhone lo resuelve).

> La IA ve todo lo que hay en pantalla (mensajes, códigos, datos bancarios) y un texto malicioso podría intentar darle órdenes. No apruebes automáticamente sus acciones. `type_text` sobrescribe el portapapeles del iPhone.

## Cómo funciona

```mermaid
flowchart LR
    subgraph host["Equipo anfitrión"]
        T["App Tauri<br/>(ventana)"] -->|HTTP local| A
        A["Agente Python<br/>FastAPI + panel"] --> S["serve-web<br/>(pymobiledevice3)"]
        A --> P["Proxy con token<br/>:8766"]
        S --- P
    end
    S <-->|"USB (usbmuxd)<br/>o RemotePairing / Tailscale"| I["iPhone"]
    R["Otro dispositivo<br/>(navegador)"] -->|"HTTPS :8444 / :8443<br/>tailscale serve"| A
    R --> P
```

1. **Agente** (`agent/`): comprueba el modo desarrollador, monta la DeveloperDiskImage si hace falta y lanza `serve-web` como subproceso. Reintenta y reconecta solo. Expone una API REST + WebSocket de estado y sirve el panel.
2. **Proxy con token**: el visor de `serve-web` solo acepta Basic Auth y hace `fetch()` a URLs sin credenciales, así que se coloca delante un proxy TCP que autoriza con cookie y copia los bytes tal cual (vídeo, WebSocket y keep-alive incluidos).
3. **Panel** (`panel/`, SvelteKit): muestra el estado y el asistente, e incrusta el visor en un iframe del mismo sitio.
4. **App de escritorio** (`desktop/`, Tauri 2): arranca el agente (sidecar) y abre el panel en una ventana nativa.
5. **Modo red**: el túnel de red lo abre `RemotePairing` de `pymobiledevice3` sobre la IP de Tailscale del iPhone, en un proceso aparte (`ios_agent rp-serve`).

## Seguridad

- El agente y `serve-web` escuchan solo en `127.0.0.1`.
- `/api/*` y `/ws` exigen la cookie `iosrc_auth` (`HttpOnly`, `SameSite=Lax`, `Secure` tras HTTPS). La clave es aleatoria (≥ 32 caracteres) y se guarda en `~/.config/ios-remote-control/access.key` con permisos `600`.
- El visor exige además un token por sesión (`?t=`) que solo recibe quien ya está autenticado.
- El acceso remoto usa `tailscale serve` (solo tailnet), **nunca Funnel**: no se expone a Internet.
- No usa ni toca el puerto 443; publica en 8444 (panel) y 8443 (visor). Si un puerto ya lo usa otra aplicación, se niega a sobrescribirlo.
- Límite conocido: otro proceso de tu propio equipo podría conectarse directamente al puerto local de `serve-web` (no tiene contraseña propia).

## Desarrollo

Requisitos: [uv](https://docs.astral.sh/uv/), [Bun](https://bun.sh), Rust estable y, en Linux, las [dependencias de Tauri](https://tauri.app/start/prerequisites/) (`libwebkit2gtk-4.1-dev`…).

```bash
# Agente (API + panel en http://127.0.0.1:8765)
cd agent && uv sync && uv run python -m ios_agent serve
uv run pytest                       # tests

# Panel con recarga en caliente (proxy a 8765)
cd panel && bun install && bun run dev

# App de escritorio (arranca el agente con `uv run` si no hay sidecar)
cd desktop/src-tauri && cargo run
```

Utilidades del agente: `python -m ios_agent devmode [check|activate]`, `rp-serve` y `pmd3 <args>` (paso directo a la CLI de `pymobiledevice3`).

### Estructura

```
agent/      Agente Python (FastAPI, asistente de modo desarrollador, supervisor, proxy, acceso remoto)
panel/      Panel web SvelteKit 5 (estático; lo sirve el agente)
desktop/    App Tauri 2 (ventana + sidecar)
assets/     Icono (SVG fuente y PNG 1024)
scripts/    build-desktop.sh y rp_serve.py (prueba manual de RemotePairing)
.github/    CI y release
```

### API del agente

| Ruta | Descripción |
|---|---|
| `GET /api/status` · `WS /ws` | Estado actual y cambios en directo |
| `POST /api/activate` | Inicia la activación del modo desarrollador |
| `POST /api/restart` | Reinicia el visor |
| `GET/PUT /api/connection` | Ver y cambiar USB / red |
| `POST /api/pair-network` | Empareja por USB para poder conectar por red |
| `GET /api/tailscale/peers` | iPhone de tu tailnet |
| `GET /api/remote` · `POST /api/remote/enable\|disable` · `GET /api/remote/qr` | Acceso remoto |
| `POST /api/auth/login` | Inicia sesión con la clave |

### Compilar instaladores

```bash
scripts/build-desktop.sh --bundles deb     # agente (PyInstaller) -> sidecar -> instalador
```

PyInstaller no compila para otro sistema, así que cada instalador se genera en su propio sistema. `.github/workflows/release.yml` lo hace en Linux, Windows y macOS al subir una etiqueta `v*`.

## Solución de problemas

| Síntoma | Qué hacer |
|---|---|
| `does not offer ... displayservice` | Falta montar la DeveloperDiskImage. El agente lo hace solo; a mano: `pymobiledevice3 mounter auto-mount`. Se pierde al reiniciar el iPhone. |
| "Falta el servicio USB de Apple" | Instala `usbmuxd` (Linux) o iTunes / "Apple Devices" (Windows). |
| El vídeo se corta cada pocos segundos | Pantalla del iPhone apagada: Bloqueo automático en "Nunca". |
| "No se alcanza el iPhone" (modo red) | Comprueba que el iPhone tiene Tailscale activo, la pantalla encendida y que el puerto es el de RemotePairing (49152 suele serlo). |
| `access denied` al activar el acceso remoto | Ejecuta una vez `sudo tailscale set --operator=$USER`. |
| Pantalla negra en el móvil | Ese navegador no decodifica HEVC con WebCodecs; prueba con Chrome. |
| Un puerto ya está en uso | La app no pisa lo ajeno: libera el puerto o cambia `viewer_port` en `~/.config/ios-remote-control/agent.json`. |

## Limitaciones y próximos pasos

- Requiere iOS 27+ por el visor de `pymobiledevice3`.
- Audio solo en macOS (el decodificador AAC-ELD usa AudioToolbox); en el resto se desactiva.
- Windows y macOS sin probar; apps sin firmar; sin variante Intel de macOS.
- Interfaz móvil mejorable (hoy es la misma del escritorio, adaptada).
- Ideas: servidor central en VPS con varios equipos y usuarios, WireGuard propio en lugar de Tailscale, instaladores con actualización automática.

## Créditos

- [pymobiledevice3](https://github.com/doronz88/pymobiledevice3), de doronz88: protocolo, túnel, vídeo y control táctil.
- [Tauri](https://tauri.app), [SvelteKit](https://svelte.dev), [FastAPI](https://fastapi.tiangolo.com) y [PyInstaller](https://pyinstaller.org).

## Licencia

[MIT](LICENSE)
