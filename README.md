<p align="center"><img src="assets/icon.svg" alt="iOS Remote Control" width="96"></p>

<h1 align="center">iOS Remote Control</h1>

<p align="center">
  Ve y controla tu iPhone desde el escritorio o desde cualquier navegador de tu red privada, sin instalar nada en el teléfono.
</p>

<p align="center"><a href="README.en.md">English</a> · Español</p>

<p align="center"><img src="docs/screenshot.png" alt="Captura de iOS Remote Control mostrando un iPhone" width="720"></p>

## Qué es

Una app de escritorio (Linux, Windows, macOS) que muestra la pantalla de un iPhone en directo y permite tocarla, deslizar, escribir y usar los botones físicos. El mismo panel se puede abrir desde otro dispositivo (por ejemplo un Android) por [Tailscale](https://tailscale.com), con HTTPS y clave de acceso.

No hay aplicación en el iPhone: el vídeo y el control los ofrece el propio iOS a través de los servicios de desarrollador, y el navegador decodifica el HEVC con WebCodecs. El agente está escrito en Rust y habla el protocolo con [`idevice`](https://github.com/jkcoxson/idevice); el proyecto incluye el agente, el visor, el panel y la app empaquetada.

## Características

- **Visor y control completo**: vídeo, toques, deslizamientos, teclado, portapapeles, capturas, zoom, pantalla completa y botones físicos, con una sola barra superior (dentro de la app incluye el botón **Conexión**).
- **Modo ligero** para enlaces lentos: baja el bitrate del vídeo; se ve menos nítido y va más fluido.
- **Dos formas de conectar**
  - **Automático**: USB si hay cable, si no Tailscale; cambia solo al conectar o desconectar.
  - **USB**: el iPhone conectado a este equipo.
  - **Red / Tailscale (sin cable)**: tras emparejar una vez por USB, el agente alcanza el iPhone por su IP de Tailscale. El agente puede correr en cualquier equipo de la tailnet.
- **Asistente de modo desarrollador**: detecta si está apagado y guía paso a paso (Ajustes, reinicio, desbloqueo, confirmación). Nació como [ios-dev-mode](https://github.com/danieldussan/ios-dev-mode).
- **Acceso remoto** con un clic: publica el panel por HTTPS en tu tailnet y muestra dirección, clave y QR.
- **Portable**: el agente es un binario único, con el panel dentro, que Tauri empaqueta como sidecar. El usuario no instala Python ni Node.
- **Sin root**: el túnel hacia el iPhone funciona en espacio de usuario.
- **Reconexión automática** si el iPhone se desconecta, y panel en español, inglés y portugués.

## Requisitos

| | |
|---|---|
| iPhone | **iOS 27 o superior**. Modo desarrollador activo (la app te ayuda a activarlo). |
| Linux | Para USB: paquete `usbmuxd`. |
| Windows | Para USB: iTunes o "Apple Devices" (aportan el servicio `usbmuxd`). |
| macOS | Nada extra. |
| Acceso remoto | [Tailscale](https://tailscale.com) en el equipo y en el dispositivo desde el que mires, con HTTPS habilitado en tu tailnet. |

El modo de red no necesita `usbmuxd`, pero sí un emparejamiento previo por USB.

## Instalación

Descarga el instalador de tu sistema desde [Releases](../../releases): `.deb` o `.AppImage` (Linux), `.exe` (Windows), `.dmg` (macOS, Apple Silicon).

> Las releases publicadas hasta la v0.1.2 todavía traen el agente anterior en Python. El agente en Rust llega con la próxima; mientras tanto, compila desde el repositorio.

> Las apps no están firmadas: macOS mostrará el aviso de Gatekeeper y Windows el de SmartScreen.

**Linux, instalación nativa** (recomendada fuera de Debian/Ubuntu, p. ej. Arch o Fedora): usa el WebKitGTK de tu sistema y deja lanzador, iconos y el comando `ios-remote-control` en tu usuario, sin root.

```bash
scripts/build-desktop.sh --bundles deb      # compila la app (una vez)
scripts/install-linux.sh                    # instala en ~/.local
scripts/install-linux.sh --uninstall        # la quita
```

Con `--system` (como root) instala en `/usr/local`. Requiere `webkit2gtk-4.1` y `gtk3`. El `.AppImage` de Releases es una alternativa portable, pero empaqueta su propio WebKit y en distros rodantes con Wayland puede fallar.

Estado de las plataformas: **solo Linux se ha probado**. GitHub Actions compila para Windows y macOS, pero que la compilación termine bien no demuestra que la app funcione ahí: nadie la ha probado en esos sistemas.

## Uso

1. Conecta el iPhone por USB, desbloquéalo y toca **Confiar**.
2. Abre la app. Si el modo desarrollador está apagado verás el asistente: pulsa **Activar** y sigue los pasos en el iPhone.
3. Cuando todo esté listo aparece el visor. Toca, desliza y escribe como si tuvieras el teléfono en la mano.

Consejo: pon el **Bloqueo automático** del iPhone en "Nunca" mientras lo controlas; con la pantalla apagada el vídeo se detiene.

Si la conexión es lenta (datos móviles, Tailscale lejano), activa **Modo ligero** en la barra del visor. Reconecta el vídeo y vale para todos los que estén mirando.

### Conectar sin cable (Tailscale)

1. Abre **Conexión**, elige *Red / Tailscale* y pulsa **Emparejar por USB** (una sola vez, con el iPhone enchufado).
2. Elige tu iPhone en la lista de la tailnet (o escribe su IP `100.x.y.z`) y **Guardar y conectar**.
3. Ya puedes desenchufar el cable. Necesitas el iPhone con Tailscale activo y la pantalla encendida.

### Controlarlo desde otro dispositivo (Android, otro PC…)

1. En **Conexión → Acceso remoto** pulsa **Activar acceso remoto**.
2. En el otro dispositivo instala Tailscale con la misma cuenta y abre la dirección que muestra la app (del tipo `https://<tu-equipo>.<tailnet>.ts.net:8444`).
3. Escanea el QR (inicia sesión solo) o pega la clave de acceso.

### Que lo controle tu IA (MCP)

El agente incluye un servidor MCP para que una IA vea y controle el iPhone, mientras tú lo miras en la app. Instalación, herramientas y seguridad en la **[guía del MCP](docs/mcp.md)**.

## Cómo funciona

```mermaid
flowchart LR
    subgraph host["Equipo anfitrión"]
        T["App Tauri<br/>(ventana)"] -->|HTTP local| A
        subgraph agent["ios-agent serve (Rust)"]
            A["API + panel<br/>:8765"]
            V["Visor<br/>:8766"]
        end
        M["ios-agent mcp<br/>(tu IA)"] -.->|"toques y teclado"| V
    end
    V <-->|"USB (usbmuxd)<br/>o RemotePairing / Tailscale"| I["iPhone"]
    R["Otro dispositivo<br/>(navegador)"] -->|"HTTPS :8444 / :8443<br/>tailscale serve"| agent
```

1. **Agente** (`rust/`): comprueba el modo desarrollador, instala la DeveloperDiskImage si hace falta y abre el vídeo y el control. Reintenta y reconecta solo. Expone una API REST + WebSocket de estado y sirve el panel.
2. **Visor** (`rust/web/`): página propia que decodifica el HEVC y envía toques, teclado y portapapeles. Se sirve en su puerto y pide un token por sesión.
3. **Panel** (`panel/`, SvelteKit): muestra el estado y el asistente, e incrusta el visor en un iframe del mismo sitio. Va dentro del binario.
4. **App de escritorio** (`desktop/`, Tauri 2): arranca el agente (sidecar) y abre el panel en una ventana nativa.
5. **Modo red**: el agente abre el túnel con `RemotePairing` sobre la IP de Tailscale del iPhone, con el emparejamiento guardado en `~/.pymobiledevice3`.

## Seguridad

- El agente y el visor escuchan solo en `127.0.0.1`.
- `/api/*` y `/ws` exigen la cookie `iosrc_auth` (`HttpOnly`, `SameSite=Lax`, `Secure` tras HTTPS). La clave es aleatoria (≥ 32 caracteres) y se guarda en `~/.config/ios-remote-control/access.key` con permisos `600`.
- El visor exige además un token por sesión (`?t=`, que pasa a una cookie) que solo recibe quien ya está autenticado.
- El acceso remoto usa `tailscale serve` (solo tailnet), **nunca Funnel**: no se expone a Internet.
- No usa ni toca el puerto 443; publica en 8444 (panel) y 8443 (visor). Si un puerto ya lo usa otra aplicación, se niega a sobrescribirlo.

## Desarrollo

Requisitos: [Bun](https://bun.sh), Rust estable y, en Linux, las [dependencias de Tauri](https://tauri.app/start/prerequisites/) (`libwebkit2gtk-4.1-dev`…).

```bash
# Panel primero: va dentro del binario del agente
cd panel && bun install && bun run build

# Agente (API + panel en http://127.0.0.1:8765)
cd rust && cargo run --bin ios-agent -- serve
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test

# Panel con recarga en caliente (proxy a 8765)
cd panel && bun run dev

# App de escritorio (necesita el sidecar: ejecuta antes scripts/build-desktop.sh)
cd desktop/src-tauri && cargo run
```

Comandos del agente: `ios-agent serve [--port N] [--replay ARCHIVO]` (`--replay` repite una grabación, sin iPhone), `ios-agent mcp [--full-screenshots]` e `ios-agent devmode [check|activate]`.

### Estructura

```
rust/       Agente en Rust: protocolo del iPhone, API, visor (web/), acceso remoto y MCP
panel/      Panel web SvelteKit 5 (estático; va dentro del agente)
desktop/    App Tauri 2 (ventana + sidecar)
agent/      Agente anterior en Python; ya no se empaqueta y se eliminará
assets/     Icono (SVG fuente y PNG 1024)
scripts/    Compilar, instalar la app e instalar el MCP
.github/    CI y release
```

### API del agente

| Ruta | Descripción |
|---|---|
| `GET /api/status` · `WS /ws` | Estado actual y cambios en directo |
| `GET /api/logs` | Registro del agente |
| `POST /api/activate` | Inicia la activación del modo desarrollador |
| `POST /api/restart` | Reinicia el visor |
| `GET/PUT /api/connection` | Ver y cambiar automático / USB / red |
| `POST /api/pair-network` | Empareja por USB para poder conectar por red |
| `GET /api/tailscale/peers` | iPhone de tu tailnet |
| `GET /api/remote` · `POST /api/remote/enable\|disable` · `GET /api/remote/qr` | Acceso remoto |
| `POST /api/auth/login` · `GET /api/auth/check` | Iniciar sesión con la clave y comprobarla |

### Compilar instaladores

```bash
scripts/build-desktop.sh --bundles deb     # panel -> agente -> sidecar -> instalador
```

Cada instalador se genera en su propio sistema. `.github/workflows/release.yml` lo hace en Linux, Windows y macOS al subir una etiqueta `v*`, y publica además el agente suelto de cada sistema con su lista `SHA256SUMS`.

## Solución de problemas

| Síntoma | Qué hacer |
|---|---|
| `does not offer ... displayservice` | Falta la DeveloperDiskImage. El agente la instala solo; si persiste, pulsa **Reiniciar la conexión** en el visor. Se pierde al reiniciar el iPhone. |
| "Falta el servicio USB de Apple" | Instala `usbmuxd` (Linux) o iTunes / "Apple Devices" (Windows). |
| El vídeo se corta cada pocos segundos | Pantalla del iPhone apagada: Bloqueo automático en "Nunca". |
| El vídeo va a saltos o con retraso | Activa **Modo ligero** en la barra del visor. |
| "No se alcanza el iPhone" (modo red) | Comprueba que el iPhone tiene Tailscale activo, la pantalla encendida y que el puerto es el de RemotePairing (49152 suele serlo). |
| `access denied` al activar el acceso remoto | Ejecuta una vez `sudo tailscale set --operator=$USER`. |
| Pantalla negra en el móvil | Ese navegador no decodifica HEVC con WebCodecs; prueba con Chrome. |
| Un puerto ya está en uso | La app no pisa lo ajeno: libera el puerto o cambia `viewer_port` en `~/.config/ios-remote-control/agent.json`. |

## Limitaciones y próximos pasos

- Requiere iOS 27+.
- Sin audio.
- Sin girar la pantalla; la orientación horizontal no está probada.
- El visor está solo en español (el panel, en español, inglés y portugués).
- Windows y macOS sin probar; apps sin firmar; sin variante Intel de macOS.
- Interfaz móvil mejorable (hoy es la misma del escritorio, adaptada).
- Ideas: servidor central en VPS con varios equipos y usuarios, WireGuard propio en lugar de Tailscale, instaladores con actualización automática.

## Créditos

- [idevice](https://github.com/jkcoxson/idevice), de jkcoxson: la implementación en Rust de los servicios del iPhone.
- [pymobiledevice3](https://github.com/doronz88/pymobiledevice3) y [DeveloperDiskImage](https://github.com/doronz88/DeveloperDiskImage), de doronz88: la referencia del protocolo, el formato del emparejamiento y las imágenes de desarrollador.
- [Tauri](https://tauri.app), [SvelteKit](https://svelte.dev), [axum](https://github.com/tokio-rs/axum) y el [SDK de MCP para Rust](https://github.com/modelcontextprotocol/rust-sdk).

## Licencia

Software propietario. Todos los derechos reservados: ver [LICENSE](LICENSE).
