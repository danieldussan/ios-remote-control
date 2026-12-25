# 03b Panel: secrets, settings and unlock

Unit B, after 03a. Owned: `panel/**`. Use the parts in `components/ui/`. Target: the Secretos and Ajustes screens of `docs/work/ui-redesign/mockups/01-ares-connect.html`.

## Contract (excerpt)
- `PUT /api/devices/{id}/unlock`, only on this computer: `{ "enabled": true, "pin": "1234" }` or `{ "enabled": false }`. Codes: `bad_pin` (4 or 6 digits), `key_store`, `local_only`.
- `POST /api/secret/type` `{ "name", "device" }` with `x-ares-actor: person`; it waits for the approval. `"pasted": true` = it may not have landed.
- `GET /api/version` → `{ version }`.
- Status per iPhone: `auto_unlock`, `unlock_failed`.
- Approvals and the bypass are decided **only** through `Order` / `orderUrl` and the window's nonce. Do not touch that logic.

## Steps
1. `views/Secrets.svelte`, from `SecretsSection`:
   - Guardados: name in mono, Editar and Eliminar. "Nuevo secreto" and Editar open the `Dialog`. A value is never shown again; clear the field on close, on save and on failure.
   - No "usado hace…" nor per-secret rules: that data does not exist.
   - PIN de desbloqueo: each iPhone with "Activado" / "Desactivado" and Cambiar.
   - Aprobaciones: the switch "Pedir aprobación" is the bypass inverted. Turning it off keeps today's warning and confirmation; outside the app window it is disabled and says why.
   - Remotely: only the explanation, as today.
2. `UnlockDialog.svelte`: PIN (`type="password"`, `inputmode="numeric"`, `autocomplete="off"`, 4 or 6 digits), typed twice because a wrong one costs the only attempt. Warnings: whoever controls your AI can get in; one attempt per lock; after a reboot the first unlock is by hand. Turning it off says the PIN is deleted.
3. `views/Settings.svelte`:
   - Este iPhone: name, connection (`Segmented` Auto / USB / Red with the address, port, pairing and Tailscale list of `ConnectionForm`), automatic unlock, Quitar. With several, say which one it is and allow changing it here.
   - Conectar tu IA: `Assistant`, with the assistant choice as our own radio group, not the browser's.
   - Acceso remoto: `Remote`: switch, address, key with show/copy, QR in a dialog, the permission hint.
   - Aplicación: version, updates (the check button comes in 03c), account and sign out.
   - Remotely, keep today's limits: `local_only` for AI, secrets, unlock and account.
4. Port: a text field with `inputmode="numeric"`, no browser spinner.
5. `TypeSecret.svelte`, opened by the viewer's `secret` message: choose a secret; the normal approval follows. The text must not say that the AI asked. If `pasted`, say to check the field. Local only.
6. `SecretRequest` in the new look with **the same behaviour**: names the iPhone, focus on Rechazar, 600 ms before Aprobar works, Escape rejects.
7. Delete `Settings.svelte` (drawer), `SecretsSection`, `DevicesSection` and whatever nothing uses. `rg` each deleted export.

## Tests (`bun test`)
PIN validation; bypass ↔ switch; the message of each unlock code; existing tests of `secrets`, `mcp`, `view` and `devices` still pass.

## Gate
```bash
cd panel && bun test && bun run check && bun run build
```
Then by hand against criterion 9 of the spec: rename, change connection, pair, remove (focus stays inside), copy each assistant's command, remote on/off, QR, save/replace/delete a secret, approve/deny, bypass on/off, sign out.
Done: gate passes and that list is in the report, item by item. Commit: `feat(panel): new secrets and settings screens`.
Out of scope: adding an iPhone (03c), agent routes.

## Added by the owner
In Ajustes, only on the computer: a styled switch "Guardar el registro en este equipo" (es, en, pt), off by default, with one line saying what is kept (what happened, never what was typed). `GET`/`PUT /api/settings` `{ "keep_activity": bool }`.
