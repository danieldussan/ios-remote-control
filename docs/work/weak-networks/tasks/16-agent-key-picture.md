# 16 Agent: one key picture of the video, on request

**Goal.** The agent can ask the iPhone's video for one fresh key picture, whether or not somebody is watching. Nothing uses it yet (17 does).
**Owns.** `rust/src/viewer/session.rs`, a new `rust/src/viewer/key_picture.rs`, one line in `viewer/mod.rs`. **Needs.** 12 (`Device::round_trip`, levels). It does not wait for L3. **Never side by side with 14**: both change `video()`.

## Facts read in the code
- `Hub.publish` gives each subscriber its first key picture, and `viewing` opens the video as soon as somebody subscribes. A plain `subscribe` would nearly do, but it would: keep the video open 3 s more (`LINGER`), count as a page (`watched`), and go through `KeyWait`, which after two unanswered requests **restarts the stream for whoever is watching**.
- Everything the iPhone sends on a connection is one TCP queue. On a slow link a key picture asked for earlier can still be on its way when a new one is asked for: the AI would see the screen **before** its tap, or a secret being typed. Hence the freshness rule.
- `start_stream` failing, or `Rebuild`, ends the whole session (`?` in `viewing`). A capture must not cause that.

## Contract (used by 17)
```rust
pub struct KeyPicture { pub codec: String, pub annexb: Bytes }
/// `hevc`: whether whoever asked can decode it. Dropped sender: there is none.
Hub::key_picture(&self, hevc: bool) -> oneshot::Receiver<KeyPicture>
```
Dropping the receiver withdraws the request. The caller sets the time limit.

**Freshness rule.** Only a key picture the iPhone sent after the request counts:
- the stream was opened after the request: its first key picture counts;
- the stream was already open: start `device.round_trip()` and request a key picture at the same time. Only key pictures received **after** the round trip answers count, because the answer travels behind everything queued before.

## Steps
1. `key_picture.rs`: the list of waiting requests (`reply`, `hevc`, `fresh`), apart from `Subscriber`. Pure, no iPhone. Operations: add, prune the withdrawn, mark fresh those that were there when a round trip started, deliver a unit, drop all.
2. `Hub` holds it. `key_picture` adds and calls `subscribed.notify_one()`. `publish` delivers a key unit to the fresh ones, with the codec from `codec::codec_string`; if it is HEVC and the request cannot decode it, that request is dropped. `close` drops all; `reset` keeps them.
3. `unwatched`: `Some(ZERO)` while a request waits, **without** touching `seen`, so the video closes at the next tick once served. `watched` does not count them.
4. `needs_h264`: with a page open, pages alone decide, as today: a capture never changes the codec of somebody watching. With no page, a waiting `hevc: false` asks for H.264, without touching `h264_seen`.
5. `viewing`, and `Step::Restart` in `video`: mark the waiting ones fresh just before `start_stream`.
6. `video`, for requests that arrive with the stream open: one round trip at a time, kept across pictures like the future of 14. When it starts, `request_keyframe()`; again every `max(1 s, 2 × latency)` while a request still waits. They never enter `KeyWait` (`wants_key` ignores them). A round trip that fails or takes 8 s drops the requests it was for. In the `select!`, look at `next` before the round trip.
7. If **only** requests wanted the video (no page, nothing held): a `start_stream` that fails without `device::broken`, and `Rebuild`, drop the requests, stop the stream and go round the loop. The session and its input stay. With a page, everything as today.
8. `replay`: a waiting request is fresh at once and rewinds to the first picture, as `wants_key` does.

## Tests (no iPhone)
- Open stream: a key picture before the round trip answers is not delivered; the next one after it is. A delta never is.
- New stream: the first key picture is delivered.
- Served or withdrawn: `unwatched` goes back to what it was, with no 3 s of linger; `watched` was never true.
- Codec: a page that decodes HEVC is not moved to H.264 by a capture; with no page it is; an HEVC picture is not given to one that cannot decode it.
- A request asked while waiting for the round trip of an earlier one needs its own.
- `replay` answers.

## Done
`cd rust && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
Commit: `feat(viewer): one fresh key picture on request`
**Not here:** decoding, routes, who asks for it. No probe command, no iPhone.
