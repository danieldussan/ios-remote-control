<p align="center"><img src="assets/icon.svg" alt="iOS Remote Control" width="96"></p>

<h1 align="center">iOS Remote Control</h1>

<p align="center">
  See and control your iPhone from the desktop, or from any browser on your private network, without installing anything on the phone.
</p>

<p align="center">English · <a href="README.md">Español</a></p>

<p align="center"><img src="docs/screenshot.png" alt="iOS Remote Control screenshot showing an iPhone" width="720"></p>

## What it is

A desktop app (Linux, Windows, macOS) that shows an iPhone's screen live and lets you tap, swipe, type and use the hardware buttons. The same panel can be opened from another device (an Android phone, for instance) over [Tailscale](https://tailscale.com), with HTTPS and an access key.

There is no app on the iPhone: video and input come from iOS's own developer services, and the browser decodes the HEVC stream with WebCodecs. The agent is written in Rust and speaks the protocol through [`idevice`](https://github.com/jkcoxson/idevice); this project holds the agent, the viewer, the panel and the packaged app.

## Features

- **Full viewer and control**: video, taps, swipes, keyboard, clipboard, screenshots, zoom, full screen and hardware buttons, under a single top bar (inside the app it includes the **Conexión** button, which opens the connection settings).
- **Light video mode** for slow links: lowers the video bitrate, less sharp and smoother.
- **Two ways to connect**
  - **Automatic**: USB when the cable is plugged in, otherwise Tailscale; switches on its own.
  - **USB**: the iPhone plugged into this computer.
  - **Network / Tailscale (no cable)**: after pairing once over USB, the agent reaches the iPhone through its Tailscale IP. The agent can run on any machine in the tailnet.
