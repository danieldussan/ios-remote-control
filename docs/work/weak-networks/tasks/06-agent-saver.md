# 06 Agent: data saving, the setting

**Goal.** One remembered switch per iPhone, off by default. With it on, the agent takes no picture by itself.
**Owns.** `rust/src/**`, `rust/tests/**`. **Needs.** 05. **Not here:** the page (07), the switch on screen (08).

## Contract
- `agent.json` entry: `"data_saver": false`, the default when absent.
- `PUT /api/devices/{id}/data-saver` with `{"enabled": bool}` → `{"ok":true}`; 400 `bad_body`, 404 `unknown_device`, 500 `write`. In the `control` router: it needs the key and an active account, and works through remote access.
- `/api/status` card and the viewer's `/info`: `"data_saver": bool`.

## Steps
Follow `complete_prompts`, which is the same kind of setting: `rg -n complete_prompts rust/src rust/tests`.
1. `config.rs`: `Entry.data_saver`. An older `agent.json` loads, and saving keeps it.
2. `registry.rs`: `set_data_saver(id, on)`. `fleet.rs` `connection()` must **not** include it: changing it does not reconnect.
3. `agent/state.rs`: in `Card` and in `session::Reported` (so `/info` has it), with `set_data_saver`; `fleet.rs` applies it at start and on changes.
4. The route, in `device_api.rs`.
5. `agent/thumbs.rs` `get()`: with it on, return the picture there is and never ask for a new one.
6. The agent does not refuse the video to a page: a person may still ask to see it, and unlocking opens it for a moment (`watch_screen`). The page is what decides (07).
7. Vitals keep their 15 s: they are small and also measure the latency.
8. The MCP does not change. Check that nothing in `mcp.rs` or `phone/` reads the setting.

## Tests
- `config.rs`: absent is off, and it survives a round trip.
- `thumbs.rs`: with it on nothing is asked and the old picture is still served; off again, it asks.
- `tests/api.rs`: the route, its errors, the closed account; the status and `/info` say it; the iPhone does not reconnect.
- `tests/golden/status.json` and its test.

## Done
`cd rust && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
Commit: `feat(agent): remember data saving for each iPhone`
