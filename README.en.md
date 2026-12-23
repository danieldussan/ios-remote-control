<p align="center"><img src="assets/icon.svg" alt="iOS Remote Control" width="96"></p>

<h1 align="center">iOS Remote Control</h1>

<p align="center">
  See and control your iPhone from the desktop, or from any browser on your private network, without installing anything on the phone.
</p>

<p align="center">English · <a href="README.md">Español</a></p>

<p align="center"><img src="docs/screenshot.png" alt="iOS Remote Control screenshot showing an iPhone" width="720"></p>

## What it is

A desktop app (Linux, Windows, macOS) that shows an iPhone's screen live and lets you tap, swipe, type and use the hardware buttons. The same panel can be opened from another device (an Android phone, for instance) over [Tailscale](https://tailscale.com), with HTTPS and an access key.

There is no app on the iPhone: video and input come from iOS's own developer services, and the browser decodes the HEVC stream with WebCodecs. The protocol is implemented by [`pymobiledevice3`](https://github.com/doronz88/pymobiledevice3); this project adds the agent that orchestrates it, the panel and the packaged app.

## Features

- **Full viewer and control**: video, taps, swipes, keyboard, clipboard and hardware buttons.
- **Two ways to connect**
  - **USB**: the iPhone plugged into this computer.
  - **Network / Tailscale (no cable)**: after pairing once over USB, the agent reaches the iPhone through its Tailscale IP. The agent can run on any machine in the tailnet.
