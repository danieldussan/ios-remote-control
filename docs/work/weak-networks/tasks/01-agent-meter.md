# 01 Agent: the meter

**Goal.** Count, per iPhone and in memory, what the iPhone sends, by type, plus latency, captures and events. No route yet.
**Owns.** `rust/src/**`, `rust/tests/**`. **Not here:** the route (02), changing timeouts (04, 05).

## Facts already checked
- `device/tunnel.rs`: both routes end in a `jktcp` `Adapter` over a byte stream of raw IP packets. Network: `Box::new(tunnel.into_inner())`. USB: `CoreDeviceProxy::create_software_tunnel()` builds the adapter itself; do the same by hand with `proxy.into_tunnel()` (public `info`, `into_inner()`), as `network()` does: same addresses, `set_mss(mtu.min(8192) - 60)`.
- Inside the tunnel only the media (video and its sound) is UDP. Everything else is TCP.
- `Adapter::new` wants `AsyncRead + AsyncWrite + Unpin + Send + Sync + Debug`.
- Each iPhone has a main connection (`supervisor.rs`: input, video) and a side one (`viewer/side.rs`: captures, vitals), one request at a time.
- `session::Kept` outlives reconnections and lives as long as the app: the stats go there.

## Steps
1. New `rust/src/stats.rs` (add to `lib.rs`; split into `stats/meter.rs` and `stats/mod.rs` if it passes ~250 lines):
   - `Traffic { video, captures, rest: AtomicU64 }`.
   - `Meter { traffic: Arc<Traffic>, capturing: Arc<AtomicBool> }`, one per connection, `Clone`, `Default`.
   - `Metered<S>`: wraps the stream; `poll_read` passes the new bytes to a small packet splitter, writes pass through. Splitter: read a 40-byte IPv6 header (payload length in bytes 4-5, next header in byte 6), then skip the payload. Next header 17 → `video`; else `captures` if `capturing`, else `rest`. Header bytes count too. **Reads cut packets anywhere**, so it keeps its state between reads. A version other than 6: count as `rest` from then on, never fail or slow the read.
   - `Stats` (in `Kept` as `Arc<Stats>`, `kept.stats()`): `traffic`, a ring of 720 samples of 5 s, last latency and when, `connected_at`, `last_contact`, route, last 20 capture results plus totals, `inputs_lost`, `fps`, screen size, and a `VecDeque` of 50 events.
   - Pure methods taking `now`: `sample(now)`, `connected(route, now)`, `dropped(now)`, `unreachable(now)` (one event per outage, not per try), `capture(result, now)`, `input_lost(now)`, `latency(d, now)`, `picture()`. `connected` after `dropped` records `reconnected {seconds}`.
   - Latency older than 45 s reads as unknown.
2. `device/tunnel.rs`, `device/mod.rs`: `Device::connect(target, &Meter)`; the wrapper goes in both routes. Update the callers: `supervisor.rs` (2), `viewer/side.rs`, `phone.rs`, `device/ddi.rs`, `bin/probe.rs`. `ddi::ensure` replaces the device, so keep the meter in `Device`. The MCP and the probe pass `Meter::default()`.
3. Latency with no extra traffic: in `Device::value`, open the lockdown connection in two parts and time the first: port from `handshake.services[LockdownClient::rsd_service_name()]`, `adapter.connect(port)` (one round trip), then `LockdownClient::from_stream`. Keep the last value in `Device`; `side.rs` hands it to the stats after each vitals reading.
4. `viewer/side.rs`: `run` gets `&Stats`. Set `capturing` around `Ask::Screenshot` and `Ask::Thumb` (a guard that clears it on drop: these futures are cancelled by the timeout). Record time, size and result, the wait to reconnect included. Until 05 tells the reasons apart, a timeout is `stalled` and anything else `link`. Read the screen size from the image header (`image::ImageReader`, no full decode).
5. `viewer/session.rs`: `Hub::publish` calls `picture()`; `inputs` calls `input_lost` when `send` fails. Not for what is discarded during an outage.
6. `supervisor.rs`: `connected` next to `Kind::Connected`, `dropped` next to `Kind::Disconnected`, `unreachable` in `network()`.
7. `agent/state.rs`: a `watch_stats` loop like `watch_busy`, every 5 s, calling `sample` on each device; start it in `agent/mod.rs`. `fps` is the pictures of the last sample / 5.
8. `supervisor/replay.rs`: feed plausible numbers (each unit's size as video, latency 18 ms) so the panel can be built without an iPhone.

## Tests (in `stats.rs`)
- The splitter gives the same totals for a stream of mixed UDP and TCP packets read whole, 1 byte at a time and in 7-byte cuts; captures only while the flag is on.
- Samples: a gap marks `down`; the ring keeps one hour; stale latency is unknown.
- An outage with 5 failed tries is one `unreachable`; then `reconnected` with the right seconds.
- A cancelled capture leaves `capturing` off.

## Done
`cd panel && bun install --frozen-lockfile && bun run build` (the agent embeds it), then
`cd rust && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
Commit: `feat(agent): measure the traffic and health of each connection`
