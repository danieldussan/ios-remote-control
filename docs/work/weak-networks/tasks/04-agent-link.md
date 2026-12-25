# 04 Agent: stop dropping slow connections

**Goal.** A slow iPhone (2-4 s of latency) stays connected, and a real drop does not reload the page or bring back a paused video.
**Owns.** `rust/src/**`, `rust/tests/**`. **Needs.** 01, 02. **Not here:** captures (05), data saving (06).
Read L1 in `status.md` if it is done: a cause seen there and not covered here is a new task, not a guess.

## What is wrong today
- `viewer/session.rs` `ping()`: every 15 s without video it calls `device.language()` with 5 s. That call takes at least 3 round trips, so above ~1.7 s of latency it always fails, `viewing` returns an error and the whole session is dropped.
- `supervisor.rs` `stream()`: any error of `session::live` ends the session, closes the `Viewer` and makes a new token. The panel's frame gets a new address and reloads: the pause is lost and the video starts again.
- `KeyWait`: a second request after 1 s, a restart of the stream at ~2 s, a new connection at 10 s, whatever the latency.
- `side.rs` `vitals()`: every reading opens a lockdown connection for the battery and another for the lock, 3 round trips each.

## Steps
1. `ping`: 20 s for each try, and two failures **in a row** before giving up. A socket error still fails at once: the tunnel is gone. Its latency goes to the stats, as with vitals.
2. `KeyWait::poll` gets a pace from the last known latency: retry after `max(1 s, 2 × latency)`, give up after `max(10 s, 8 × latency)`, with a ceiling of 40 s. Unknown latency: today's values. `KeyWait` stays pure.
3. Reconnect inside the same viewer. In the `session` loop of `stream()`, treat an error of `session::live` like `Ended::Restart` when the iPhone is still wanted: log it, `stats.dropped`, `Kind::Disconnected`, then the existing branch that reconnects with `session::discarding`. If that `Device::connect` fails, return the error as today (viewer closed, `reconnecting`, full flow).
   - Nothing queued during the outage may be replayed: `discarding` must be running from the moment of the failure. `held` still releases what stayed pressed.
   - On success: `stats.connected` and `Kind::Connected`.
   - No fast loop: if the session failed less than 10 s after connecting, take the old path.
   - `cable_changed`, `restart` and `stop` still interrupt it.
   - While reconnecting the stage stays `streaming`: input gets 503 from `discarding`, as with a restart today. The card must not claim fresh data: call `forget_vitals`.
4. `vitals()`: read battery and lock with one `LockdownClient`. A failed lock reading is still "unknown", never "unlocked".
5. Leave `STOP_TIMEOUT` as it is unless L1 shows video bytes more than 10 s after pausing. Then raise it while running and keep it short on exit.

## Tests
- `KeyWait`: today's test unchanged with unknown latency; with 3 s it does not restart before 6 s.
- `ping` policy as a pure function or with `start_paused`: one failure keeps the session, two end it, a socket error ends it.
- Supervisor (`supervisor/tests.rs`, with its fake backend): if `live` cannot be faked, move the decision "reconnect here or start over" to a pure function and test that.
- `the_connection_flow_stays_small` (64 KB) must keep passing: box the large `idevice` futures where they are called.
- Input queued during an outage is dropped: the existing test still passes.

## Done
`cd rust && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
Commit: `fix(agent): keep slow connections open and reconnect without closing the viewer`
