# Contracts

## 1. `agent.json`
```json
{
  "viewer_port": 8766,
  "devices": [
    { "id": "a1b2c3d4", "name": "iPhone de Ana", "udid": "0000-A", "mode": "auto", "host": "100.1.1.1", "port": 49152 },
    { "id": "e5f60718", "name": null, "udid": null, "mode": "usb", "host": null, "port": 49152 }
  ],
  "mode": "auto", "host": "100.1.1.1", "port": 49152, "udid": "0000-A", "name": "iPhone de Ana"
}
```
- `id`: 8 lowercase hex, random, never changes. Not derived from the UDID.
- `udid: null` = **unassigned**: takes the first iPhone on the cable that no other entry has, then keeps its UDID and name. At most one. `devices` is never empty: the default, and what is left after removing the last, is one unassigned entry.
- 1..=10 entries, unique `id` and `udid`.
- The top-level `mode/host/port/udid/name` mirror `devices[0]` on every save, for 1.x readers. When `devices` exists they are ignored on load.
- Migration: no `devices` → one entry built from the top-level fields, with a new id, saved once at `serve` start. The previous file is kept as `agent.v1.json`.
- A file that exists but does not parse is renamed to `agent.bad.json` before the defaults are written.
- An existing `agent.v1.json` is never overwritten.
- A 1.x file in `usb` mode is read without its `udid` (unassigned): 1.x used whichever iPhone was cabled.
- Only `serve` writes. The MCP only reads; with a file not migrated yet it uses the id `default`.
- The MCP takes the defaults only for a file that never existed. Broken, unreadable or gone (it saw it before, or `agent.v1.json`/`agent.bad.json` is there) is an error. It also refuses an id that a running 2.0 app does not list.

## 2. State: `GET /api/status` and every `/ws` message
This is `rust/tests/golden/status.json`; both sides test against it.
```json
{
  "stage": "multiple",
  "devices": [
    { "id": "a1b2c3d4", "name": "iPhone de Ana", "stage": "streaming", "mode": "usb",
      "device": { "name": "iPhone de Ana", "model": "iPhone17,1", "ios": "27.2", "udid": "0000-A" },
      "viewer_port": 8766, "viewer_token": "t1", "viewer_url": "http://127.0.0.1:8766/d/a1b2c3d4/?t=t1",
      "video": true, "busy": "ai" },
    { "id": "e5f60718", "name": null, "stage": "devmode", "state": "no_device", "detail": "", "video": false }
  ],
  "account": { "state": "active" },
  "secrets": { "owner": true, "bypass": false,
    "pending": { "id": "p1", "name": "PIN_CODE", "device": "a1b2c3d4", "device_name": "iPhone de Ana" } }
}
```
- Each entry has the 1.x snapshot fields plus `id`, `name`, `video`, `busy`. Absent optional fields are omitted, except `name`, which may be `null`.
- `stage: "streaming"` now means **connected, the viewer can be opened**. `video` says whether pictures flow.
- `busy`: `"ai"`, `"person"` or absent.
- With exactly one device, its 1.x fields are also at the top level. With several, the top `stage` is `"multiple"` and the rest is absent, so a 1.x MCP does not pick a wrong iPhone.
- The top `stage` is `"account"` while the account is closed, as now.

## 3. HTTP API (agent, port 8765)
Same auth and origin rules. All writes are `open_only`.

| Route | Body → answer |
|---|---|
| `GET /api/devices` | → `{ "devices": [Config entry + `paired`], "found": [{ "udid", "name": string or null }], "limit": 10 }`; `found` = on the cable and not registered |
| `POST /api/devices` | `{ "udid" }` → the new entry, mode `usb` |
| `PATCH /api/devices/{id}` | `{ "name" }` → entry |
| `DELETE /api/devices/{id}` | → `{ "ok": true }`; the pairing record stays on disk |
| `PUT /api/devices/{id}/connection` | `{ "mode", "host"?, "port"? }` → entry |
| `POST /api/devices/{id}/pair` | `{ "host"?, "port"? }` → entry |
| `POST /api/devices/{id}/activate` and `/restart` | → `{ "ok": true }` |
| `POST /api/secret/type` | `{ "name", "device"? }`; `device` is required with several |

`POST /api/secret/type` answers `"pasted": true` when the value went through the pasteboard and may not have landed.

`POST /api/secret/type`: the header `x-ares-actor: ai` says the caller holds the iPhone's lock. Without it the agent takes the lock until the value is typed, or answers `ai_busy`. `take` while the approval waits withdraws the request (`person_control`).

Every entry answered by these routes adds `paired`: a usable pairing record of its `udid` is on disk. It is not stored in `agent.json`.

Errors are `{ "detail", "code" }`: `unknown_device` 404, `limit` 409, `duplicate` 409, `bad_name` 400 (name: 1 to 64 characters), `device_required` 400, `person_control` 409, `ai_busy` 423.
Removed: `/api/connection`, `/api/pair-network`, `/api/activate`, `/api/restart` (only the panel used them, and it ships inside the agent).

## 4. Viewer (port 8766)
- Everything of 1.x under `/d/{id}/`. `GET /d/{id}/?t=TOKEN` sets `iosrc=TOKEN; Path=/d/{id}/` and redirects to `/d/{id}/`.
- The 1.x paths at the root still work: the cookie token says which iPhone.
- Input routes (`touch`, `key`, `button`, `clipboard` POST): the header `x-ares-actor: ai` marks the MCP, which already holds the lock. Anything else is a person, and gets `423 { "code": "ai_busy" }` while an AI holds it.
- `POST /d/{id}/take` `{}` → 204: the person takes control. 503 if the AI did not let go in 10 s.
- `GET /d/{id}/info` → `{ "link", "busy" }`.

## 5. Lock (folder `locks/` next to `agent.json`)
- `<id>.lock`: whoever holds the exclusive OS lock acts. AI: from its first action until 30 s after its last, or process exit; never released during an action. Person (held by the agent): until 5 s after the last input. The 5 s do not start while a contact or key is down, until the last video viewer disconnects or 60 s pass without input.
- `<id>.person`: unix milliseconds. While in the future, an AI must release and refuse. Written by `take` (now + 60 s), renewed by later input.
- An AI waits up to 3 s for the lock before failing.

## 6. MCP
- `device: string` (optional) in every tool except `list_secrets` and `list_devices`: an id, or a name (ignoring case) that only one iPhone has.
- New `list_devices` (read only) → `[{ "id", "name", "connected", "busy" }]`.
- Coordinates belong to the last screenshot **of that device**.
