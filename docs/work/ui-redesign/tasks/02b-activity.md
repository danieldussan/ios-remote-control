# 02b Agent: activity log

Unit A, after 02a. Owned: `rust/**` except `rust/web/**`.

## Contract (excerpt)
`GET /api/devices/{id}/activity` (8765, account open) and `GET /d/{id}/activity` (8766) → `{ "entries": [ { "at", "kind", "count", … } ] }`, newest first, at most 200.

| `kind` | Other fields |
|---|---|
| `used`, `text` | `by`: `ai` or `person` |
| `app_opened` | `by`, `app` |
| `apps_moved`, `took_control`, `locked` | `by` |
| `secret` | `name`, `outcome` (`ok` or an error code) |
| `unlocked`, `unlock_failed` | `by` |
| `connected` | `link` |
| `disconnected` | none |

Equal but for `at` and `count` within 5 minutes: one entry, `count` grows, `at` moves.
`POST /api/devices/{id}/activity`, account open, only with `x-ares-actor: ai`: `{ "kind": "app_opened", "app": string ≤ 64 }` or `{ "kind": "apps_moved" }`; anything else is 400.
`last_activity` in the status = `at` of the newest entry of `used`, `text`, `app_opened`, `apps_moved`, `secret` or `unlocked`.

## Privacy, by construction
`Entry` is an enum with those fields and no free text: a caller cannot pass typed text, clipboard, coordinates, keys or an error message. Memory by default; erased on removal and account close, and on exit when not kept.

## Keeping it (opt-in)
`GET /api/settings` → `{ "keep_activity": bool }`; `PUT /api/settings` with the same body, loopback callers of the computer only (as setting the PIN). Stored in `agent.json`, default `false`. When on, each iPhone's entries are written to `activity/<id>.json` beside `agent.json` with `config::write_private`, at most every 5 s and on exit, the same 200-entry cap; read at start. Turning it off, removing the iPhone or closing the account deletes the files. A file that does not parse is deleted. Tests: round trip; off by default writes nothing; each deletion. `Shared::log` stays as it is.

## Steps
1. New `rust/src/activity.rs`: `Kind`, `Entry`, `Activity` (a `Mutex<VecDeque>`, 200), `add(kind, now)` with the merging, `list()`, `clear()`. Pure and tested with a given clock.
2. Kept in `session::Kept`, like `person`: it survives reconnections and both servers reach it.
3. Where to record:
   - `viewer/http.rs` `input()`, only after the iPhone took it: clipboard → `text`; lock button → `locked`; the rest → `used`. Actor from the header. Releases do not count.
   - `take` → `took_control`.
   - `secret_api.rs`, where it already logs `clave {name}: {outcome}`.
   - `supervisor.rs`: `connected` when the viewer opens, `disconnected` when the session ends.
   - `tile_api.rs` lock → `locked` by `person`.
4. `last_activity`: publish at most every 5 s, so that a drag does not flood `/ws`.
5. MCP: after `launch_app` and `move_to_folder` succeed, post the entry with the existing `ask_app` (`phone/secret.rs`; move it to `phone/app.rs`). Limit 2 s; a failure is ignored. `app` = the name from the last `list_apps` of that iPhone, else the bundle id.
6. `list_devices` adds `locked` (`true`, `false` or `null`). Update its description and `tests/golden/tools.json`.
7. Recording mode: a few invented entries.

## Tests
Merging and its 5 minute limit; the 200 cap; a pasted text, a key and a secret's value never appear in the serialized log; the POST refuses unknown kinds, long names and callers without the header; both routes give the same; erased on removal and account close.

## Gate
```bash
cd rust && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```
Done: gate passes. Commit: `feat(agent): keep an activity log per iPhone`.
Out of scope: search, export.
