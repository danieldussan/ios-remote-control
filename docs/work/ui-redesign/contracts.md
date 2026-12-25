# Contracts

Landed first by `tasks/00-foundation.md`. Everything in `../multi-device/contracts.md` stays; this only adds.

## 1. Status: each entry of `devices[]` in `/api/status` and `/ws`
```json
"model": "iPhone17,1", "unlock_supported": true,
"ios": "27.2.1", "battery": 80, "charging": true, "locked": false,
"auto_unlock": true, "unlock_failed": false, "last_activity": 1766600000000
```
- `model` (`ProductType`; `iPad…` = an iPad) and `unlock_supported` (false: an iPad whose lock screen is not handled): absent when unknown, kept after a disconnect.
- `ios`, `battery` (0-100), `charging`, `locked`, `last_activity` (unix ms): absent when unknown. **Absent `locked` is not "unlocked".**
- `auto_unlock` and `unlock_failed`: always present. `unlock_failed` = the PIN was typed for this lock and did not open it.
- `ios` is needed here because `device.ios` is empty over the network.
- They are not mirrored at the top level.

## 2. HTTP API (agent, 8765)
Same auth and origin rules. `open` = account active, `local` = only from this computer.

| Route | Guard | Body → answer |
|---|---|---|
| `GET /api/devices/{id}/thumb` | open | → `image/jpeg`, at most 360 px wide, `x-ares-age: <seconds>`, `no-store`. 204 if there is none. Answers at once with what it has, and asks for a new one when it is older than 20 s |
| `GET /api/devices/{id}/screenshot` | open | → `image/png`, full size |
| `POST /api/devices/{id}/lock` | open | `{}` → `{ "ok": true }` |
| `GET /api/devices/{id}/activity` | open | → `{ "entries": [Entry] }`, newest first, at most 200 |
| `POST /api/devices/{id}/activity` | open, `x-ares-actor: ai` | `{ "kind": "app_opened", "app": string ≤ 64 }` or `{ "kind": "apps_moved" }` |
| `POST /api/devices/{id}/unlock` | open | `{}` → `{ "was_locked": bool }`: the iPhone is unlocked now |
| `PUT /api/devices/{id}/unlock` | open + local | `{ "enabled": true, "pin": "1234" }` or `{ "enabled": false }` → `{ "ok": true }` |

- `restart` also wakes an iPhone that is `unreachable`, `error` or `reconnecting`: it retries at once.
- `x-ares-actor: ai` = the caller holds the iPhone's lock. `x-ares-actor: person` (new, also in `/api/secret/type`) = the panel: not refused because a person is in control. Absent = as today.
- `GET /api/devices` entries add `auto_unlock`.

Error codes: `unknown_device` 404, `not_connected` 503, `ai_busy` 423, `person_control` 409, `bad_pin` 400 (4 or 6 digits), `key_store` 500. For unlock also: `locked` 409 (option off), `unlock_failed` 409 (typed once, did not open), `no_keypad` 502 (nothing was typed), `lock_unknown` 503, `unsupported_model` 409 (also for `PUT` with `enabled: true`).

`GET /api/settings` → `{ "keep_activity": false }`; `PUT /api/settings` with that body, only from the computer that runs the app (403 otherwise). Keeps the activity log on disk.

## 3. Activity `Entry`
```json
{ "at": 1766600000000, "kind": "used", "by": "ai", "count": 12 }
```
| `kind` | Other fields |
|---|---|
| `used`, `text` | `by`: `ai` or `person` |
| `app_opened` | `by`, `app` (name, or bundle id) |
| `apps_moved`, `took_control`, `locked` | `by` |
| `secret` | `name`, `outcome`: `ok` or an error code |
| `unlocked`, `unlock_failed` | `by` |
| `connected` | `link`: `usb`, `network`, `replay` |
| `disconnected` | none |

Repeated within 5 minutes and equal but for `at` and `count`: one entry, `count` grows, `at` moves. There is no free text field. The UI shows `app` and `name` as text, never HTML.

## 4. Viewer (8766)
- `GET /d/{id}/info` → `{ "link", "busy", "ios", "battery", "charging", "locked", "auto_unlock", "unlock_failed" }`, same meaning as §1.
- `GET /d/{id}/activity` → as §2.
- Served files: today's, plus `/tokens.css`, `/tabs.js`, `/states.js`, `/activity.js`, `/fonts/*.woff2`.

## 5. Messages between panel and viewer (`postMessage`)
Nothing secret goes through them. Each side checks `source`.

| From | Message | Effect |
|---|---|---|
| panel | `{ iosrc: "device", name }` | title (exists) |
| viewer | `{ iosrc: "ready" }` | exists |
| viewer | `{ iosrc: "settings" }` | opens Ajustes at this iPhone |
| viewer | `{ iosrc: "palette" }` | opens Buscar |
| viewer | `{ iosrc: "secret" }` | opens "Escribir un secreto" |
| viewer | `{ iosrc: "unlock" }` | the panel calls `POST …/unlock` |

`{ iosrc: "ai" }` is removed: "Conectar tu IA" is now in Ajustes.

## 6. Files shared by panel and viewer
- `panel/src/lib/tokens.css`: only `:root` variables. The viewer serves the same file.
- `panel/static/fonts/`: Schibsted Grotesk (variable) and IBM Plex Mono 400/500, latin and latin-ext, with their OFL texts. One copy, about 125 KB.

Token names: `--bg --panel --panel-2 --line --fg --fg-2 --sig --sig-fg --sig-soft --ai --ok --warn --err --out --font --mono`, values from the mockup with `light-dark()`.
