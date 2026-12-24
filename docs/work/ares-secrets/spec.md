# Ares Connect: secrets the agent can use but never read

## Owner decisions (2026-12-24, override anything below that says otherwise)
> Si a 1 y 3, el 2 sigue el bypass activa hasta que lo deshabilite el usuario, los riesgos se seguridad son de los usuarios no de nosotros, asi que no ya depende de ellos cuidarse, asi que no nos metemos en eso

- Q1 limits accepted, shown in the app and docs. Q3 only the app window approves.
- Q2 changed: the bypass **stays on until the user turns it off**, across app restarts and account sign-out.
  It is still switched only by the user in the app window (no HTTP, MCP or CLI path). `serve` keeps it in the
  system key store (not a settings file), reads it at start, and writes it only from the owner stdin line.
  `reset` (account closed) still drops approvals and the pending request, not the bypass.
- Do not add further hardening against same-user code.

## Owner request (verbatim)
> Otra cosa que debemos arreglar es eso del PIN_CODE y secretos, como claves o cosas que necesite el agente, y ares connect, debemos tener una forma de poder pasarle esa info al agente de forma seguro y guardarlo en env vars o similar, asi el agente puede usarlas sin filtrarlas

> Vamos con esto que es util

> Yo creo que A esta bien pero que haya opcion de bypass que el usuario sea el que lo acepte, si esta activo fue porque el usuario lo acepto y el agente puede usarlo sin pedir aprobacion

> si implementa los secretos

## Proposal the owner answered
- Save: the user adds secrets (name and value) in the app panel. They go to the system key store and are never shown again.
- Use: the agent only sees names and asks "type `PIN_CODE`". Ares types it on the iPhone; the value never passes through the agent.
- Scripts (`wab`) use the same path, so they no longer depend on a `.env`.
- Clipboard: the passcode is typed key by key. If a text is pasted, Ares empties the iPhone pasteboard afterwards.
- Option A (chosen): the app asks to approve the first use of each secret per session, showing its name. Plus a bypass only the user can switch on.

## Acceptance criteria
1. The user can add, replace and delete a secret in the panel. No screen, API response, log, error or MCP reply ever returns a value.
2. The agent can list secret names and ask for one to be typed on the iPhone. A numeric value can be typed key by key (works on the lock screen keypad); any other value leaves the pasteboard empty afterwards, also when typing fails.
3. Default: the first use of each secret in a session waits for the user's approval in the app, which shows the secret name. Denial or no answer types nothing and tells the agent why.
4. Bypass: off by default, switched on and off only by the user in the app, with a plain warning of what it allows. While on, no approval is asked. The app shows that it is on.
5. Neither approving nor enabling the bypass is possible through MCP tools or any local interface the agent can call with what it can read on the machine. Where this cannot be fully guaranteed (a process running as the same user), the limit is written down and shown to the owner, not hidden.
6. A secret is never stored in plain text. If the system has no usable key store, saving fails with a clear message.
7. The existing account gate (only an active account reaches the iPhone) also covers typing secrets.
8. Works on Linux, Windows and macOS builds; panel texts in Spanish and English; keyboard accessible.

## Out of scope
- Changing the `wab-register` scripts (separate repo, done after this).
- Syncing secrets between machines or storing them in the account service.
- Reading a secret back, export or import.
