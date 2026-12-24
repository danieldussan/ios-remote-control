# 02c Agent API: devices, control of the lock, secrets per iPhone

Owned: `rust/**` except `rust/web/**` and `rust/src/bin/probe.rs`. Needs 02b.

## Contract (excerpt)
Port 8765, same auth and origin rules, writes `open_only` (`agent/api.rs`, group `control`):

| Route | Body → answer |
|---|---|
| `GET /api/devices` | → `{ "devices": [entry], "found": [{ "udid", "name": string or null }], "limit": 10 }` |
| `POST /api/devices` | `{ "udid" }` → new entry, mode `usb` |
| `PATCH /api/devices/{id}` | `{ "name" }` → entry |
| `DELETE /api/devices/{id}` | → `{ "ok": true }` |
| `PUT /api/devices/{id}/connection` | `{ "mode", "host"?, "port"? }` → entry |
| `POST /api/devices/{id}/pair` | `{ "host"?, "port"? }` → entry |
| `POST /api/devices/{id}/activate`, `/restart` | → `{ "ok": true }` |
| `POST /api/secret/type` | `{ "name", "device"? }`, required with several |

Errors `{ "detail", "code" }`: `unknown_device` 404, `limit` 409, `duplicate` 409, `bad_name` 400 (1 to 64 characters), `device_required` 400, `person_control` 409. Details in Spanish, like the others.
Remove `/api/connection`, `/api/pair-network`, `/api/activate`, `/api/restart`.

Viewer (port 8766):
- `touch`, `key`, `button`, `clipboard` (POST): `x-ares-actor: ai` → the MCP, which holds the lock itself. Otherwise a person: `423 { "code": "ai_busy" }` while an AI holds it.
- `POST /d/{id}/take` `{}` → 204, or 503 if the AI did not let go in 10 s.
- `GET /d/{id}/info` → `{ "link", "busy" }`.

## Steps
1. `src/agent/device_api.rs`: the routes above over `Registry` and `DeviceState`. Move `change()` and its test here from `api.rs`. `found` = `lockdown::attached()` minus registered; the name comes from `detect` when the iPhone already trusts this computer, else `null`.
2. `pair`: keep `isolated` (futures not `Send`) and pair **that entry's** UDID. An unassigned entry answers 409 "conecta el iPhone por USB".
3. Person's turn, in `viewer/http.rs` + `DeviceState`: on input without the `ai` header take `Turn` and keep it until 5 s after the last input. While held, a mere `touch` must not touch the disk (60 per second). A release (`contact: false`, empty `usages`) is never refused: nothing may stay pressed.
4. `take`: `set_person(now + 60 s)`, then wait up to 10 s for the lock. Later input renews `person` when less than 30 s are left.
5. `busy`: every 2 s, for each connected device, if the agent does not hold the lock, try it and let go; taken → `"ai"`. Publish only on change.
6. Secrets (`agent/secret_api.rs`, `approvals.rs`, `state.rs`):
   - Resolve `device` first: absent with several → `device_required`. Never fall back to another iPhone.
   - `approved` and `denied` are keyed by **(secret name, device id)**; `forget(name)` clears every device. `Pending` gains `device` and `device_name`.
   - After the approval and right before typing, check again: same device still registered, account open, no person in control (`person_control`).
   - Removing a device drops its approvals and its waiting request.
   - The bypass stays global. The log line names the device.
7. `remote.rs` does not change: still one panel port and one viewer port.

## Tests (`rust/tests/api.rs` and next to the code)
- CRUD, limit, duplicate, unknown id, bad name; new writes are closed without an active account and refused from another origin.
- Person refused while a child process holds the lock; release accepted; `take` works when the holder lets go, and 503 when not.
- Approving on A does not approve on B; the pending request names the device; removing it refuses the waiter; `person_control` after an approval types nothing.
- Every existing secrets test still passes: values never leave.

## Gate
```bash
(cd panel && bun install --frozen-lockfile && bun run build)   # once per worktree
cd rust && cargo fmt --check
CARGO_TARGET_DIR=target/clippy cargo clippy --all-targets -- -D warnings & a=$!
cargo test & b=$!
wait $a && wait $b
```
Done: gate passes. Commit: `feat(agent): manage iPhones and share control of each one`.
Out of scope: MCP, panel, viewer page.
