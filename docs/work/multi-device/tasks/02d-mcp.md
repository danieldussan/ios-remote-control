# 02d MCP: which iPhone, and one actor at a time

Owned: `rust/**` except `rust/web/**` and `rust/src/bin/probe.rs`. Needs 02c.

## Contract (excerpt)
- `device: string` (optional) in every tool except `list_secrets` and `list_devices`: an id, or a name (ignoring case) that only one iPhone has. One iPhone registered: may be left out. Several and none given: tool error that lists `name (id)`; nothing is touched.
- New `list_devices` (read only): `[{ "id", "name", "connected", "busy" }]`. From `/api/status` when the app runs; else from `agent.json`, with `connected` and `busy` as `null`.
- Coordinates belong to the last screenshot of that device.
- Lock: `AiTurns` in `src/turn.rs` (02a).

## Today
`phone.rs` has one `Phone` with one tunnel; `usb_present()` accepts any iPhone and `Target::Usb { udid: None }` the first one. `viewer_client.rs` reads the top-level `stage/viewer_port/viewer_token`. `mcp.rs` keeps one `size`. Each MCP client runs its own process.

## Steps
1. `Phone` gets its entry id. `target()` reads that entry: USB by UDID (an unassigned one keeps today's behaviour), and `Auto` looks for **that** UDID on the cable.
2. `src/phones.rs`: `Phones::get(Option<&str>) -> Result<Arc<Phone>>`, a map id → `Phone`, reading `Config` on each call. Drop phones whose entry is gone. `close()` closes all.
3. `viewer_client.rs`: `Viewer::find(url, key, id)` picks the entry in `devices[]` with `stage == "streaming"`; without `devices` (a 1.x app) use the top level only if one iPhone is registered here. Post to `/d/{id}/...` with `x-ares-actor: ai`. Raise its 5 s limit to 25 s for input: the agent may have to open the stream first.
4. `mcp.rs`: `device` in the parameter structs (tools without one get a struct). `size` becomes a map by id. A tool resolves the device **once** and uses that same `Phone` to the end. `reply` hides every registered UDID, not just one.
5. Lock: `tap, swipe, type_text, type_secret, press_key, press_button, launch_app, move_to_folder` run inside `AiTurns::begin(id)`. Reading tools do not. Put it in one helper next to `run` so a new tool cannot forget it. Messages:
   - held by another: "otro asistente o la persona está usando <nombre>; inténtalo más tarde o usa otro iPhone"
   - person in control: "la persona tomó el control de <nombre>; no sigas hasta que te lo pida"
6. `phone/secret.rs`: send `device`. `move_to_folder`: the backup becomes `home-layout-backup-<id>.plist`, so one iPhone does not overwrite another's.
7. `INSTRUCTIONS`: add "Con varios iPhones, usa list_devices y pasa device en cada llamada; no cambies de iPhone sin que te lo pidan." Update `tests/golden/tools.json` to match.

## Tests
- `tests/mcp.rs`: golden tools; two devices without `device` is an error naming both; unknown and ambiguous names; a tap on B after a screenshot of A only is an error; signed out still wins over the rest.
- `tests/phone.rs`: the fake app has two devices and input for B reaches `/d/B/` with the header; a 1.x status still works with one.
- Two MCP processes: same device → the second is refused; different devices → both work.

## Gate
```bash
(cd panel && bun install --frozen-lockfile && bun run build)   # once per worktree
cd rust && cargo fmt --check
CARGO_TARGET_DIR=target/clippy cargo clippy --all-targets -- -D warnings & a=$!
cargo test & b=$!
wait $a && wait $b
```
Done: gate passes. Commit: `feat(mcp): choose the iPhone and take turns`.
Out of scope: docs (unit 3), acting on several iPhones in one call.
