# 03 Panel: the statistics screen

**Goal.** The approved mockup `docs/work/weak-networks/mockups/01-estadisticas.html`, with real numbers. Open it first: layout, colors and texts come from there. Its state switcher and its numbers are mockup only.
**Owns.** `panel/**`. **Needs.** The contract; 02 to see it live. **Not here:** the data-saving switch (08).
Skills: `ds-ui-stack`, `ds-ux-polish`, `dataviz`.

## Data
`GET /api/devices/{id}/stats?minutes=5|30|60`:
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
60 points, bytes per `step` seconds, oldest first; `null` = not measured yet, `down` = cut. Any `link`, `codec`, `screen` or `typical_*` value may be `null` = unknown → "—". `route`: usb, network, replay. `path.kind`: direct, relay. `video.state`: live, idle, off. Event kinds: `connected` {link}, `dropped`, `reconnected` {seconds}, `unreachable`, `capture_failed` {reason: stalled, link, refused}, `input_lost`.

## Differences from the mockup (decided, do not add them back)
- No "Pérdida" row, no "Toque o tecla" time. In its place: "Toques y teclas sin enviar", a count.
- "Resolución" is called "Pantalla". "Camino" is a row only when `path` is known: "Directo", "Por intermediario · mia", "Por intermediario".
- Last line: "Las cifras se guardan solo mientras la app está abierta. No incluyen lo que tu IA hace por su propia conexión, como listar o abrir apps."

## Steps
1. `lib/nav.ts`: view `estadisticas` after `secretos`. TypeScript then asks for it in `NavButtons.svelte` and `Palette.svelte`. New icon `chart` in `Icon.svelte`. `TabBar.svelte`: on a phone also hide `asistente`; check that labels fit at 360 px.
2. `lib/agent.svelte.ts`: type `Stats` and `api.stats(id, minutes)`.
3. `lib/stats.ts`, pure and tested: `verdict(stats)`, `areas(points)` for the SVG (stacked: rest, captures, video; a `null` breaks the area), `gaps(points)`, `rates` (the last full step as KB/s), `total`, number formats with `Intl` for es, en, pt, and `diagnosis(...)`, the text to copy.
   - Verdict: `off` → no connection, with the last contact time; unstable if latency ≥ 1000 ms, or 2 or more `dropped` in the last 10 minutes, or most of the last 5 captures failed; unknown yet → "Midiendo…"; else stable. The sentence names only what was measured.
4. `lib/i18n/stats.ts` in es, en and pt; add it to `parts` and `T` in `i18n/index.ts`. Neutral Spanish with "tú". Use `forDevice` for iPads.
5. `lib/views/Stats.svelte` (thin) with `lib/components/stats/`: `Verdict`, `Traffic` (chart, legend, period), `Facts` (one `dl`), `Events`. Reuse `PageHead`, `Segmented`, `chosen`, `toast`. No chart library. Mount it in `routes/+page.svelte`.
   - iPhone picker only with several (`hasList`). Period: `Segmented`, 5 min, 30 min, 1 h.
   - Ask every 5 s, one request at a time, only while the view is mounted and the page visible. A failure keeps the last numbers and says so. Ignore the answer of an iPhone or period no longer chosen.
   - Loading, no iPhones, agent down and "nothing measured yet" have their own state.
6. "Copiar diagnóstico": verdict, app version (`api.version`), the rows, period and total, events. Built from `Stats` only: no iPhone name, address, UDID, key or token. If the clipboard refuses, show the text selected in a `Dialog`.
7. Accessibility: the chart is `role="img"` with a one-sentence summary; the legend has the same numbers as text; cuts are also in the list, not only in color. The verdict is announced only when its title changes, not every 5 s. No animation on refresh.

## Tests (`lib/stats.test.ts`)
Each verdict and its limits; unknown values never print 0; areas with a gap; `diagnosis` for an iPhone with a name and a host has neither. The existing tests check the three languages and the views.

## Done
`cd panel && bun install --frozen-lockfile && bun test && bun run check && bun run build`
Look at it with a recording: a build of the agent, `serve --port 18765 --replay FILE --devices 3`, its own `IOSRC_CONFIG` in the scratchpad with another `viewer_port` (never 8765/8766, never the owner's `agent.json`). Without an account in that folder, use canned answers with `vite dev`. Wide, 768 and 390 px, light and dark, keyboard.
Commit: `feat(panel): statistics of each iPhone`
