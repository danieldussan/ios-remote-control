# Spec: Ares Connect 2.0, several iPhones

## Intent (verbatim, from the owner)
"La siguiente version del programa es el multidispositivo, ya esta probada en Windows y Linux aunque en Windows por USB se ve un poco borrosa la imagen. El multidispositivo debemos hacerlo bien, para que pueda administrar bien mis telefonos, varios casos de uso que se me ocurren
1. estoy en mi cada red local o usb de varios Iphones conectados a mi PC
2. sali de mi casa y deje el pc prendido con los iphones conectados y desde mi telefono le puedo pedir cosas y tambien crear cosas como cron-jobs para verificar conexiones, estados, etc
3. sali de mi casa con mi telefono y pc, deje los iphones en casa conectados a internet y tailscale

Tambien estaba pensando si es necesario usar Tauri o podemos hacer las interfaces de forma nativa con Egui, CPUI, etc (esto no es prioridad)

Otra idea que tengo es poder integrar un chatbox en la aplicacion que use las suscripciones de los usuarios como Claude code, API Keys de deepseek openai, openrouter, etc (esto ayudaria a no depender de Claude code o algo que se conecte a un MCP asi tendriamos todo integrado, ademas podriamos conectarnos desde un telefono remoto mio por tailsclale y pedir a la IA cosas)"

## Decided for 2.0
- Several iPhones only: registry, list and switch in the UI, live video only for the iPhone being viewed (the others stay connected without video), a device parameter in the MCP tools, one lock per iPhone.
- At most 10 iPhones for everyone. No limit by plan; the account service does not change.
- Existing single-iPhone installs keep working without doing anything.

## Added by the owner during the spike (2026-12-24)
"lo importante para cuando se bloquean es tener el PIN del telefono para poder desbloquearlo y hacer lo que pida el usuario sin que el usuario tenga que manipular manualmente"

## Not in 2.0
Headless service, cron jobs, alerts, AI chat, UI toolkit change. Also left out: thumbnails, several videos in a grid, actions on many iPhones at once. Viewer sharpness already shipped in 1.0.2.

## Acceptance criteria
1. After updating from 1.0.x with one iPhone, the app connects as before (same mode, address and pairing) and looks the same: no device list with a single iPhone.
2. Two iPhones on USB both reach "connected". The panel lists them with name and status, and choosing one shows its picture.
3. Only the viewed iPhone sends video. Seconds after switching, the previous one stops and stays connected.
4. An iPhone nobody is viewing still obeys the AI.
5. Every MCP tool that acts on an iPhone takes an optional `device`. With one iPhone it can be left out. With several, leaving it out is an error that lists them; nothing is touched.
6. Two actors (two AI sessions, or a person and an AI) never act on the same iPhone at once. The second gets a clear message. A person can take control back from the AI.
7. Two AI sessions can work on two different iPhones at the same time.
8. Unplugging, rebooting or losing one iPhone does not affect the others.
9. iPhones can be added (USB, then optionally network), renamed and removed. An eleventh is refused with a message.
10. The approval to type a secret names the iPhone, and approving it for one does not approve it for another.
11. Remote access from a phone lists and switches iPhones too, with the same two published ports.
12. An iPhone with automatic unlock turned on (off by default, per iPhone) is unlocked by the agent when an action finds it locked. The PIN stays in the OS key store, never reaches the AI, the logs or the MCP, and is typed at most once per lock: a failed attempt is reported and not retried.