- **Developer Mode assistant**: detects when it is off and walks you through it (Settings, restart, unlock, confirm). It started as [ios-dev-mode](https://github.com/danieldussan/ios-dev-mode).
- **One-click remote access**: publishes the panel over HTTPS on your tailnet and shows the address, key and a QR code.
- **Portable**: the agent is a single binary, with the panel inside, that Tauri bundles as a sidecar. Users don't install Python or Node.
- **No root**: the tunnel to the iPhone runs in userspace.
- **Auto-reconnect** when the iPhone drops, and a panel in Spanish, English and Portuguese.

## Requirements

| | |
|---|---|
| iPhone | **iOS 27 or later**. Developer Mode on (the app helps you enable it). |
| Linux | For USB: the `usbmuxd` package. |
| Windows | For USB: iTunes or "Apple Devices" (they provide the `usbmuxd` service). |
| macOS | Nothing extra. |
| Remote access | [Tailscale](https://tailscale.com) on the host and on the viewing device, with HTTPS enabled on your tailnet. |

Network mode doesn't need `usbmuxd`, but it needs a prior USB pairing.

## Install

Download the installer for your system from [Releases](../../releases): `.deb` or `.AppImage` (Linux), `.exe` (Windows), `.dmg` (macOS, Apple Silicon).

> Releases published up to v0.1.2 still ship the previous Python agent. The Rust agent arrives with the next one; until then, build from the repository.

> The apps are not signed: macOS will show the Gatekeeper warning and Windows the SmartScreen one.

**Linux, native install** (recommended outside Debian/Ubuntu, e.g. Arch or Fedora): uses your system's WebKitGTK and puts the launcher, icons and an `ios-remote-control` command in your user directory, no root needed.

```bash
scripts/build-desktop.sh --bundles deb      # build the app (once)
scripts/install-linux.sh                    # install to ~/.local
scripts/install-linux.sh --uninstall        # remove it
```

`--system` (as root) installs to `/usr/local`. Requires `webkit2gtk-4.1` and `gtk3`. The `.AppImage` on Releases is a portable alternative, but it bundles its own WebKit and can fail on rolling distros under Wayland.

Platform status: **only Linux has been tested**. GitHub Actions builds for Windows and macOS, but a green build does not prove the app works there: nobody has tried it on those systems.

## Usage

1. Plug the iPhone in over USB, unlock it and tap **Trust**.
2. Open the app. If Developer Mode is off you'll see the assistant: press **Enable** and follow the steps on the iPhone.
3. When everything is ready the viewer appears. Tap, swipe and type as if the phone were in your hand.

Tip: set the iPhone's **Auto-Lock** to "Never" while you control it; the video stops when the screen turns off.

On a slow connection (mobile data, a distant Tailscale path), turn on **Modo ligero** (light mode) in the viewer's bar. It reconnects the video and applies to everyone watching.

### Connect without a cable (Tailscale)

1. Open **Connection**, choose *Network / Tailscale* and press **Pair over USB** (once, with the iPhone plugged in).
2. Pick your iPhone from the tailnet list (or type its `100.x.y.z` IP) and **Save and connect**.
3. You can now unplug the cable. The iPhone needs Tailscale running and its screen on.

### Control it from another device (Android, another PC…)

1. In **Connection → Remote access** press **Enable remote access**.
2. On the other device, install Tailscale with the same account and open the address the app shows (like `https://<your-host>.<tailnet>.ts.net:8444`).
3. Scan the QR code (signs in automatically) or paste the access key.

### Let your AI control it (MCP)

The agent ships an MCP server so an AI can see and control the iPhone while you watch it in the app. Setup, tools and security notes are in the **[MCP guide](docs/mcp.md)** (Spanish).

## How it works

```mermaid
flowchart LR
    subgraph host["Host machine"]
        T["Tauri app<br/>(window)"] -->|local HTTP| A
        subgraph agent["ios-agent serve (Rust)"]
            A["API + panel<br/>:8765"]
            V["Viewer<br/>:8766"]
        end
        M["ios-agent mcp<br/>(your AI)"] -.->|"touch and keyboard"| V
    end
    V <-->|"USB (usbmuxd)<br/>or RemotePairing / Tailscale"| I["iPhone"]
    R["Other device<br/>(browser)"] -->|"HTTPS :8444 / :8443<br/>tailscale serve"| agent
```

1. **Agent** (`rust/`): checks Developer Mode, installs the DeveloperDiskImage when needed and opens video and input. It retries and reconnects on its own. It exposes a REST + WebSocket status API and serves the panel.
2. **Viewer** (`rust/web/`): its own page that decodes HEVC and sends touch, keyboard and clipboard. Served on its own port, behind a per-session token.
3. **Panel** (`panel/`, SvelteKit): shows status and the assistant, and embeds the viewer in a same-site iframe. It is built into the binary.
4. **Desktop app** (`desktop/`, Tauri 2): starts the agent (sidecar) and opens the panel in a native window.
5. **Network mode**: the agent opens the tunnel with `RemotePairing` over the iPhone's Tailscale IP, using the pairing stored in `~/.pymobiledevice3`.

## Security

- The agent and the viewer listen on `127.0.0.1` only.
- `/api/*` and `/ws` require the `iosrc_auth` cookie (`HttpOnly`, `SameSite=Lax`, `Secure` behind HTTPS). The key is random (≥ 32 chars) and stored in `~/.config/ios-remote-control/access.key` with `600` permissions.
- The viewer additionally requires a per-session token (`?t=`, turned into a cookie) that only an authenticated user receives.
- Remote access uses `tailscale serve` (tailnet only), **never Funnel**: nothing is exposed to the Internet.
- It never uses or touches port 443; it publishes on 8444 (panel) and 8443 (viewer). If another app already owns a port, it refuses to overwrite it.

## Development

Requirements: [Bun](https://bun.sh), stable Rust and, on Linux, the [Tauri prerequisites](https://tauri.app/start/prerequisites/) (`libwebkit2gtk-4.1-dev`…).

```bash
# Panel first: it is built into the agent binary
cd panel && bun install && bun run build

# Agent (API + panel at http://127.0.0.1:8765)
cd rust && cargo run --bin ios-agent -- serve
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test

# Panel with hot reload (proxies to 8765)
cd panel && bun run dev

# Desktop app (needs the sidecar: run scripts/build-desktop.sh first)
cd desktop/src-tauri && cargo run
```

Agent commands: `ios-agent serve [--port N] [--replay FILE]` (`--replay` loops a recording, no iPhone needed), `ios-agent mcp [--full-screenshots]` and `ios-agent devmode [check|activate]`.

### Layout

```
rust/       Rust agent: iPhone protocol, API, viewer (web/), remote access and MCP
panel/      SvelteKit 5 web panel (static; built into the agent)
desktop/    Tauri 2 app (window + sidecar)
agent/      Previous Python agent; no longer packaged, to be removed
assets/     Icon (source SVG and 1024 PNG)
scripts/    Build, install the app and install the MCP
.github/    CI and release
```

### Agent API

| Route | Description |
|---|---|
| `GET /api/status` · `WS /ws` | Current state and live changes |
| `GET /api/logs` | Agent log |
| `POST /api/activate` | Starts the Developer Mode activation |
| `POST /api/restart` | Restarts the viewer |
| `GET/PUT /api/connection` | View and switch automatic / USB / network |
| `POST /api/pair-network` | Pairs over USB to allow network connections |
| `GET /api/tailscale/peers` | iPhones in your tailnet |
| `GET /api/remote` · `POST /api/remote/enable\|disable` · `GET /api/remote/qr` | Remote access |
| `POST /api/auth/login` · `GET /api/auth/check` | Sign in with the key and check it |

### Building installers

```bash
scripts/build-desktop.sh --bundles deb     # panel -> agent -> sidecar -> installer
```

Each installer is built on its own OS. `.github/workflows/release.yml` does it on Linux, Windows and macOS when a `v*` tag is pushed, and also publishes the bare agent for each system with its `SHA256SUMS` list.

## Troubleshooting

| Symptom | What to do |
|---|---|
| `does not offer ... displayservice` | The DeveloperDiskImage is missing. The agent installs it on its own; if it persists, press the restart-connection button in the viewer. It's lost when the iPhone restarts. |
| "Apple USB service missing" | Install `usbmuxd` (Linux) or iTunes / "Apple Devices" (Windows). |
| Video drops every few seconds | iPhone screen is off: set Auto-Lock to "Never". |
| Video stutters or lags | Turn on **Modo ligero** (light mode) in the viewer's bar. |
| "Can't reach the iPhone" (network mode) | Check the iPhone has Tailscale running, its screen on, and the RemotePairing port is right (49152 usually is). |
| `access denied` when enabling remote access | Run once: `sudo tailscale set --operator=$USER`. |
| Black screen on mobile | That browser can't decode HEVC with WebCodecs; try Chrome. |
| A port is already in use | The app won't overwrite others' ports: free it or change `viewer_port` in `~/.config/ios-remote-control/agent.json`. |

## Limitations and next steps

- Requires iOS 27+.
- No audio.
- No screen rotation; landscape is untested.
- The viewer is in Spanish only (the panel is in Spanish, English and Portuguese).
- Windows and macOS untested; unsigned apps; no Intel macOS build.
- Mobile UI can be improved (today it's the desktop UI, adapted).
- Ideas: central VPS server with several machines and users, self-hosted WireGuard instead of Tailscale, installers with auto-update.

## Credits

- [idevice](https://github.com/jkcoxson/idevice) by jkcoxson: the Rust implementation of the iPhone services.
- [pymobiledevice3](https://github.com/doronz88/pymobiledevice3) and [DeveloperDiskImage](https://github.com/doronz88/DeveloperDiskImage) by doronz88: protocol reference, pairing record format and developer images.
- [Tauri](https://tauri.app), [SvelteKit](https://svelte.dev), [axum](https://github.com/tokio-rs/axum) and the [Rust MCP SDK](https://github.com/modelcontextprotocol/rust-sdk).

## License

Proprietary software. All rights reserved: see [LICENSE](LICENSE).
