# 03a Panel: shell, navigation and fleet

Unit B. Owned: `panel/**`. Svelte 5, Bun, no new dependency. Skills: `ds-ui-stack`, `ds-ux-polish`, `emil:emil-design-eng`.
Target: `docs/work/ui-redesign/mockups/01-ares-connect.html` (open it; its "demo" bar shows the states). Take its layout, sizes and copy; not its data, "Futuro" notes, demo bar or `innerHTML`.
Data without an iPhone: `rust/tests/golden/status.json`, or `serve --replay` once unit A is merged.

## Contract (excerpt)
- Each `/ws` device adds `ios?, battery?, charging?, locked?, auto_unlock, unlock_failed, last_activity?`. Absent `locked` = unknown, never shown as unlocked.
- `GET /api/devices/{id}/thumb` → JPEG or 204; `GET …/screenshot` → PNG; `POST …/lock`, `…/unlock`, `…/restart` with `{}`. Send `x-ares-actor: person` on unlock.
- Unlock errors (`code`): `locked`, `unlock_failed`, `no_keypad`, `lock_unknown`, `person_control`, `ai_busy`, `not_connected`.
- Viewer → panel messages: `ready`, `settings`, `palette`, `secret`, `unlock`. Panel → viewer: `{ iosrc: "device", name }`. `ai` is gone.

## Steps
1. `theme.css`: import `tokens.css`, `@font-face` over `/fonts/`, base styles of the mockup. Replace the old variables everywhere; no alias layer left behind.
2. `lib/nav.svelte.ts`: view in `location.hash` (`flota`, `control`, `secretos`, `automatizar`, `asistente`, `ajustes`); unknown → the start view. Start: Control with one iPhone, Flota otherwise.
3. Small shared parts in `components/ui/`: `Icon`, `Switch`, `Segmented` (a real radio group), `Dialog` (over `<dialog>`: title, Escape, focus back), `Toast`. Reuse them everywhere.
4. `Shell.svelte`: `Sidebar` (brand, sections, iPhones "n de 10", account), `TabBar` under 760 px, and the global pieces that must never get lost: `UpdateBanner`, `BypassNotice`, grace notice, `SecretRequest`. `Login` and `AccountScreen` stand alone, without the shell. The logo stays inlined: the shell is up when the agent is down.
5. `views/Control.svelte`: today's iframe logic (`{#key id}`, `ready`, name). Without a picture: `StatusCard` in the new look, with its Developer Mode steps, `FoundPrompt` and "Reintentar". On a phone the iPhone strip stays above it.
6. `views/Fleet.svelte` and `DeviceTile.svelte`: state in words as well as colour, order of precedence: no connection, needs attention, locked, AI using it, connected. Actions by state: Captura and Bloquear / Desbloquear / Reintentar. "Desbloquear" only with `auto_unlock`; after `unlock_failed`, say to unlock by hand or change the PIN.
   Pictures: `fetch` + object URL, every 10 s, only while Flota is on screen and the page is visible; revoke the old one. None yet: a neutral placeholder. Grey when disconnected, dimmed when locked. `alt=""`: the button already names it.
7. `Palette.svelte`: "Buscar", Ctrl/Cmd+K; arrows and Enter; iPhones and sections. Keys 1-9 choose an iPhone unless a field or a dialog has the focus.
8. `views/Soon.svelte` for Automatizar and Asistente: "Próximamente" and one sentence, with no controls. Under 760 px Automatizar leaves the bar, as in the mockup; "Buscar" still reaches it.
9. Texts in es, en, pt. Split `i18n.ts` by screen if it passes 300 lines.
10. Delete what this replaces (`Header`, `DeviceList`). `Settings.svelte` stays reachable from Ajustes until 03b.

## Tests (`bun test`)
Hash ↔ view; start view with 1 and 3 iPhones; tile state precedence and unknown lock; palette filter; every i18n key in three languages; no `https?://` in the built CSS and no font from outside.

## Gate
```bash
cd panel && bun install --frozen-lockfile && bun test && bun run check && bun run build
```
Then look at it at 1200, 1000 and 390 px, light and dark, by keyboard, with 1, 3 and 10 iPhones, agent down, signed out.
Done: gate passes. Commit: `feat(panel): new shell and fleet screen`.
Out of scope: the inside of the viewer (unit C), Secretos, Ajustes, the wizard.
