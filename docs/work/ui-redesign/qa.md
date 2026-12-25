# QA: 2.0 UI (panel and viewer), 2026-12-24, commit 7790554

Against `spec.md` and `mockups/01-ares-connect.html`. Automatic unlock (02c) not tested as a feature: it is not built.

## Setup
- Own agent (debug build of this commit): `serve --port 18765 --replay <generated HEVC> --devices 3` (also 10 and 1), viewer on 18766.
- Isolated with `bwrap --tmpfs /run`: own config folder, own keyring, no usbmuxd, `tailscale` and `xdg-open` replaced by stubs, locally signed fake lease. The owner's app, config, keyring and iPhones were not touched.
- Playwright headless Chromium. It has no HEVC, so for the live viewer a **fake `VideoDecoder`** drew a placeholder picture.
- Locked, AI busy, reconnecting and unreachable states were reached by **rewriting the status answers in the browser**; the agent did not produce them.
- Screenshots: `docs/work/ui-redesign/qa/` (paths below are relative to it).

## Bugs

### 1. High: automatic unlock is offered, but it does not exist
- Steps: Ajustes → "Desbloqueo automático" → PIN 1234 twice → "Guardar PIN".
- Expected: no switch and no PIN section until 02c is built.
- Actual: the dialog warns and takes the PIN, then "No se pudo completar. Vuelve a intentarlo." Retrying can never work. Secretos also shows "PIN de desbloqueo" with "Cambiar" per iPhone, and `README.md` ("Desbloqueo automático") describes it as working.
- Network/console: `404 PUT /api/devices/00000001/unlock`; `Failed to load resource: 404`.
- Shots: `unlock-dialog-1200-es.png`, `unlock-save-1200-es.png`, `secretos-1200-light-es.png`.
- Fix or hide before 2.0.

### 2. Medium: digits' punctuation is spaced out everywhere (confirmed, cause found)
- Steps: open any screen.
- Expected: `27.2.1`, `Conectados: 2`, `20:40`, normal commas and periods in sentences.
- Actual: `27 . 0`, `Conectados : 3`, `26 dic 2026 , 20 : 40`, `Todavía no hay secretos . Agrega el primero .`
- Cause: `font-variant-numeric: tabular-nums` on the body (`panel/src/lib/theme.css:61`, `rust/web/viewer.css:53`). In the bundled Schibsted Grotesk, `tnum` also widens `. : ,` to digit width: measured at 100px, 28px → 63px. The mockup has the same rule but did not show it (it renders without that font file).
- Fix: drop it from the body; keep it only on columns of figures, if any needs it.
- Shots: `flota-1200-light-es.png`, `ajustes-1200-dark-es.png`.

### 3. Medium: "Bloqueados: 0" when the lock state is unknown (confirmed)
- Steps: status without `locked` in any iPhone (as the owner's app reports) → Flota.
- Expected: no locked count (contracts §1: absent `locked` is not "unlocked").
- Actual: `Conectados: 3 · En uso por la IA: 0 · Bloqueados: 0`.
- Cause: `panel/src/lib/views/Fleet.svelte:16-20` counts tiles in state `locked`; unknown ones count as zero locked.
- Shot: `state-unknownlock-flota-1200-es.png`.

### 4. Low: Control header wraps at 390 px
- Steps: 390 px → Control.
- Expected (mockup): name, state and search button on one row.
- Actual: the search button drops to a second row, pushing the picture down.
- Shots: `live-390-light-es.png`, `control-390-dark-en.png`.

### 5. Low: tiles can stay blank for about 10 s after opening
- Steps: start the agent, open Flota at once.
- Actual: the first `GET …/thumb` answers 204 and the next try is 10 s later (`panel/src/lib/thumbs.ts`, `EVERY`). Seen on 3 of 3 and 3 of 10 tiles; they filled later.
- Expected: a quicker second try while there is no picture yet.
- Shot: `n10-flota-1200-es.png`.

## To decide (not counted as bugs)
- **Automatizar on a phone:** spec criterion 1 lists it in the bottom bar; the mockup and the app show five items without it. On a phone it is only reachable from "Buscar".
- **Agent down while in Ajustes:** only the sidebar says "Sin conexión"; the forms stay enabled and the plan line still says active (`agent-down-1200-es.png`).
- After closing "Escribir un secreto" from the viewer with Esc, focus goes to the viewer body, not back to the button. Possibly intended (keys go to the iPhone).

## Passed
- Flota, Control, Secretos, Automatizar, Asistente, Ajustes at 1200, 1000 and 390, light and dark, es and en; pt in light. No external requests, no `title` tooltips or native select/date/range controls, no unnamed buttons found. No horizontal page scroll with 3 iPhones.
- 10 iPhones: list, tiles, key 9, the phone strip scrolls. 1 iPhone opens in Control.
- Fleet states (AI using it, locked, connecting, no connection, PIN failed); tile Captura downloads a PNG; Bloquear marks the tile locked.
- Viewer: live, paused, AI card with "Tomar el control", locked veil (option on), tabs Acciones/Texto/Actividad, activity entries with no typed content, F1 help, F3 search, Shift+Tab and arrows.
- Buscar: Ctrl+K, filter, Enter, no results, Esc. Back/forward and reload keep the view.
- Secretos: empty state, invalid name message, double submit saves one, edit, delete confirm, Esc.
- Ajustes: rename (empty disabled, long name truncated and wraps, repeated name disambiguated), remove confirm, keep-log switch, sign-out inline confirm (shown, not confirmed), remote card without Tailscale.
- Agregar iPhone: first step opens and Esc closes it.

## Not covered
- Real video (HEVC): picture quality, taps and swipes on it, real fps, full screen.
- Clipboard both ways, copy capture, on-screen keyboard typing, approval window, update check (desktop app only), remote access enabled.
- Wizard past "connect the cable" (no USB on purpose). Empty fleet: the replay keeps a "iPhone nuevo" connected after removing all.
- Battery/lock from a real iPhone, desktop app window, a real phone browser, reduced motion.

Console noise from the replay, not a bug: `503 GET /d/…/language` (there is no iPhone to ask).

## Note
`rust/src/bin/probe.rs` changed in this worktree at 20:51, during QA. Not by QA (no code was edited); probably another session.
