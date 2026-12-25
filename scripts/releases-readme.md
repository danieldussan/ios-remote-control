# Ares Connect

Descargas de Ares Connect · Ares Connect downloads. [Español](#español) · [English](#english)

## Español

### Qué es

Una app de escritorio que muestra la pantalla de un iPhone en directo y permite tocarla, deslizar, escribir y usar los botones físicos. Puedes registrar hasta 10 iPhone y cambiar de uno a otro; solo se transmite el video del que estás viendo. Incluye un servidor MCP para que tu IA lo controle mientras la miras, y acceso remoto desde otro dispositivo de tu red privada.

**Necesita una suscripción activa de Ares** ([aresbot.app](https://aresbot.app)).

Probado por una persona: **solo Linux**. Las versiones de Windows y macOS se compilan pero nadie las ha probado.

### Requisitos

| | |
|---|---|
| Cuenta | Suscripción activa de Ares. |
| iPhone | **iOS 27 o superior** con el modo desarrollador activo (la app te ayuda a activarlo). |
| Linux | x86_64, `webkit2gtk-4.1` y `gtk3`. Para USB: `usbmuxd`. |
| Windows | x86_64. Para USB: iTunes o "Apple Devices". |
| macOS | Apple Silicon (M1 o posterior). |
| Acceso remoto | [Tailscale](https://tailscale.com) en ambos dispositivos, con HTTPS habilitado en tu tailnet. |

### Instalación

**Linux** (recomendada; usa el WebKitGTK de tu sistema, sin root, en `~/.local`):

```bash
curl -fsSL https://github.com/danieldussan/ares-connect-releases/releases/latest/download/install-linux.sh | bash
```

También hay `.deb` y `.AppImage` en la [página de descargas](https://github.com/danieldussan/ares-connect-releases/releases/latest). El `.AppImage` trae su propio WebKit y puede fallar en distros rodantes con Wayland.

El script de Linux ofrece instalar lo que falte (WebKitGTK y `usbmuxd`) y pide `sudo` solo para eso.

**Windows** (PowerShell). Ofrece instalar "Apple Devices", necesario para USB:

```powershell
irm https://github.com/danieldussan/ares-connect-releases/releases/latest/download/install-windows.ps1 | iex
```

**macOS** (Apple Silicon):

```bash
curl -fsSL https://github.com/danieldussan/ares-connect-releases/releases/latest/download/install-macos.sh | bash
```

La app no está firmada por Apple ni por Microsoft. En macOS, el script instala la app sin el bloqueo de seguridad del sistema; en Windows, el `.exe` descargado a mano hace saltar SmartScreen. También puedes bajar el `.dmg` o el `.exe` de la [página de descargas](https://github.com/danieldussan/ares-connect-releases/releases/latest); con el `.dmg`, ejecuta una vez `xattr -dr com.apple.quarantine "/Applications/Ares Connect.app"`.

Cada release incluye `SHA256SUMS` para comprobar las descargas.

### Actualización

La app avisa cuando hay una versión nueva.

| Instalación | Cómo actualizar |
|---|---|
| Windows, macOS y AppImage | Botón **Actualizar** del aviso: descarga, instala y reinicia. |
| `install-linux.sh` | `curl -fsSL https://github.com/danieldussan/ares-connect-releases/releases/latest/download/install-linux.sh \| bash -s update` |
| `.deb` | Descarga el nuevo e instálalo. |

Para desinstalar la instalación de `install-linux.sh`, usa el mismo comando con `uninstall`.

### Iniciar sesión

Abre la app y pulsa **Iniciar sesión**: se abre el navegador, entras con tu cuenta de Ares y vuelves a la app. Se hace desde el propio computador, no por acceso remoto. Sin interfaz: `ares-connect-agent login` (`account` muestra el estado y `logout` cierra la sesión).

#### Sin conexión

Si el computador se queda sin conexión con el servicio, Ares Connect sigue funcionando hasta **72 horas** desde la última comprobación. Después necesita conectarse de nuevo.

### Primer uso

1. Conecta el iPhone por USB, desbloquéalo y toca **Confiar**.
2. Si el modo desarrollador está apagado, pulsa **Activar** y sigue los pasos.
3. Toca, desliza y escribe en el visor. Pon el **Bloqueo automático** del iPhone en "Nunca" mientras lo controlas; con el desbloqueo automático es opcional.

Sin cable: en **Ajustes → Este iPhone** elige *Red*, pulsa **Emparejar por USB** (una vez), elige tu iPhone y guarda.

**Varios iPhone:** pulsa **Agregar iPhone** y sigue los pasos: cable, confianza, modo desarrollador, emparejar (opcional) y nombre. Cada iPhone tiene su propia conexión. **Flota** los muestra todos.

### Desbloqueo automático

Con el PIN de un iPhone guardado, la app lo desbloquea cuando haga falta. Viene desactivado y se activa por iPhone en **Ajustes → Este iPhone** (o en **Secretos**), solo en el computador donde está la app. **Quien controle tu IA podrá entrar al iPhone.** El PIN se guarda en el almacén de contraseñas del sistema y se borra al desactivarlo o al quitar el iPhone.

- Solo códigos de 4 o 6 dígitos.
- Un solo intento por cada bloqueo: si falla, desbloquéalo a mano o cambia el PIN.
- Tras reiniciar el iPhone, el primer desbloqueo es a mano.
- No se ha probado en iPhone con botón de inicio.

### Qué se guarda

La última imagen de cada iPhone y el registro de actividad (qué pasó, nunca lo que se escribió) quedan en memoria y se pierden al cerrar la app. Para conservar el registro en el computador, activa **Ajustes → Aplicación → Guardar el registro en este equipo**.

### Acceso remoto

En **Ajustes → Acceso remoto** activa **Entrar desde tu teléfono**. En el otro dispositivo, con Tailscale y la misma cuenta, abre la dirección que muestra la app y escanea el QR o pega la clave de acceso. Usa `tailscale serve` (solo tu tailnet, nunca Funnel).

### Problemas frecuentes

| Síntoma | Qué hacer |
|---|---|
| "Falta el servicio USB de Apple" | Instala `usbmuxd` (Linux) o iTunes / "Apple Devices" (Windows). |
| `does not offer ... displayservice` | Pulsa **Reiniciar la conexión** en el visor. |
| El vídeo se corta cada pocos segundos | La pantalla del iPhone se apaga: Bloqueo automático en "Nunca". |
| El vídeo va a saltos | Activa **Modo ligero**. |
| No se alcanza el iPhone (modo red) | Tailscale activo en el iPhone y pantalla encendida. |
| `access denied` al activar el acceso remoto | Ejecuta una vez `sudo tailscale set --operator=$USER`. |
| Un puerto ya está en uso | Cambia `viewer_port` en `~/.config/ares-connect/agent.json`. |

### Que tu IA lo controle (MCP)

Registra el servidor MCP en Claude Code como `iphone` (usa el agente de la app; si no hay app, lo descarga). Con `bash -s uninstall` se quita. La IA ve todo lo que hay en la pantalla: no apruebes acciones automáticamente si hay chats o bancos abiertos.

```bash
curl -fsSL https://github.com/danieldussan/ares-connect-releases/releases/latest/download/install-mcp.sh | bash
```

#### Con otros asistentes

En la app, **Ajustes → Conectar tu IA** muestra estas instrucciones con la ruta de tu instalación. `AGENTE` es la ruta completa de `ares-connect-agent` (en Linux, `~/.local/lib/ares-connect/ares-connect-agent`).

| | Comando |
|---|---|
| Claude Code | `claude mcp add --scope user iphone -- AGENTE mcp` |
| Codex | `codex mcp add iphone -- AGENTE mcp` |
| Gemini CLI | `gemini mcp add -s user iphone AGENTE mcp` |
| VS Code | `code --add-mcp '{"name":"iphone","type":"stdio","command":"AGENTE","args":["mcp"]}'` |

Claude Desktop (`claude_desktop_config.json`), Cursor (`~/.cursor/mcp.json`) y otros clientes:

```json
{ "mcpServers": { "iphone": { "command": "AGENTE", "args": ["mcp"] } } }
```

Reinicia el asistente después de registrarlo.

## English

### What it is

A desktop app that shows an iPhone's screen live and lets you tap, swipe, type and use the hardware buttons. You can register up to 10 iPhones and switch between them; video is streamed only for the one you are viewing. It ships an MCP server so your AI can control the phone while you watch, and remote access from another device on your private network.

**It needs an active Ares subscription** ([aresbot.app](https://aresbot.app)).

Tested by a person: **Linux only**. The Windows and macOS versions are built but nobody has tried them.

### Requirements

| | |
|---|---|
| Account | Active Ares subscription. |
| iPhone | **iOS 27 or later** with Developer Mode on (the app helps you enable it). |
| Linux | x86_64, `webkit2gtk-4.1` and `gtk3`. For USB: `usbmuxd`. |
| Windows | x86_64. For USB: iTunes or "Apple Devices". |
| macOS | Apple Silicon (M1 or later). |
| Remote access | [Tailscale](https://tailscale.com) on both devices, with HTTPS enabled on your tailnet. |

### Install

**Linux** (recommended; uses your system's WebKitGTK, no root, installs to `~/.local`):

```bash
curl -fsSL https://github.com/danieldussan/ares-connect-releases/releases/latest/download/install-linux.sh | bash
```

A `.deb` and an `.AppImage` are on the [download page](https://github.com/danieldussan/ares-connect-releases/releases/latest). The `.AppImage` bundles its own WebKit and can fail on rolling distros under Wayland.

The Linux script offers to install what is missing (WebKitGTK and `usbmuxd`) and asks for `sudo` only for that.

**Windows** (PowerShell). It offers to install "Apple Devices", needed for USB:

```powershell
irm https://github.com/danieldussan/ares-connect-releases/releases/latest/download/install-windows.ps1 | iex
```

**macOS** (Apple Silicon):

```bash
curl -fsSL https://github.com/danieldussan/ares-connect-releases/releases/latest/download/install-macos.sh | bash
```

The app is signed neither by Apple nor by Microsoft. On macOS the script installs it without the system's security block; on Windows a hand-downloaded `.exe` triggers SmartScreen. You can also get the `.dmg` or `.exe` from the [download page](https://github.com/danieldussan/ares-connect-releases/releases/latest); with the `.dmg`, run once `xattr -dr com.apple.quarantine "/Applications/Ares Connect.app"`.

Every release has a `SHA256SUMS` file to check your downloads.

### Update

The app tells you when there is a new version.

| Installed with | How to update |
|---|---|
| Windows, macOS and AppImage | The **Update** button: downloads, installs and restarts. |
| `install-linux.sh` | `curl -fsSL https://github.com/danieldussan/ares-connect-releases/releases/latest/download/install-linux.sh \| bash -s update` |
| `.deb` | Download the new one and install it. |

To uninstall an `install-linux.sh` install, run the same command with `uninstall`.

### Sign in

Open the app and press **Sign in**: your browser opens, you sign in with your Ares account and go back to the app. This is done on the computer itself, not through remote access. Without the window: `ares-connect-agent login` (`account` shows the state, `logout` signs out).

#### Offline

If the computer cannot reach the service, Ares Connect keeps working for **72 hours** from the last check. After that it needs to connect again.

### First use

1. Plug the iPhone in over USB, unlock it and tap **Trust**.
2. If Developer Mode is off, press **Enable** and follow the steps.
3. Tap, swipe and type in the viewer. Set the iPhone's **Auto-Lock** to "Never" while you control it; with automatic unlock this is optional.

Without a cable: in **Settings → This iPhone** choose *Network*, press **Pair over USB** (once), pick your iPhone and save.

**Several iPhones:** press **Add iPhone** and follow the steps: cable, trust, Developer Mode, pairing (optional) and name. Each iPhone has its own connection. **Fleet** shows them all.

### Automatic unlock

With an iPhone's passcode saved, the app unlocks it when needed. It is off by default and turned on per iPhone in **Settings → This iPhone** (or in **Secrets**), only on the computer that runs the app. **Whoever controls your AI can get into the iPhone.** The PIN is kept in the system's password store and is deleted when you turn this off or remove the iPhone.

- 4 or 6 digit passcodes only.
- One attempt per lock: if it fails, unlock it by hand or change the PIN.
- After the iPhone restarts, the first unlock is by hand.
- Not tested on iPhones with a home button.

### What is kept

The last picture of each iPhone and the activity log (what happened, never what was typed) stay in memory and are gone when the app closes. To keep the log on the computer, turn on **Settings → Application → Keep the log on this computer**.

### Remote access

In **Settings → Remote access** turn on **Sign in from your phone**. On the other device, with Tailscale on the same account, open the address the app shows and scan the QR code or paste the access key. It uses `tailscale serve` (your tailnet only, never Funnel).

### Troubleshooting

| Symptom | What to do |
|---|---|
| "Apple USB service missing" | Install `usbmuxd` (Linux) or iTunes / "Apple Devices" (Windows). |
| `does not offer ... displayservice` | Press the restart-connection button in the viewer. |
| Video drops every few seconds | The iPhone's screen turns off: set Auto-Lock to "Never". |
| Video stutters | Turn on **Modo ligero** (light mode). |
| Can't reach the iPhone (network mode) | Tailscale running on the iPhone, screen on. |
| `access denied` when enabling remote access | Run once: `sudo tailscale set --operator=$USER`. |
| A port is already in use | Change `viewer_port` in `~/.config/ares-connect/agent.json`. |

### Let your AI control it (MCP)

Registers the MCP server in Claude Code as `iphone` (it uses the app's agent; without the app it downloads it). `bash -s uninstall` removes it. The AI sees everything on the screen: do not auto-approve actions while chats or banking apps are open.

```bash
curl -fsSL https://github.com/danieldussan/ares-connect-releases/releases/latest/download/install-mcp.sh | bash
```

#### Other assistants

In the app, **Settings → Connect your AI** shows these steps with your install path. `AGENT` is the full path of `ares-connect-agent` (on Linux, `~/.local/lib/ares-connect/ares-connect-agent`).

| | Command |
|---|---|
| Claude Code | `claude mcp add --scope user iphone -- AGENT mcp` |
| Codex | `codex mcp add iphone -- AGENT mcp` |
| Gemini CLI | `gemini mcp add -s user iphone AGENT mcp` |
| VS Code | `code --add-mcp '{"name":"iphone","type":"stdio","command":"AGENT","args":["mcp"]}'` |

Claude Desktop (`claude_desktop_config.json`), Cursor (`~/.cursor/mcp.json`) and other clients:

```json
{ "mcpServers": { "iphone": { "command": "AGENT", "args": ["mcp"] } } }
```

Restart the assistant after registering it.

## Licencia · License

Software propietario, todos los derechos reservados · Proprietary software, all rights reserved. Third-party licences: `THIRD-PARTY-NOTICES.txt`.