- **Developer Mode assistant**: detects when it is off and walks you through it (Settings, restart, unlock, confirm). A Python port of [ios-dev-mode](https://github.com/danieldussan/ios-dev-mode).
- **One-click remote access**: publishes the panel over HTTPS on your tailnet and shows the address, key and a QR code.
- **Portable**: the agent is compiled to a single binary that Tauri bundles as a sidecar. Users don't install Python, Node or `pymobiledevice3`.
- **No root**: uses `pymobiledevice3`'s userspace tunnel.
- **Auto-reconnect** when the iPhone drops, and a panel in Spanish, English and Portuguese.

## Requirements

| | |
|---|---|
| iPhone | **iOS 27 or later** (required by `pymobiledevice3`'s `serve-web` viewer). Developer Mode on (the app helps you enable it). |
| Linux | For USB: the `usbmuxd` package. |
| Windows | For USB: iTunes or "Apple Devices" (they provide the `usbmuxd` service). |
| macOS | Nothing extra. |
| Remote access | [Tailscale](https://tailscale.com) on the host and on the viewing device, with HTTPS enabled on your tailnet. |

Network mode doesn't need `usbmuxd`, but it needs a prior USB pairing.

## Install

Download the installer for your system from [Releases](../../releases): `.deb` or `.AppImage` (Linux), `.exe` (Windows), `.dmg` (macOS, Apple Silicon).

> The apps are not signed: macOS will show the Gatekeeper warning and Windows the SmartScreen one.

**Linux, native install** (recommended outside Debian/Ubuntu, e.g. Arch or Fedora): uses your system's WebKitGTK and puts the launcher, icons and an `ios-remote-control` command in your user directory, no root needed.

```bash
scripts/build-desktop.sh --bundles deb      # build the app (once)
scripts/install-linux.sh                    # install to ~/.local
scripts/install-linux.sh --uninstall        # remove it
```

`--system` (as root) installs to `/usr/local`. Requires `webkit2gtk-4.1` and `gtk3`. The `.AppImage` on Releases is a portable alternative, but it bundles its own WebKit and can fail on rolling distros under Wayland.

Platform status: **Linux is tested end to end**. Windows and macOS have a build pipeline on GitHub Actions, but neither that pipeline has run yet nor has the app been tested on those systems.

## Usage

1. Plug the iPhone in over USB, unlock it and tap **Trust**.
2. Open the app. If Developer Mode is off you'll see the assistant: press **Enable** and follow the steps on the iPhone.
3. When everything is ready the viewer appears. Tap, swipe and type as if the phone were in your hand.

Tip: set the iPhone's **Auto-Lock** to "Never" while you control it; the video stops when the screen turns off.

### Connect without a cable (Tailscale)

1. In **Connection**, choose *Network / Tailscale* and press **Pair over USB** (once, with the iPhone plugged in).
2. Pick your iPhone from the tailnet list (or type its `100.x.y.z` IP) and **Save and connect**.
3. You can now unplug the cable. The iPhone needs Tailscale running and its screen on.

### Control it from another device (Android, another PC…)

1. In **Connection → Remote access** press **Enable remote access**.
2. On the other device, install Tailscale with the same account and open the address the app shows (like `https://<your-host>.<tailnet>.ts.net:8444`).
3. Scan the QR code (signs in automatically) or paste the access key.

### Let your AI control it (MCP)

The agent ships a stdio [MCP](https://modelcontextprotocol.io) server with `screenshot`, `tap`, `swipe`, `type_text`, `press_key`, `press_button`, `list_apps` and `launch_app`. For example, in Claude Code:

```bash
claude mcp add iphone -- uv run --directory /path/to/repo/agent python -m ios_agent mcp
```

It uses the connection configured in the app (USB or network). While the app is open (port 8765), touches and keys go through its viewer session, so you watch the AI live; otherwise it opens its own session. Developer mode and the DeveloperDiskImage must be ready (opening the app once after rebooting the iPhone takes care of it).

> The AI sees everything on screen (messages, codes, banking data) and malicious on-screen text could try to give it orders. Do not auto-approve its actions. `type_text` overwrites the iPhone clipboard.

## How it works

```mermaid
flowchart LR
    subgraph host["Host machine"]
        T["Tauri app<br/>(window)"] -->|local HTTP| A
        A["Python agent<br/>FastAPI + panel"] --> S["serve-web<br/>(pymobiledevice3)"]
        A --> P["Token proxy<br/>:8766"]
        S --- P
    end
    S <-->|"USB (usbmuxd)<br/>or RemotePairing / Tailscale"| I["iPhone"]
    R["Other device<br/>(browser)"] -->|"HTTPS :8444 / :8443<br/>tailscale serve"| A
    R --> P
```

1. **Agent** (`agent/`): checks Developer Mode, mounts the DeveloperDiskImage when needed and runs `serve-web` as a subprocess. It retries and reconnects on its own. It exposes a REST + WebSocket status API and serves the panel.
2. **Token proxy**: `serve-web`'s viewer only accepts Basic Auth and calls `fetch()` on credential-less URLs, so a TCP proxy sits in front: it authorizes with a cookie and then copies bytes untouched (video, WebSocket and keep-alive included).
3. **Panel** (`panel/`, SvelteKit): shows status and the assistant, and embeds the viewer in a same-site iframe.
4. **Desktop app** (`desktop/`, Tauri 2): starts the agent (sidecar) and opens the panel in a native window.
5. **Network mode**: the network tunnel is opened by `pymobiledevice3`'s `RemotePairing` over the iPhone's Tailscale IP, in a separate process (`ios_agent rp-serve`).

## Security

- The agent and `serve-web` listen on `127.0.0.1` only.
- `/api/*` and `/ws` require the `iosrc_auth` cookie (`HttpOnly`, `SameSite=Lax`, `Secure` behind HTTPS). The key is random (≥ 32 chars) and stored in `~/.config/ios-remote-control/access.key` with `600` permissions.
- The viewer additionally requires a per-session token (`?t=`) that only an authenticated user receives.
- Remote access uses `tailscale serve` (tailnet only), **never Funnel**: nothing is exposed to the Internet.
- It never uses or touches port 443; it publishes on 8444 (panel) and 8443 (viewer). If another app already owns a port, it refuses to overwrite it.
- Known limitation: another process on your own machine could connect straight to `serve-web`'s local port (it has no password of its own).

## Development

Requirements: [uv](https://docs.astral.sh/uv/), [Bun](https://bun.sh), stable Rust and, on Linux, the [Tauri prerequisites](https://tauri.app/start/prerequisites/) (`libwebkit2gtk-4.1-dev`…).

```bash
# Agent (API + panel at http://127.0.0.1:8765)
cd agent && uv sync && uv run python -m ios_agent serve
uv run pytest                       # tests

# Panel with hot reload (proxies to 8765)
cd panel && bun install && bun run dev

# Desktop app (starts the agent with `uv run` when there's no sidecar)
cd desktop/src-tauri && cargo run
```

Agent utilities: `python -m ios_agent devmode [check|activate]`, `rp-serve` and `pmd3 <args>` (direct passthrough to `pymobiledevice3`'s CLI).

### Layout

```
agent/      Python agent (FastAPI, Developer Mode assistant, supervisor, proxy, remote access)
panel/      SvelteKit 5 web panel (static; served by the agent)
desktop/    Tauri 2 app (window + sidecar)
assets/     Icon (source SVG and 1024 PNG)
scripts/    build-desktop.sh and rp_serve.py (manual RemotePairing test)
.github/    CI and release
```

### Agent API

| Route | Description |
|---|---|
| `GET /api/status` · `WS /ws` | Current state and live changes |
| `POST /api/activate` | Starts the Developer Mode activation |
| `POST /api/restart` | Restarts the viewer |
| `GET/PUT /api/connection` | View and switch USB / network |
| `POST /api/pair-network` | Pairs over USB to allow network connections |
| `GET /api/tailscale/peers` | iPhones in your tailnet |
| `GET /api/remote` · `POST /api/remote/enable\|disable` · `GET /api/remote/qr` | Remote access |
| `POST /api/auth/login` | Sign in with the key |

### Building installers

```bash
scripts/build-desktop.sh --bundles deb     # agent (PyInstaller) -> sidecar -> installer
```

PyInstaller can't cross-compile, so each installer is built on its own OS. `.github/workflows/release.yml` does it on Linux, Windows and macOS when a `v*` tag is pushed.

## Troubleshooting

| Symptom | What to do |
|---|---|
| `does not offer ... displayservice` | The DeveloperDiskImage isn't mounted. The agent does it automatically; by hand: `pymobiledevice3 mounter auto-mount`. It's lost when the iPhone restarts. |
| "Apple USB service missing" | Install `usbmuxd` (Linux) or iTunes / "Apple Devices" (Windows). |
| Video drops every few seconds | iPhone screen is off: set Auto-Lock to "Never". |
| "Can't reach the iPhone" (network mode) | Check the iPhone has Tailscale running, its screen on, and the RemotePairing port is right (49152 usually is). |
| `access denied` when enabling remote access | Run once: `sudo tailscale set --operator=$USER`. |
| Black screen on mobile | That browser can't decode HEVC with WebCodecs; try Chrome. |
| A port is already in use | The app won't overwrite others' ports: free it or change `viewer_port` in `~/.config/ios-remote-control/agent.json`. |

## Limitations and next steps

- Requires iOS 27+ because of `pymobiledevice3`'s viewer.
- Audio on macOS only (the AAC-ELD decoder uses AudioToolbox); it's disabled elsewhere.
- Windows and macOS untested; unsigned apps; no Intel macOS build.
- Mobile UI can be improved (today it's the desktop UI, adapted).
- Ideas: central VPS server with several machines and users, self-hosted WireGuard instead of Tailscale, installers with auto-update.

## Credits

- [pymobiledevice3](https://github.com/doronz88/pymobiledevice3) by doronz88: protocol, tunnel, video and touch input.
- [Tauri](https://tauri.app), [SvelteKit](https://svelte.dev), [FastAPI](https://fastapi.tiangolo.com) and [PyInstaller](https://pyinstaller.org).

## License

[MIT](LICENSE)
