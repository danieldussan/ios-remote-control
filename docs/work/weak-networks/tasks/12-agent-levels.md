# 12 Agent: video levels, and the tool that measures them

**Goal.** Light mode becomes four levels. Changing one does not drop the connection. A probe says what each ceiling really does.
**Owns.** `rust/src/**`, `rust/tests/**`. **Needs.** 11. **Not here:** the page and panel (13), choosing by itself (14).

## Facts read in the code
- `device/offer.rs` `cap` writes one bitrate over the six ceilings of the offer. `Device.bitrate_cap` is read at each `start_stream`. It is the only setting we know how to change; there is no known one for resolution or frames per second.
- iOS may not obey: with 600 kb/s we saw 9 to 42 fps at 32-45 kbit per frame, which is above 600 kb/s, and 1.5 Mb/s looked about the same. **So lower ceilings may do nothing.** That is what the probe answers.
- `POST quality` today sends `Command::Restart`: a new tunnel, and input is discarded meanwhile. It is not needed: `viewing` already opens a new stream on the same connection after a pause, and reads the ceiling again. Only the codec takes a new connection.
- `Kept` outlives reconnections, so the level lives there.

## Contract
- `POST /d/{id}/quality` `{"level": "normal"|"light"|"fast"|"ultra"}` → 204; anything else 400. Replaces `{"light": bool}`. (`"auto"` arrives in 14; until then 400.)
- The viewer's `/info` gets `"level": "normal"`, `"auto": false`. `/stats`: `video.level` and `video.auto` replace `video.light`.

| Level | Ceiling, provisional until L3 |
|---|---|
| normal | none |
| light | 600 kb/s, as today's light mode |
| fast | 300 kb/s |
| ultra | 150 kb/s |

## Commit 1: `feat(agent): video levels`
1. New `viewer/level.rs`: `enum Level { Normal, Light, Fast, Ultra }` (serde lowercase), `ceiling() -> Option<u64>`, and nothing else yet. Move `LIGHT_BITRATE` there with its comment corrected.
2. `Kept`: the level in place of `light: AtomicBool`; `Hub::level()`, `set_level()`.
3. `video()`: remember the level the stream was opened with. In the 100 ms tick, if `hub.level()` is another **and nothing is held** (`!held.get()`), return a new `Over::Level`. `viewing()` treats it like `Unwatched` (stop the stream, go round the loop), but without `set_video(false)`: the unlock reads that signal as the video being closed.
4. `http.rs` `quality`: set the level and answer 204. No `Restart`; delete the comment about needing a new connection.
5. `/info`, `stats/report.rs`, `agent/stats_api.rs`, and the exact strings of `tests/control.rs`. `panel` still reads `video.light` until 13: leave it.
6. Tests: each ceiling fits the offer, with and without HEVC, and really replaces all six; the ceilings go down strictly; the route and its 400s; the level survives a new `Hub` with the same `Kept`. The decision "change now?" is a pure function with its own test: other level, same level, something held.

## Commit 2: `feat(probe): measure the video levels`
1. `device/mod.rs`: `Device::round_trip()` returns a future that **owns** a clone of the `AdapterHandle` and the lockdown port, so it borrows nothing: it opens that port inside the tunnel, drops it and gives the time. It travels behind the video already queued in the same tunnel, so it measures how late the video is. No clock of the iPhone is involved. `connect` gives up at 8 s: report that as "8 s or more".
2. `probe levels --network --caps 0,600,300,150 --secs 30 [--swipe]`, following `stream`: one connection, one stream per ceiling (kb/s; 0 is none), in order and then once more. Per run: kb/s, fps, kbit per frame, size of the first key picture, ms from stop to first picture, and lowest, median and highest `round_trip` (every 2 s). `--swipe` scrolls up and down in the middle of the screen, so that all runs see the same motion. Add it to `USAGE` with **CUTS THE APP VIEWER**.
3. Two final lines: whether each ceiling sent at least 25 % less than the one before, and whether `round_trip` rose with the traffic.

## Tests and done
`cd rust && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
Do **not** run the probe: it cuts the owner's viewer and touches the iPhone. That is L3, with the owner.
