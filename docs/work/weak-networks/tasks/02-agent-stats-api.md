# 02 Agent: the statistics route

**Goal.** `GET /api/devices/{id}/stats?minutes=5|30|60`, from what task 01 keeps in `kept.stats()`.
**Owns.** `rust/src/**`, `rust/tests/**`. **Needs.** 01. **Not here:** the panel (03).

## Contract (copied from `contracts.md`)
```json
{
  "now": 1766689080000, "minutes": 5, "step": 5,
  "points": [ null, { "video": 0, "captures": 184320, "rest": 2100, "down": false } ],
  "link": { "route": "network", "path": { "kind": "relay", "relay": "mia" },
            "latency_ms": 2410, "connected_at": 1766689032000, "last_contact": 1766689070000 },
  "video": { "state": "live", "fps": 58, "codec": "hevc", "screen": [1170, 2532], "light": false },
  "captures": { "typical_ms": 8200, "typical_bytes": 184320, "failed": 3, "total": 5 },
  "inputs": { "lost": 0 },
  "events": [ { "at": 1766689000000, "kind": "reconnected", "seconds": 9 } ]
}
```
- `points`: always 60, oldest first, bytes in `step` seconds (5, 30, 60). `null`: not measuring yet. `down`: not connected at some moment of the step.
- Unknown is `null`, never 0. `typical_*`: median of the last 20 good captures.
- `route`: `usb` | `network` | `replay`. `path.kind`: `direct` | `relay`; `relay`: Tailscale's code, `null` for a peer relay. `video.state`: `live` | `idle` | `off`. `codec`: `hevc` (`hev1…`) | `h264` (`avc1…`).
- Events, newest first, at most 50: `connected` {`link`}, `dropped`, `reconnected` {`seconds`}, `unreachable`, `capture_failed` {`reason`: `stalled` | `link` | `refused`}, `input_lost`.
- 400 `bad_minutes`, 404 `unknown_device`.

## Steps
1. `stats.rs`: `Stats::report(minutes, now) -> Report` (serde), a pure function; add up samples into 60 points.
2. New `agent/stats_api.rs`: the handler. Registered id without a session yet: the same shape, all unknown, `state: "off"`. Use `refused` from `device_api.rs`. Codec from the open `Hub`: add a small getter to `DeviceState` next to `watch_screen`. `light` from `Kept`.
3. `agent/api.rs`: the route in the `control` router (needs the key and an active account).
4. Tailscale path, `agent/remote.rs`: `path_to(host) -> Option<Path>` and a pure `parse_path(status, host)`. Match `host` with `TailscaleIPs`, `DNSName` (no final dot, or its first label) or `HostName`. `CurAddr` not empty → direct; else `PeerRelay` not empty → relay without a code; else `Relay` → that code; not `Active` → `None`. Checked with Tailscale 1.106.6: over the relay, `CurAddr` is empty and `Relay` is `mia`. `Relay` is also filled on a direct path, so test `CurAddr` first.
   - Only when the route is `network`. Keep the answer 30 s per iPhone. Without Tailscale: `null`, and no error in the log.
   - Windows: `tailscale()` now runs often, so give the command `creation_flags(0x08000000)` (no console window), as `desktop/src-tauri/src/agent.rs` does.
5. The report never has the host, the UDID, a name, the viewer token or an error text. It is built from enums and numbers only: keep it that way.

## Tests
- `rust/tests/api.rs`: 401 without a key, refused with the account closed (add the route to the lists of the existing tests), 400 and 404, 60 points for each period.
- One test puts a host, a UDID, a name and a secret in the app and checks that none is in the answer.
- `parse_path`: direct, relay, peer relay, inactive, unknown host.
- `report`: 30 and 60 minutes add up to the same bytes as the samples.

## Done
`cd rust && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
Commit: `feat(agent): serve the statistics of each iPhone`
