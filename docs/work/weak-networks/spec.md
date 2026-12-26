# Spec: Ares Connect 2.2.0, weak networks

## Owner's words (verbatim)
- "cuando tenga varios telefonos, no lo mas probable es que los tenga conectados por red con tailscale, y a veces con datos moviles pero es muy inestable, crees que eso que habiamos pensado de tener un modo headless, que no haga stream de video pero igual permita controlar y pedir al agente capturas de pantalla con el MCP, con eso pienso que seria mas eficiente para las conexiones debiles, que piensas?"
- "Si vamos con eso, ademas quiere que haya un aparte de estadisticas, donde pueda ver el bitrate conexion, etc, asi tenemos mas para debugear y eso"
- "Apruebo la maqueta, escribe el plan pero la version 2.2.0 seria completa con el ahorro de datos tambien, no solo las estadisticas"

## Scope (all three go in 2.2.0, in this order)
1. **Statistics screen**, per iPhone, as in the approved mockup `mockups/01-estadisticas.html` (the state switcher at the bottom left is mockup only; its numbers are examples). Verdict sentence, "Copiar diagnóstico", traffic chart (video / captures / rest, cuts marked; 5 min, 30 min, 1 h), connection, video, captures and orders, cuts and errors. Kept only while the app is open. Panel languages es, en, pt.
2. **Stability and traffic**: find with those numbers why the iPhone keeps sending data with video paused and why the connections drop, and fix what is ours. Captures and orders fail clearly and recover on a slow link.
3. **Data saving per iPhone**, off by default, remembered: no video on opening it, no automatic fleet captures, a still picture refreshed on demand and after each action, and the person can still tap and type on that picture. The MCP keeps working the same.

## Measured, 2026-12-25 (see `brainstorm.md`)
iPhone over Tailscale through a relay: ping from 160 ms to 4 s with timeouts; 19-32 KB/s sent by the iPhone with the app open, also with video paused; all connections dropped and reopened within a minute; captures did not arrive in the bad minute. Not measured: bytes per capture, video alone.

## Constraints and unknowns
- A number the agent cannot measure honestly is not shown; say which of the mockup's fields that is and why. "Direct or relayed" would come from the computer's Tailscale, which may be absent.
- Separating traffic by type has not been checked in the code.
- Measuring must not itself add noticeable traffic on a weak link.
- No new server endpoint leaks secrets; "Copiar diagnóstico" carries no PIN, secret, key or screen content.
- Live checks on a real iPhone need the owner present and their OK.
- No push.

## Scope change, 2026-12-25 (replaces scope item 3)

Owner's words (verbatim):
"Quita lo del ahorro de datos y se mejora el modo ligere que ya tenemos con varios configuraciones, ligera, rapida, ultra ligera , etc, asi cada esta mas optimizado que el anterior, el ajuste automatico me parece bien y las estadisticas

el modo foto de va"

- Remove the data-saving setting and the still-picture mode completely (code, texts, docs). Keep the statistics, the drop and capture fixes and the fixes from review.
- The existing light mode becomes several video levels, each lighter than the one before, plus an automatic choice that lowers the level when the picture lags and raises it when the link recovers.
- Live evidence: hotspot, direct path, 80 ms: video 1.2 Mb/s at 19 fps lags behind the phone while touches apply at once; a capture is 6.2 MB and takes 24 s. Light mode today caps at 600 kb/s. Not known: how low iOS honors the ceiling, and whether the lag is measurable from what arrives.
- Also fix the minor remainder of review round 2.

## Light captures, 2026-12-25

Owner's words (verbatim): "Si vamos con A y Probando B aparte, porque cuando se implementen el modulo de automatizaciones y del asistente se van a necesitar"

- In 2.2.0 (option A): captures for the AI (MCP) and fleet thumbnails come from a key picture of the video (54 KB HEVC against a 6 MB PNG), decoded by the open app, which already decodes this video. No new library or codec shipped. With no app able to decode, today's capture is used.
- Outside 2.2.0 (option B): a trial, on its own branch, of the agent decoding with each system's own decoder, so captures are light without the app.
