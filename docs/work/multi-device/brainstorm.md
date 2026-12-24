# Multi-device Ares Connect

## Intent
"La siguiente version del programa es el multidispositivo, ya esta probada en Windows y Linux aunque en Windows por USB se ve un poco borrosa la imagen. El multidispositivo debemos hacerlo bien, para que pueda administrar bien mis telefonos, varios casos de uso que se me ocurren
1. estoy en mi cada red local o usb de varios Iphones conectados a mi PC
2. sali de mi casa y deje el pc prendido con los iphones conectados y desde mi telefono le puedo pedir cosas y tambien crear cosas como cron-jobs para verificar conexiones, estados, etc
3. sali de mi casa con mi telefono y pc, deje los iphones en casa conectados a internet y tailscale

Tambien estaba pensando si es necesario usar Tauri o podemos hacer las interfaces de forma nativa con Egui, CPUI, etc (esto no es prioridad)

Otra idea que tengo es poder integrar un chatbox en la aplicacion que use las suscripciones de los usuarios como Claude code, API Keys de deepseek openai, openrouter, etc (esto ayudaria a no depender de Claude code o algo que se conecte a un MCP asi tendriamos todo integrado, ademas podriamos conectarnos desde un telefono remoto mio por tailsclale y pedir a la IA cosas)"

## Today (read in code)
- One device: `Config` holds one `host`/`udid`/`viewer_port`; supervisor runs one session.
- MCP (`phone.rs`) keeps one device link and has no device parameter.
- USB picks a single iPhone.
- Remote phone access already exists (`tailscale serve`, panel + viewer).
- Agent is started by the desktop app.

## Decisions
- Design for up to 10 iPhones (user expects fewer).
- Video can be suspended per device ("headless"): connection, health checks and AI control stay; no video traffic. Default: only the focused device streams.
- Windows blur: USB, 24 fps, Light mode off (screenshot); codec presumably H.264. Diagnose with zoom at 200%: text gets sharp = display scaling, stays blurry = the stream. ("Save" asks the agent for a screenshot, not the video frame, so it does not help.) Also check the straight black band at the bottom of the picture (possible H.264 padding, unverified).

- Result: sharp at 200% → blur is display downscaling on Windows (WebView2), not the stream. Linux is sharp, also over Tailscale. Fix candidate: in `rust/web/video.js` draw at display size x devicePixelRatio with high-quality smoothing.
- Black bands (right and bottom) appear on Linux too: likely padding in the iPhone's stream; crop to the real screen size.
- Slowness on Windows: cause unknown (software H.264 decoding is a guess); measure.

## Evaluation
- Cases 1, 2, 3 are one feature: a PC agent holding a **device registry** (N iPhones, each with its own route USB/Tailscale). Who connects (local, phone, roaming PC) does not change the core.
- Case 2 is the strong topology (agent + iPhones at home, client remote). Case 3 (iPhones reached over internet) works but is fragile.
- Cron for health checks: yes, deterministic, no AI. Cron running AI prompts: later (cost, unattended actions).
- Chat: good differentiator, but it is a second product (agent loop, history, approvals, cost). After multi-device.
- Claude subscription login inside our app: not allowed for third parties (Anthropic legal page). Allowed: user's own API key; or running the unmodified `claude` binary where the user signs in (requires Anthropic Commercial Terms; no reselling).
- egui/GPUI: no. Panel and viewer are web and the phone needs them anyway; native = two UIs, plus video decode by hand.

## Options
Order (recommended A):
- A: 0) Windows blur fix → 1) registry + per-device sessions + `device` param in API/MCP → 2) headless service + health checks + alerts → 3) chat with API keys.
- B: chat first. Visible, but built on a single-device core; rework.
- C: all at once. Too big to verify.

v2.0 scope (recommended): registry, device list with status, one live video at a time, thumbnails by periodic screenshot, MCP `device` parameter, one lock per device so two actors never touch the same iPhone.

## Risks / unknowns
- Windows blur: unverified hypothesis is H.264 fallback (WebView2 without HEVC) or canvas downscaling. Check the codec in use and "Modo ligero".
- After an iPhone reboot, over network only: does Tailscale come back before first unlock, does the RemotePairing port stay 49152, can the DDI mount remotely? Needs a spike.
- Screen off / locked iPhone: video drops and AI cannot act. Unlock by PIN is a security decision.
- How many simultaneous sessions idevice + one agent handle (future ~500 KB, not `Send`: likely one thread per device). Spike with 2-3 iPhones.
- Secret approvals assume the desktop app; a headless service needs another approval path (phone).
- Product: does the Ares plan limit devices?

## Out of scope
UI rewrite, subscription OAuth, iOS < 27, several video streams on a grid, cross-device group actions (v1).

## Refs
- https://code.claude.com/docs/en/legal-and-compliance (authentication and credential use)
- https://code.claude.com/docs/en/agent-sdk/overview
- docs/work/h264-fallback/plan.md
