<p align="center"><img src="assets/icon.svg" alt="Ares Connect" width="96"></p>

<h1 align="center">Ares Connect</h1>

<p align="center">See and control your iPhone from your computer, without installing anything on the phone.</p>

<p align="center">English · <a href="README.md">Español</a></p>

<p align="center"><img src="docs/screenshot.png" alt="Ares Connect showing an iPhone's screen" width="720"></p>

## What it is

A desktop app that shows an iPhone's screen live and lets you tap, swipe, type and use the hardware buttons. You can register up to 10 iPhones and switch between them; video is streamed only for the one you are viewing. It ships an [MCP server](docs/mcp.md) (guide in Spanish) so your AI can control the phone while you watch, and remote access from another device on your private network. With the app open, the MCP's screenshots are light and work on slow networks; without it, or with `--full-screenshots`, they are the iPhone's originals, several MB each. **Calidad del video** (video quality) adjusts by itself on slow networks (**Automática**); choosing Normal or Ligera (light) for an iPhone turns that off.

**It needs an active Ares subscription** ([aresbot.app](https://aresbot.app)).

Tested by a person: **Linux only**. The Windows and macOS versions are built but nobody has tried them.

## Requirements

| | |
|---|---|
| Account | Active Ares subscription. |
| iPhone | **iOS 27 or later** with Developer Mode on (the app helps you enable it). |
| Linux | x86_64, `webkit2gtk-4.1` and `gtk3`. For USB: `usbmuxd`. |
| Windows | x86_64. For USB: iTunes or "Apple Devices". |
| Remote access | [Tailscale](https://tailscale.com) on both devices, with HTTPS enabled on your tailnet. |

## Install

**Linux** (recommended; uses your system's WebKitGTK, no root, installs to `~/.local`):

```bash
curl -fsSL https://github.com/danieldussan/ares-connect-releases/releases/latest/download/install-linux.sh | bash
```

A `.deb` and an `.AppImage` are on the [download page](https://github.com/danieldussan/ares-connect-releases/releases/latest). The `.AppImage` bundles its own WebKit and can fail on rolling distros under Wayland.

**Windows:** download `ares-connect-windows-x86_64.exe` from the [download page](https://github.com/danieldussan/ares-connect-releases/releases/latest). It is not signed: SmartScreen will warn you.

Every release has a `SHA256SUMS` file to check your downloads.

## Update

The app tells you when there is a new version.

| Installed with | How to update |
|---|---|
| Windows and AppImage | The **Update** button: downloads, installs and restarts. |
| `install-linux.sh` | `curl -fsSL https://github.com/danieldussan/ares-connect-releases/releases/latest/download/install-linux.sh \| bash -s update` |
| `.deb` | Download the new one and install it. |

To uninstall an `install-linux.sh` install, run the same command with `uninstall`.

## Sign in

Open the app and press **Sign in**: your browser opens, you sign in with your Ares account and go back to the app. This is done on the computer itself, not through remote access. Without the window: `ares-connect-agent login` (`account` shows the state, `logout` signs out).

### Offline

If the computer cannot reach the service, Ares Connect keeps working for **72 hours** from the last check. After that it needs to connect again.

## First use

1. Plug the iPhone in over USB, unlock it and tap **Trust**.
2. If Developer Mode is off, press **Enable** and follow the steps.
3. Tap, swipe and type in the viewer. Set the iPhone's **Auto-Lock** to "Never" while you control it; with automatic unlock this is optional.

Without a cable: in **Settings → This iPhone** choose *Network*, press **Pair over USB** (once), pick your iPhone and save.

**Several iPhones:** press **Add iPhone** and follow the steps: cable, trust, Developer Mode, pairing (optional) and name. Each iPhone has its own connection. **Fleet** shows them all.

**Statistics:** latency, drops and data sent by each iPhone, with a diagnosis you can copy.

## Automatic unlock

With an iPhone's passcode saved, the app unlocks it when needed. It is off by default and turned on per iPhone in **Settings → This iPhone** (or in **Secrets**), only on the computer that runs the app. **Whoever controls your AI can get into the iPhone.** The PIN is kept in the system's password store and is deleted when you turn this off or remove the iPhone.

- 4 or 6 digit passcodes only.
- One attempt per lock: if it fails, unlock it by hand or change the PIN.
- After the iPhone restarts, the first unlock is by hand.
- Optional and off: let the AI [confirm with the PIN inside apps](docs/mcp.md#confirmar-con-el-pin-dentro-de-las-apps) (in Spanish). The dialog is not checked to be from iOS: an app that imitates it would receive the PIN. With no dialog on screen but a text field active, the PIN is written there and the AI can see it in a screenshot. At most 3 confirmations per automatic unlock.
- Not tested on iPhones with a home button.

## What is kept

The last picture of each iPhone and the activity log (what happened, never what was typed) stay in memory and are gone when the app closes. To keep the log on the computer, turn on **Settings → Application → Keep the log on this computer**.

## Secrets

In **Secrets** you can save codes or passwords your AI can ask to have typed on the iPhone without receiving their value; you approve it in the app. It does not protect against a malicious program running as your user: read [how it works and its limits](docs/mcp.md#secretos) (in Spanish).

## Remote access

In **Settings → Remote access** turn on **Sign in from your phone**. On the other device, with Tailscale on the same account, open the address the app shows and scan the QR code or paste the access key. It uses `tailscale serve` (your tailnet only, never Funnel).

## Troubleshooting

| Symptom | What to do |
|---|---|
| "Apple USB service missing" | Install `usbmuxd` (Linux) or iTunes / "Apple Devices" (Windows). |
| `does not offer ... displayservice` | Press the restart-connection button in the viewer. |
| Video drops every few seconds | The iPhone's screen turns off: set Auto-Lock to "Never". |
| Video stutters | Under **Calidad del video** (video quality), choose **Ligera** (light). |
| Can't reach the iPhone (network mode) | Tailscale running on the iPhone, screen on. |
| Slow or unstable network | Check **Statistics** and, under **Calidad del video** (video quality), choose **Ligera** (light). |
| `access denied` when enabling remote access | Run once: `sudo tailscale set --operator=$USER`. |
| A port is already in use | Change `viewer_port` in `~/.config/ares-connect/agent.json`. |

## Credits

[idevice](https://github.com/jkcoxson/idevice) · [pymobiledevice3](https://github.com/doronz88/pymobiledevice3) and [DeveloperDiskImage](https://github.com/doronz88/DeveloperDiskImage) · [Tauri](https://tauri.app) · [SvelteKit](https://svelte.dev) · [axum](https://github.com/tokio-rs/axum) · [Rust MCP SDK](https://github.com/modelcontextprotocol/rust-sdk). Third-party licences are in each release's `THIRD-PARTY-NOTICES.txt`.

## License

Proprietary software. All rights reserved: see [LICENSE](LICENSE).
