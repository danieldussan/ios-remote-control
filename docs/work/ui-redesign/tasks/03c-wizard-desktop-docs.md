# 03c Panel: add an iPhone; desktop window and updates; docs

Unit B, after 03b. Owned: `panel/**`, `desktop/src-tauri/**`, `README.md`, `README.en.md`, `docs/mcp.md`, `scripts/releases-readme.md`.

## Contract (excerpt)
- `GET /api/devices` → `{ devices, found: [{ udid, name|null }], limit }`; `name` is null until the iPhone trusts this computer. `POST /api/devices { udid }`; codes `limit`, `duplicate`.
- After adding, the status leads: `stage: "devmode"` with `state` `not_trusted`, `ready`, `waiting` (`phase`: `settings`, `rebooting`, `locked`, `confirm`), `error`; then `mounting`, `starting_viewer`, `streaming`. Also `unsupported` (iOS under 27).
- `POST …/activate` starts Developer Mode. `POST …/pair { host?, port? }`. `PATCH … { name }`.

## Steps
1. `AddWizard.svelte` in the `Dialog`, five steps as in the mockup: cable, trust, Developer Mode, pairing (optional), name. The step is **computed from the status** in a pure `lib/wizard.ts`, not counted by clicks: a finished step is skipped, and closing and reopening resumes.
   - Several found: choose one. None: "Buscando iPhone…" and what to check. Ask every 3 s, only while open.
   - An unassigned iPhone (the first one) takes the cable by itself: do not add it twice.
   - Reuse the texts and the four Developer Mode phases of `StatusCard`, and its errors with technical detail.
   - At 10: say so, no wizard.
2. Open it from Flota, the sidebar, the empty state and `FoundPrompt`.
3. Desktop, `links.rs`: `ares-connect://check` → `Navigation::Check`, exact host, like `update`. `main.rs`: calls `update::check_now`. `update.rs`: runs the existing `check` off the window's thread, one at a time, and then sends the event `ares:update-checked` with `ok` or `error`.
4. `Settings.svelte`, Aplicación: "Buscar actualización" → searching → up to date, available (existing `UpdateBanner`) or failed. Only in the app window; elsewhere just the version. A timeout of 20 s ends the wait.
5. Window: 1200 × 820; the minimum stays.
6. Docs in both languages: the new places (Ajustes, Secretos, Agregar iPhone), automatic unlock with its limits (4 or 6 digits, one attempt, by hand after a reboot, iPhones with a home button not tested) and what is kept in memory. "Bloqueo automático: Nunca" becomes optional with the PIN. `docs/mcp.md`: `locked` in `list_devices`, and what the AI is told after an unlock.

## Tests
`wizard.ts`: every state → step, resume, unassigned, unsupported. `links.rs`: `check` with extra path or query is not accepted.

## Gate
```bash
cd panel && bun test && bun run check && bun run build
cd ../desktop/src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```
The desktop build needs `binaries/ares-connect-agent-<triple>`: see "App de escritorio" in `.github/workflows/ci.yml`.
Done: gates pass. Commits: `feat(panel): guided steps to add an iPhone`, `feat(desktop): check for updates on demand`, `docs: describe the 2.0 screens`.
Out of scope: version bump, release notes.
