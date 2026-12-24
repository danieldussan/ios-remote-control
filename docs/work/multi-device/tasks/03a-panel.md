# 03a Panel: list, switch, add and remove iPhones

Owned: `panel/**`. Svelte 5, Bun. Can be built before the agent is ready: use `rust/tests/golden/status.json` as data.
Skills: `ds-ui-stack`, `ds-ux-polish`. Reuse the tokens in `panel/src/lib/theme.css` and the existing components. No new dependency.

## Contract (excerpt)
`/ws` messages:
```json
{ "stage": "multiple",
  "devices": [ { "id": "a1b2c3d4", "name": "iPhone de Ana", "stage": "streaming", "mode": "usb",
      "device": { "name": "…", "model": "…", "ios": "27.2", "udid": "…" },
      "viewer_port": 8766, "viewer_token": "t1", "viewer_url": "…", "video": true, "busy": "ai" } ],
  "account": { "state": "active" },
  "secrets": { "owner": true, "bypass": false, "pending": { "id": "p1", "name": "PIN_CODE", "device": "a1b2c3d4", "device_name": "iPhone de Ana" } } }
```
Each device has today's snapshot fields. `name` may be `null`; `busy` is `"ai"`, `"person"` or absent. `streaming` = connected and viewable. The top `stage` is `account` while the account is closed.

API: `GET /api/devices` → `{ devices: [{ id, name, udid, mode, host, port }], found: [{ udid, name }], limit }`; `POST /api/devices {udid}`; `PATCH /api/devices/{id} {name}`; `DELETE /api/devices/{id}`; `PUT /api/devices/{id}/connection {mode, host?, port?}`; `POST /api/devices/{id}/pair {host?, port?}`; `POST /api/devices/{id}/activate` and `/restart`. Error codes: `unknown_device`, `limit`, `duplicate`, `bad_name`.
Viewer frame: `<base>/d/{id}/?t=TOKEN`, with `<base>` as in today's `viewerSrc()` (local port, or HTTPS 8443 when remote).
Removed: `/api/connection`, `/api/pair-network`, `/api/activate`, `/api/restart`.

## Steps
1. `lib/agent.svelte.ts`: types and API calls above. `viewerSrc(device)`.
2. `lib/devices.ts` (pure, tested) and a small rune store: the chosen id lives in `localStorage` (per browser, never on the server). If it is gone, take the first. `deviceName(d)` falls back to a translated "iPhone nuevo"; repeated names get the last 4 of the UDID.
3. `lib/view.ts`: `toView` receives the chosen device plus the account. Same stages and texts.
4. `components/DeviceList.svelte`, shown **only with two or more**:
   - Wide: a column left of the viewer. Up to 640 px: a row that scrolls sideways above it. Visible while the viewer is embedded too.
   - Item: name, status dot **and** word (connected, connecting, needs attention, disconnected), "IA" mark when `busy` is `ai`. Ten must fit or scroll.
   - Buttons with `aria-current`, arrow keys, visible focus, targets of 44 px.
5. `routes/+page.svelte`: `{#key id}` around the frame, so switching drops the old page and its video. The `ready` message sends the chosen device's name. `embedded` resets on switch. The header's restart acts on the chosen one.
6. Settings (`Settings.svelte`), new `components/DevicesSection.svelte`: rename, remove (in-page confirmation, never `confirm()`), iPhones found on the cable with "Añadir", a message at 10. Refresh `found` on open and with a button. After adding, choose it: its status card guides trust and Developer Mode.
7. `ConnectionForm.svelte` edits the chosen iPhone and says which. Its pairing needs that iPhone on the cable: say so by name.
8. `SecretRequest.svelte`: "Escribir PIN_CODE en iPhone de Ana", even when another is being viewed. The name comes from the agent: text only, never HTML.
9. Texts in es, en and pt in `lib/i18n.ts`.

## Tests (`bun test`)
Golden `status.json` parses (read it with `readFileSync`) and gives the right view per device; choice falls back when a device disappears; duplicate names; URL local and remote; one device → no list.

## Gate
```bash
cd panel && bun install --frozen-lockfile
bun test & a=$!; bun run check & b=$!; wait $a && wait $b && bun run build
```
Then look at it at 1000 px and 390 px, light and dark, by keyboard, with 1, 2 and 10 devices.
Done: gate passes; with one device the screen is the same as 1.0.2. Commit: `feat(panel): list and switch iPhones`.
Out of scope: thumbnails, several videos, viewer page (03b).
