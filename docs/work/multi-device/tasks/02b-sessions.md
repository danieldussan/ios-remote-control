# 02b Agent sessions: a thread per iPhone, video on demand, one viewer server

Owned: `rust/**` except `rust/web/**` and `rust/src/bin/probe.rs`. Needs 02a (registry, `Which`, `turn.rs`) and `docs/work/multi-device/spike.md`: read its chosen rows first. **If S3 or S6 failed, stop and report.**

## Facts
- The futures of `start_stream`, `input`, `screenshot` are not `Send`: a session cannot be `tokio::spawn`ed. `std::thread` + `Handle::block_on` works (tested with ten replay sessions). Give 8 MiB of stack: Windows overflowed with 1 MiB. Keep the test `the_connection_flow_stays_small`.
- `session::live` always opens video; `announce` publishes `streaming` only after the first key picture. Both change here.
- iOS takes input only once the first key picture has arrived (`phone/input.rs`, `OwnStream::open`), unless S1 says otherwise.
- The page asks for `stream.bin` before `codec`, so a subscriber always comes first.
- A page that gets 401 stays "expired": keep a new token per session, so the panel reloads the frame.

## Steps
1. **State** (`src/agent/state.rs`). Split `Shared`:
   - `Shared` (app): account, secrets, logs, and the combined message for `/api/status` and `/ws`.
   - `DeviceState` (one per entry): snapshot, `typist`, `activate`, `restart`, `reconfigure`, `light`, `pasteboard`. Every change recomposes the combined message.
   - Combined message: the exact shape is `rust/tests/golden/status.json`; assert against it. With one device its fields are also at the top level; with several the top `stage` is `"multiple"`; with a closed account it is `"account"`.
   - Log lines start with the device name, never the UDID.
2. **No globals** (`src/viewer/session.rs`): `LIGHT` and `PASTEBOARD` become `Arc`s owned by `DeviceState`, because they must outlive one `Hub`.
3. **One viewer server** (`src/viewer/mod.rs`, `http.rs`):
   - `Front::bind(port)` once at `serve` start, with today's fallback to a free port. It holds `RwLock<HashMap<id, Arc<App>>>`.
   - `front.open(id, link)` returns today's `Viewer` without its own listener; `close` removes the entry and ends its videos.
   - Same routes at `/d/{id}/...` and at the root. The auth middleware finds the `App` (by path; at the root by cookie token), compares with `same`, and passes it as an `Extension`. A token of one device must not open another.
   - Cookie: `iosrc=TOKEN; Path=/d/{id}/; HttpOnly; SameSite=Strict`. Accept if **any** `iosrc` cookie matches: a 1.x one with `Path=/` may still be sent. A login at the root redirects to `/d/{id}/`.
4. **Video on demand** (`session::live`):
   - Open when the hub has a subscriber, a command waits, or `Held` is not empty.
   - Close 3 s after the last subscriber and 10 s after the last command, and only if `Held` is empty.
   - Idle: wait for a subscriber (a `Notify` in `Hub`), a command, `stop`, or a ping every 15 s (`device.language()`, 5 s limit; use the interval from the spike). A failed ping ends the session, so the caller reconnects.
   - A command that finds it closed opens, waits for the first key picture (15 s limit), then is applied. The one that opened it is not discarded; those queued during a *reconnection* still are.
   - Choose pure functions for "should it be open" and test them.
   - If S1 landed: commands use `Input` without opening (`const INPUT_NEEDS_STREAM: bool = false`).
5. **Supervisor** (`src/agent/supervisor.rs`): takes its entry id, `DeviceState` and `Front`. Publish `streaming` as soon as the device is connected, the image mounted and the viewer open; set `video` when pictures start and stop. In `usb()`, after `ensure_ready`, call `registry.claim(..)`. The file is 613 lines: move `replay` and the tests' helpers out if it grows.
6. **`src/agent/fleet.rs`**: starts a thread per entry, follows `registry.changed` (added → start; removed → stop and join; connection edited → `reconfigure` of that one only). A panic in a thread becomes stage `error` for that device. On shutdown it stops all **at once** and joins within today's `SHUTDOWN_TIMEOUT` (1.9 s total).
7. `agent::serve` uses the fleet. `--devices N` (only with `--replay`, 1..=10) serves N fake iPhones without touching `agent.json`.

## Tests
- Golden status, with one and with two devices.
- Two devices: one's token gets 401 on the other's path; both cookies in one request work; the 1.x root path works.
- No subscriber → closed; subscriber → open; leaves → closes after the grace; `Held` keeps it open.
- Fleet with replay: ten start, one is removed, nine keep serving, shutdown under 1.9 s.
- Update `only_leaving_active_ends_the_stream_and_frees_the_viewer_port`: a closed account now means 401, not a closed port.

## Gate
```bash
(cd panel && bun install --frozen-lockfile && bun run build)   # once per worktree
cd rust && cargo fmt --check
CARGO_TARGET_DIR=target/clippy cargo clippy --all-targets -- -D warnings & a=$!
cargo test & b=$!
wait $a && wait $b
```
Done: gate passes; `serve --replay FILE --devices 3` lists three; opening one viewer sets `video` only there. Commit: `feat(agent): run several iPhones, with video only for the viewed one`.
Out of scope: routes to add or remove, person/AI refusal, MCP.
