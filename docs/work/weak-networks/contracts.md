# Contracts: weak networks

Landed first by task 01 (types) and 02 (route). Changing one means changing this file and the tasks that copy it.

## `GET /api/devices/{id}/stats?minutes=5|30|60`
In the `control` router (key + active account). Other values: 400 `bad_minutes`. Unknown id: 404 `unknown_device`. Reads memory only: it never makes the iPhone send anything.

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
- `points`: always 60, oldest first, bytes **received from the iPhone** in `step` seconds (5, 30, 60). `null`: the app was not measuring yet. `down`: not connected at some moment of that step.
- Unknown is `null`, never 0: `route`, `path`, `latency_ms`, `connected_at`, `last_contact`, `codec`, `screen`, `typical_ms`, `typical_bytes`.
- `route`: `usb`, `network`, `replay`. `path.kind`: `direct`, `relay`; `relay` is Tailscale's code as is (`mia`), `null` for a peer relay.
- `video.state`: `live`, `idle` (connected, no video), `off` (not connected). `codec`: `hevc`, `h264`.
- `events`: newest first, at most 50. `kind`: `connected` {`link`}, `dropped`, `reconnected` {`seconds`}, `unreachable`, `capture_failed` {`reason`: `stalled` | `link` | `refused`}, `input_lost`. No free text, no names, no addresses.

## Data saving
- `agent.json` entry: `"data_saver": false` (default when absent).
- `PUT /api/devices/{id}/data-saver` body `{"enabled": bool}` → `{"ok":true}`; 400 `bad_body`, 404 `unknown_device`, 500 `write`. In `control` (allowed through remote access).
- `/api/status` card and the viewer's `/info`: `"data_saver": bool`.
- Viewer's `/info` also gets `"screen": [w, h]`, absent until one capture has been read.

## `GET /d/{id}/still` (viewer server, viewer token)
The screen now, as the iPhone encodes it: JPEG, or PNG only if the iPhone refuses JPEG. `Content-Type` says which, `Cache-Control: no-store`.
503: not connected or the link failed. 504: the iPhone stopped sending (stalled). Nothing is kept on disk.
