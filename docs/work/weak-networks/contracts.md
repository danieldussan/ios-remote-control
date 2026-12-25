# Contracts: weak networks

Statistics and `/still`: landed (01, 02, 05). Video levels: 12 and 14. Light captures: 16 to 18. Changing one means changing this file and the tasks that copy it.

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
- From 17, a light capture counts in `captures` with the bytes of its key picture, but in `points` its traffic is `video`, because it is.
- `route`: `usb`, `network`, `replay`. `path.kind`: `direct`, `relay`; `relay` is Tailscale's code as is (`mia`), `null` for a peer relay.
- `video.state`: `live`, `idle` (connected, no video), `off` (not connected). `codec`: `hevc`, `h264`.
- `events`: newest first, at most 50. `kind`: `connected` {`link`}, `dropped`, `reconnected` {`seconds`}, `unreachable`, `capture_failed` {`reason`: `stalled` | `link` | `refused`}, `input_lost`. No free text, no names, no addresses.

## Video levels
- `level`: `normal` or `light`. Ceilings: none and 600 kb/s. L3 removed `fast` and `ultra`: a moving screen does not go under about 800 kb/s.
- `POST /d/{id}/quality` (viewer server, viewer token) `{"level": "auto" | one of them}` → 204; anything else 400. Replaces `{"light": bool}`. 
- The level belongs to the iPhone, which sends one video to everyone. It changes without dropping the connection. The agent keeps it in memory; each page remembers its own choice and sends it when it opens.
- Viewer's `/info` and `video` in `/stats`: `level`, the one in use now, and `auto`, whether the agent chooses it. They replace `video.light`. Default: automatic, starting at `normal`.
- `video.lag_ms`: time to open a port inside the video's own tunnel, behind what is queued. Only automatic measures it: `null` with a level chosen, with no live video or with no sample in 10 s.
- Automatic: queue = sample − the lowest round trip of the connection (kept when a person chooses a level, fed also by the connection without video, forgotten on reconnecting). Down at 450 ms three samples in a row or 2 s two in a row; up after 60 s under 150 ms, doubling up to 10 min when it goes down again at once.
- `/info` also has `"screen": [w, h]`, absent until one capture has been read.

## Removed by task 10 (never released)
`data_saver` in `agent.json`, `/api/status` and `/info`, and `PUT /api/devices/{id}/data-saver`.

## `GET /d/{id}/still` (viewer server, viewer token)
The screen now. Until 17: as the iPhone encodes it. Measured: a PNG of up to 6.2 MB, also when JPEG is asked. From 17: a JPEG at the size of the screen, from a key picture of the video, if the open app can decode it and the screen size is known; otherwise as before. A decoded picture that is black all over (no channel above 8) also means as before: some HEVC stacks answer black with no error. Same for Fleet thumbnails. `?full=1`: always as before. `Content-Type` says which, `Cache-Control: no-store`.
503: not connected or the link failed. 504: the iPhone stopped sending (stalled). Nothing is kept on disk.
Used by the MCP for its screenshots, and by the page once per iPhone for the screen size.

## One key picture (16, inside the agent)
`Hub::key_picture(&self, hevc: bool) -> oneshot::Receiver<KeyPicture { codec: String, annexb: Bytes }>`. Dropped sender: there is none. Only a key picture the iPhone sent **after** the request counts. It never restarts the stream, nor changes the codec, of somebody watching, and a failure does not end the session.

## `GET /ws/decoder` (agent's server; 17 and 18)
Access key, same origin, this computer only. An open socket means "I can decode". One picture at a time.
1. Panel → agent, once, text: `{"hevc": bool}`. H.264 is taken for granted.
2. Agent → panel, binary, big endian: `u32 id | u16 width | u16 height | u8 n | n bytes of codec | Annex-B`. 0 and 0: screen unknown.
3. Panel → agent, binary: `u32 id | JPEG`, cropped to that screen. Only the id: it cannot decode.

The agent closes it after "I cannot" or 5 s of silence. At most 16 MB back. Used by `/still` and the Fleet thumbnails; the PNG a person saves does not change.
