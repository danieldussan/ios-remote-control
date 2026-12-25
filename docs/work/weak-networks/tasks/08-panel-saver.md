# 08 Panel and docs: the data-saving switch

**Goal.** Turn data saving on for one iPhone, understand what it does, and see it in the fleet.
**Owns.** `panel/**`, `README.md`, `README.en.md`, `docs/mcp.md`. **Needs.** 03 and the contract of 06. **Not here:** the page (07).

## Contract
- `DeviceState.data_saver?: boolean` in the status (absent in an older agent: then the switch is not shown).
- `PUT /api/devices/{id}/data-saver` `{"enabled": bool}` → `{"ok":true}`. Works from remote access too.

## Steps
1. `lib/agent.svelte.ts`: the field and `api.setDataSaver(id, enabled)`.
2. `components/ThisIphone.svelte`: a `Switch` after the connection form, following `setPrompts`: busy state, error, "Guardado". Not limited to this computer.
   - "Ahorro de datos"
   - "Sin video al abrirlo: ves una imagen fija que se actualiza cuando la pides y después de cada acción. La flota no toma capturas por su cuenta. Tu IA sigue igual."
3. `components/DeviceTile.svelte`: with it on, a small line "Ahorro de datos". The tile keeps its last picture; without one, no broken image. `watchThumb` only talks to this computer: leave it.
4. `components/stats/Facts` (video card): a row "Ahorro de datos: Activado / Desactivado". If the verdict is unstable over the network and it is off, one line under the reason with a button "Ahorrar datos en este iPhone", which goes to Settings. Nothing is turned on by itself.
5. Texts in es, en and pt, in `i18n/settings.ts`, `i18n/shell.ts` and `i18n/stats.ts`. `forDevice` for iPads.
6. Docs, short:
   - `README.md` and `README.en.md`: a line for "Estadísticas" and one for "Ahorro de datos"; in the table of problems, a slow or unstable network → Estadísticas, then Ahorro de datos.
   - `docs/mcp.md`: with the app open, captures go through it. On a very slow network one can take up to two and a half minutes and fails with a clear message.

## Tests
`cd panel && bun install --frozen-lockfile && bun test && bun run check && bun run build`. Add to `shell.test.ts` or `stats.test.ts` when the suggestion is shown.

## Done
Tests pass; the switch reviewed at 1200 and 390 px, light and dark, with the keyboard.
Commits: `feat(panel): switch for data saving` and `docs: statistics and data saving`
