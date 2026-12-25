# Contracts: weak networks

Statistics and `/still`: landed (01, 02, 05). Video levels: 12 and 14. Changing one means changing this file and the tasks that copy it.

## `GET /api/devices/{id}/stats?minutes=5|30|60`
In the `control` router (key + active account). Other values: 400 `bad_minutes`. Unknown id: 404 `unknown_device`. Reads memory only: it never makes the iPhone send anything.

```json
{
  "now": 1766689080000, "minutes": 5, "step": 5,
  "points": [ null, { "video": 0, "captures": 184320, "rest": 2100, "down": false } ],
  "link": { "route": "network", "path": { "kind": "relay", "relay": "mia" },
            "latency_ms": 2410, "connected_at": 1766689032000, "last_contact": 1766689070000 },
  "video": { "state": "live", "fps": 58, "codec": "hevc", "screen": [1170, 2532],
             "level": "light", "auto": true, "lag_ms": 420 },
  "captures": { "typical_ms": 8200, "typical_bytes": 184320, "failed": 3, "total": 5 },
  "inputs": { "lost": 0 },
  "events": [ { "at": 1766689000000, "kind": "reconnected", "seconds": 9 } ]
}
```
- `points`: always 60, oldest first, bytes **received from the iPhone** in `step` seconds (5, 30, 60). `null`: the app was not measuring yet. `down`: not connected at some moment of that step.
- Unknown is `null`, never 0: `route`, `path`, `latency_ms`, `connected_at`, `last_contact`, `codec`, `screen`, `typical_ms`, `typical_bytes`, `lag_ms`.
- `route`: `usb`, `network`, `replay`. `path.kind`: `direct`, `relay`; `relay` is Tailscale's code as is (`mia`), `null` for a peer relay.
- `video.state`: `live`, `idle` (connected, no video), `off` (not connected). `codec`: `hevc`, `h264`.
- `events`: newest first, at most 50. `kind`: `connected` {`link`}, `dropped`, `reconnected` {`seconds`}, `unreachable`, `capture_failed` {`reason`: `stalled` | `link` | `refused`}, `input_lost`. No free text, no names, no addresses.

## Video levels
- `level`: `normal`, `light`, `fast`, `ultra`, each lighter than the one before. Ceilings: none, 600, 300, 150 kb/s, **provisional until L3**, which may also remove a level.
- `POST /d/{id}/quality` (viewer server, viewer token) `{"level": "auto" | one of them}` → 204; anything else 400. Replaces `{"light": bool}`. `auto` from task 14.
- The level belongs to the iPhone, which sends one video to everyone. It changes without dropping the connection. The agent keeps it in memory; each page remembers its own choice and sends it when it opens.
- Viewer's `/info` and `video` in `/stats`: `level`, the one in use now, and `auto`, whether the agent chooses it. They replace `video.light`. Default: `auto` from task 14, `normal` before.
- `video.lag_ms` (task 14): time to open a port inside the video's own tunnel, behind what is queued. `null` with no live video or no sample in 10 s.
- `/info` also has `"screen": [w, h]`, absent until one capture has been read.

## Removed by task 10 (never released)
`data_saver` in `agent.json`, `/api/status` and `/info`, and `PUT /api/devices/{id}/data-saver`.

## `GET /d/{id}/still` (viewer server, viewer token)
The screen now, as the iPhone encodes it: JPEG, or PNG only if the iPhone refuses JPEG. `Content-Type` says which, `Cache-Control: no-store`.
503: not connected or the link failed. 504: the iPhone stopped sending (stalled). Nothing is kept on disk.
Used by the MCP for its screenshots, and by the page once per iPhone for the screen size. Measured: up to 6.2 MB.
