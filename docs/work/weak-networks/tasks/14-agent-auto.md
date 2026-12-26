# 14 Agent: the level that chooses itself

**Goal.** In automatic, the level goes down when the picture lags and up when the link recovers, without going back and forth.
**Owns.** `rust/src/**`, `rust/tests/**`. **Needs.** 12, and an **L3** in which `round_trip` rose with the traffic. If it did not, stop and tell the orchestrator: without a signal there is no automatic. May run next to 13.

## The signal
`Device::round_trip()` (from 12) opens a port inside the video's own tunnel. Everything there is one TCP connection, so the answer waits behind the video already queued: when the link cannot keep up, it grows. **Queue = this sample − the lowest of the last 5 minutes.** The lowest is what the link takes with nothing waiting. It does not see time lost inside the iPhone, nor between the agent and a browser reached through remote access.

## Contract
- `POST quality` also takes `{"level": "auto"}`. Any other level turns automatic off.
- `/info` and `/stats`: `auto` says whether it is on, and `level` is the one in use now.
- `/stats` gets `video.lag_ms`: the last sample while the video is live and no older than 10 s; otherwise `null`. Milliseconds as measured, not the queue.
- **Automatic is the default** of an iPhone nobody chose a level for.

## Steps
1. `viewer/level.rs`: a pure `Auto`, with the clock passed in: `sample(now, Option<Duration>) -> Option<Level>`; `None` is a sample that never came and counts as 8 s.

   | Rule | Provisional value |
   |---|---|
   | Down one level | queue ≥ 700 ms in 3 samples in a row |
   | Straight to the lightest | queue ≥ 3 s in 2 samples in a row |
   | Up one level | queue < 150 ms for 60 s |
   | After any change | ignore samples for 5 s, and count from zero |
   | Up, and down again within 60 s | next wait to go up doubles, at most 10 min; back to 60 s after 10 min without going down |

   Named constants in one place, each with the L3 number that justifies it. Correct them with L3 before coding.
2. `video()` in `session.rs`: in automatic, one sample every 2 s, never two at once. The future lives across pictures: do not restart it with each one, or it never ends on a busy stream. It must not delay `stream.next()`, which also sends the RTCP reports.
3. Its verdict only calls `hub.set_level`; the change itself is the `Over::Level` of 12, with its rule of not cutting while something is held.
4. A failed sample never ends the session: that is for the ping and the video.
5. `Auto` lives in `Kept`, so the level found survives a reconnection. The 5 minutes of samples do not: the path may be another one.
6. No special case for USB: there the queue is about 0 and it stays in normal. Test it.
7. Log each change (`from → to, queue N ms`) in the agent's own log only, not in the person's activity.

## Tests
On `Auto`, with a fake clock: a link that fills goes down one at a time; one bad sample does nothing; 3 s goes to the lightest; it recovers after 60 s; a link that can only take `light` settles there and tries less and less often, with the changes in 30 minutes counted and bounded; a path that becomes 400 ms slower for good does not go down; USB never moves; below the lightest and above normal nothing happens.
On the rest: choosing a level turns it off; the default is automatic; `lag_ms` goes back to `null`; a sample in flight survives many pictures.

## Done
`cd rust && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
Commit: `feat(agent): choose the video level by the lag`
