# Plan: Ares Connect 2.2.0, weak networks

Spec: [`spec.md`](spec.md) · Contracts: [`contracts.md`](contracts.md) · Status and live checks: [`status.md`](status.md)

**Goal.** See what each connection does, stop causing drops and traffic ourselves, and allow working on a still picture.
**Non-goals.** Statistics on disk, alerts, changing Tailscale, a new video encoder, patching `jktcp`, automatic data saving, a "headless" app.

## What the code says about the measured problems
"Certain" was read in the code. "Likely" needs the numbers of live check L1.

| Finding | Where | Certainty |
|---|---|---|
| With no video, a ping every 15 s must finish in 5 s, but it needs at least 3 round trips (connect, check-in, question). Above ~1.7 s of latency it always fails and drops the whole session. Measured latency: 2.2-4.1 s | `viewer/session.rs` `ping`, `PING_TIMEOUT`; `device/mod.rs` `language` | Certain it fails; likely the main cause of the drops |
| A drop gives the viewer a new token, so the page reloads and "Pause video" is forgotten: the video starts again | `supervisor.rs` `stream`, `web/video.js` | Certain |
| Every video start asks for a full-size **PNG**, only to learn the screen size. Pausing does not cancel it | `web/video.js` `measure` | Certain; likely the 19-32 KB/s while paused and the unexplained 4 MB |
| Any failed JPEG capture, a broken link included, is tried again as PNG, "several times larger" | `device/services.rs` `capture` | Certain |
| Captures have a fixed total time (30 s app, 60 s MCP) even if data is still arriving. The connection is then dropped and opened again | `viewer/side.rs`, `phone.rs` | Certain |
| The MCP opens a third tunnel of its own for captures | `phone.rs` `open` | Certain |
| A missing key picture restarts the video after ~2 s and the session after 10 s, whatever the latency | `session.rs` `KeyWait` | Certain; effect to be measured |
| `jktcp` closes a connection after ~12.6 s without an acknowledgement, not configurable | dependency | Certain; stays as a limit |

Fleet tiles are not behind the paused-video traffic seen in Control: they are only requested while Fleet is on screen.

## Mockup fields that change
| Field | Decision |
|---|---|
| Pérdida (12 %) | **Not shown.** Everything travels inside one TCP connection, which hides losses |
| Toque o tecla (2,6 s) | **Not shown.** The iPhone does not confirm a touch; we would time our own queue. Instead: "Toques y teclas sin enviar", a count |
| Camino · Miami | Shown only if this computer has Tailscale and knows the iPhone. Tailscale's code (`mia`), not a city name |
| Resolución | Shown as "Pantalla", from the last capture; the video itself is padded (1184 × 2576) |
| Latencia | Real: the time to open a connection the app opens anyway. No extra traffic. Every ~15 s |
| Capturas, by type | Real. Video is all the UDP of the tunnel (it includes the sound that iOS always sends and we discard). Captures are all bytes on the capture connection while one runs, failed ones too |
| Not counted | What the MCP does on its own tunnel: lists of apps, home screen, launching, and everything when the app is not connected |

## Units
| Unit | Owns | Tasks, in order |
|---|---|---|
| A agent | `rust/src/**`, `rust/tests/**` | [01](tasks/01-agent-meter.md) meter · [02](tasks/02-agent-stats-api.md) stats route · [04](tasks/04-agent-link.md) drops · [05](tasks/05-agent-captures.md) captures · [06](tasks/06-agent-saver.md) data saving |
| B panel | `panel/**`, `README*.md`, `docs/mcp.md` | [03](tasks/03-panel-stats.md) statistics · [08](tasks/08-panel-saver.md) switch and docs |
| C viewer page | `rust/web/**` and one line of `rust/src/viewer/http.rs` | [07](tasks/07-page-still.md) still picture |

Then [09](tasks/09-release.md): version 2.2.0, by the orchestrator.

## Merge order
01 → 02 → 03 → **L1 live** → 04 → 05 → 06 → 07 and 08 → blind review (high risk: reconnection and input) → **L2 live** → 09.
03 may run next to 04 (no shared files), 07 next to 08. L1 needs the owner; 04 and 05 fix certain faults and do not wait for it. If L1 shows a cause that is not in the table, add a task before L2.

## Risks
- **Reconnecting without closing the viewer** (04): input must never be replayed. The existing `Restart` path already does this and discards the queue; the same path is reused.
- **A longer wait before calling a link dead** means a dead one takes up to ~50 s to notice when nobody watches. Accepted: a false drop costs more.
- **MCP captures through the app** (05): a 1.x app has no `/still`; then the MCP uses its own tunnel as today.
- **Typing the PIN opens the video** for a moment even with data saving on: typing on a lock screen was only proven that way.
- A path that is silent for more than ~12 s will still drop. We recover, we cannot prevent it.

## Questions for the owner
None blocks the start. Default taken: on a phone the "Asistente" tab (still "coming soon") leaves the bottom bar to make room for "Estadísticas"; it stays in search.
