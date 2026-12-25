# 02a Agent: vitals, tile pictures and tile actions

Unit A. Owned: `rust/**` except `rust/web/**`. Can start before the spike: only `locked` depends on it; leave it `None` until its source is chosen.

## Contract (excerpt)
Status, per iPhone: `ios`, `battery`, `charging`, `locked`, absent when unknown. Setters exist in `agent/state.rs`.

| Route (8765, account open) | Answer |
|---|---|
| `GET /api/devices/{id}/thumb` | `image/jpeg` at most 360 px wide, `x-ares-age: <seconds>`, `no-store`; 204 without one. Answers at once and asks for a new one if older than 20 s |
| `GET /api/devices/{id}/screenshot` | `image/png` full size |
| `POST /api/devices/{id}/lock` `{}` | `{ "ok": true }` |
| `POST …/restart` | also retries at once when `unreachable`, `error` or `reconnecting` |

`GET /d/{id}/info` (8766) → `{ link, busy, ios, battery, charging, locked, auto_unlock, unlock_failed }`.
`x-ares-actor: person` in `/api/secret/type`: the panel; not refused by `person.in_control()`.
Codes: `unknown_device` 404, `not_connected` 503, `ai_busy` 423.

## Steps
1. `viewer/side.rs`: `Ask::Vitals` and `Ask::Thumb`. `run` also reads vitals by itself when connected and every 15 s, only when nothing else is queued. A failure drops this connection, never the session. `ios` is read once.
2. The last vitals live in `session::Kept`, which both servers can reach. `DeviceState` publishes them; on disconnection `locked`, `battery` and `charging` become unknown. `set_auto_unlock` follows the registry in `fleet.rs`, next to `set_name`; the config field itself comes in 02c.
3. `DeviceState::asker()`, like `typist()`: the `asks` sender while a viewer is up.
4. New `agent/thumbs.rs`: one JPEG per iPhone **in memory only**, from `Device::capture()` shrunk with `screen.rs` (take the size as a parameter). One request in flight per iPhone. No capture while the iPhone is locked, while a secret is being typed or an unlock runs. The old picture stays after a disconnection. Erased on removal and when the account closes (next to `approvals.drop_device` and `forget_when_closed`).
5. New `agent/tile_api.rs`: the routes, in a group with `open_only`. `lock` goes through `person().act(None)`, then `Command::Button("lock")`.
6. `restart` in `device_api.rs`: in those three stages, `reconfigure.notify_one()`. Never during the Developer Mode wizard: it would cut a reboot short.
7. Recording mode (`supervisor/replay.rs`): fake vitals (battery 80, 64, 41… by position), a generated picture as thumb and screenshot, and a lock that `Button("lock")` closes. The UI units and QA depend on it.
8. Apply the spike's rule about captures over the network.

## Tests
Thumb: a second request does not start a second capture; none while locked; erased on removal and on account close; 204 first, then a picture. Routes in the `open_only` tables of `tests/api.rs`, and with a remote `Host`. `restart` retries when unreachable and leaves the wizard alone. Unknown vitals are absent from the JSON, not `false`.

## Gate
```bash
cd rust && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```
Done: gate passes; `serve --replay F --devices 3` shows vitals in `/api/status` and serves thumbs. Commit: `feat(agent): report battery and lock state, serve tile pictures`.
Out of scope: activity (02b), unlocking (02c), anything on disk.
