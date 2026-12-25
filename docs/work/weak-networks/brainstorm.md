# Ares Connect on weak networks

## Intent
"cuando tenga varios telefonos, no lo mas probable es que los tenga conectados por red con tailscale, y a veces con datos moviles pero es muy inestable, crees que eso que habiamos pensado de tener un modo headless, que no haga stream de video pero igual permita controlar y pedir al agente capturas de pantalla con el MCP, con eso pienso que seria mas eficiente para las conexiones debiles"

## What exists (read in code, 2026-12-25)
- Video runs only while a viewer watches; it closes 3 s after the last one leaves or pauses (`viewer/session.rs`, `LINGER`).
- "Pausar video" keeps the iPhone connected; not remembered across reloads.
- MCP screenshots are a separate on-demand JPEG capture (`device/services.rs`, `capture`); control does not need video.
- Fleet tiles take their own captures (`agent/thumbs.rs`, stale after 20 s).

## Evaluation
- For a headless mode: less data; several iPhones at once on one mobile link.
- Against a new mode: the saving for AI use is already there; less data does not fix a tunnel that drops or an iPhone that stops answering (seen 2026-12-25: relay, no ping reply while locked).

## Options
- A. Nothing new: use pause / keep the window closed.
- B. (recommended) Per-iPhone "low data" switch, remembered: no video on open, no automatic tile captures, a still picture refreshed on demand and after each action.
- C. Connection resilience: faster reconnect, retry of captures, clear "network is bad" state. Probably the bigger win.

## Unknowns (measure first)
- Data per minute of video, per capture and per tile over Tailscale.
- What actually fails on mobile data: bandwidth, tunnel drops or the iPhone sleeping.

## Measured 2026-12-25 (iPhone de Daniel, Tailscale via DERP mia, app open)
- Ping: 160-370 ms at first; minutes later 2.2-4.1 s with a timeout.
- iPhone to PC: 19-30 KB/s; 32 KB/s over 60 s with "Pause video" pressed.
- TCP connections to the iPhone: all dropped and reopened within one minute of watching.
- 3 captures in the bad minute: one no answer in 60 s, one socket error, one still pending after 120 s (4 MB received meanwhile, not attributable).
- Not measured: bytes per capture, video alone. What the traffic with video paused is.

## Statistics screen (asked by the owner)
"quiere que haya un aparte de estadisticas, donde pueda ver el bitrate conexion, etc, asi tenemos mas para debugear y eso"
