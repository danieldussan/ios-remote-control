# Review: weak networks

## Round 1

`53d30e3055e269a735d077061334af03cd3866aa` (base `main`, merge-base `a5178d8`) | tier high | lenses: Risk (new route, copied text, captures near secrets), Resilience (in-place reconnection, input), Reliability (counts, MCP, 1.x) | reviewer: blind

**Verdict: CHANGES_REQUESTED**

Checks run on this sha: `cargo fmt --check`, `clippy -D warnings` and `cargo test` pass (2 tests ignored by design); panel `bun test` 63 pass, `svelte-check` 0 errors; all `rust/web/*.check.js` pass. Not run: panel production build, desktop app, installers. No real iPhone and no browser: the findings come from reading the code, and none was reproduced by running it.

### Findings

1. **Major | `rust/src/viewer/side.rs:223`, `rust/src/agent/state.rs:256`, `rust/src/device/arrival.rs:13` | A slow capture makes unlocking fail, for the person and for the MCP.**
   All side requests share one serial queue. A capture may now hold it for 150 s (30 s on `main`), while a lock reading gives up after 10 s.
   - Data saving on, locked iPhone with automatic unlock, slow link. Control opens and asks for `/still`. "Unlock", or any MCP action that first calls `ensure_unlocked`, waits behind it, reads `None` after 10 s and fails with `LockUnknown`. This also breaks "the MCP keeps working the same".
   - Worse: the page's automatic retry (`rust/web/still.js:61`) starts a capture after the last reading before the PIN. The PIN opens the iPhone, but the 5 s confirmation loop (`unlock.rs`, end of `run`) gets no reading. It answers `Failed`, deletes the `proven` file and leaves the marker. The marker clears at a later unlocked reading; app passcode prompts stay refused until another PIN unlock.
   - With data saving off, a fleet thumbnail already in flight can cause the first case too.
   - Fix: `Ask::Locked` must not wait for a capture. Give it priority by cancelling the capture in flight, or read it over another connection. Test: a pending capture plus a lock reading answered within its limit.

2. **Major | `rust/src/viewer/http.rs:317`, `rust/web/still.js:61` | The new automatic pictures ignore the "typing something private" hold.**
   Unlock, passcode prompts and saved secrets take `thumbs.hold` ("No picture of the keypad is taken or kept"), but only `Thumbs` looks at it. `/still` goes straight to the iPhone.
   - A refresh failed on a weak link, so a retry is due in 5 to 60 s (or an action was sent under 900 ms ago). A secret is then typed from the panel or by the AI. The timer fires and captures the screen with it. In a plain text field the value is readable, and it stays on the canvas until the next refresh.
   - Live video also shows this, and so did a screenshot asked by hand. What is new is a capture nobody asked for, kept on screen.
   - Fix: put the hold where `/still` can see it (`Kept`), refuse or delay while held, drop a capture that overlapped it, and have the page ask again afterwards.

3. **Major | `rust/src/viewer/session.rs:500` and `:759` | "Taps and keys not sent" is too low, down to 0 during a real loss.**
   `input_lost` is called only when a `send` fails. Input that arrives while reconnecting is thrown away by `discarding`, gets 503, and is never counted. Neither is what was queued behind the input that failed.
   - The link drops and reconnecting takes 20 s. The person taps five times and sees "action lost" each time. Statistics and the copied diagnosis still say 0 (or 1, if a tap was what broke the link).
   - Fix: count each discarded `Request` that is a press, without counting releases or drag points one by one. Test it through `discarding`.

4. **Major | `rust/src/stats/mod.rs:133`, `rust/src/stats/report.rs:73` | After the computer sleeps, old traffic is shown as the last minutes.**
   Samples carry no time, and `report` uses `now` only for the latency and the header: it takes the newest 60 samples as "the last 5 minutes". On Linux and macOS the 5 s timer does not advance during sleep.
   - Five minutes of video, laptop closed for an hour, then opened. The 5 min chart, "Total for the period" and the copied diagnosis show the traffic from an hour ago as current, with no gap. The event list uses real times, so the two disagree.
   - Fix: store the time of each sample and place it by age, leaving `null` where nothing was measured. Test: `report(5, T + 1 h)` has no old bytes.

### Doubts

1. **MCP limit against the queue.** `STILL_WITHIN` (160 s) also covers time spent behind another capture of up to 150 s. The MCP could then say "the iPhone stopped sending" about a capture that had barely begun. Settle with a test: two queued stills, the first one slow.
2. **Status during an in-place reconnection.** `supervisor.rs` records the drop in the statistics and activity but does not publish a new stage, so `/api/status` keeps saying `streaming` while Statistics says "No connection". Settle by checking what the panel and `list_devices` show with the link cut.
3. **Real thresholds.** A silent dead link with nobody watching and no input takes about 70 s to notice (two pings of 15 + 20 s), against about 20 s before. It is bounded, and input notices in 10 s. Whether that suits the relay needs the owner's iPhone.

### Spec criteria and lenses

| Criterion | Result |
|---|---|
| `/stats` contract: periods, 60 points, codes, control router | ✔ `rust/tests/api.rs:230`, `:1635-1652` |
| Nothing private in `/stats` or the diagnosis | ✔ numbers and enums, plus relay code, app version and device type (`stats/mod.rs`, `panel/src/lib/stats.ts` `diagnosis`) |
| Only honest numbers | ✘ findings 3 and 4 |
| Measuring adds no noticeable traffic | ✔ `/stats` reads memory; latency is timed on connections already made |
| Captures fail clearly on a slow link | ✔ 503/504 (`viewer/http.rs` tests), `rust/tests/phone.rs:209` |
| Orders recover on a slow link | ✘ finding 1 (unlock) |
| Nothing replayed or left pressed after reconnecting | ✔ `discarding` drops input; `inputs` releases contact and keys first |
| A dead link is noticed | ✔ bounded, see doubt 3 |
| Data saving off by default and remembered | ✔ `config.rs` test, `rust/tests/api.rs:1683-1707` |
| No automatic fleet captures with it on | ✔ `thumbs.rs` test |
| Still picture on demand and after actions, no video | ✔ `still.check.js` and code; not seen in a browser |
| MCP the same with data saving on | ✘ finding 1 |
| 1.x: an app without `/still` | ✔ any error but 504 or a timeout falls back to the MCP's own connection |

## Round 2

`75dbb9821d32d140192963b8267720d9219ce942` (fixes `104471b..75dbb98`) | tier high | scope: the 4 findings, doubts 1 and 2, and the tests | reviewer: blind

**Verdict: APPROVE**

Checks run on this sha: `cargo fmt --check`, `clippy --all-targets -D warnings` and `cargo test` pass (unit 203 passed, 2 ignored; all integration suites pass); panel `bun test` 63 pass, `svelte-check` 0 errors; the 7 `rust/web/*.check.js` pass. Not run: panel production build, desktop app, installers, a browser, a real iPhone.

| Round 1 | Result | Evidence |
|---|---|---|
| Finding 1, unlock behind a capture | Fixed | Pictures and everything else have separate queues and separate connections (`viewer/side.rs` `lanes`, `run`). Test `a_lock_reading_does_not_wait_behind_a_picture`. Both still share the bandwidth of the link. |
| Finding 2, automatic picture while a secret is typed | Fixed | The hold lives in `Kept` (`viewer/private.rs`), and every capture made by the app goes through `unseen`: it waits while held, and one that a hold crosses is dropped and taken again. Held by unlock (from `take_turn`, before the keypad), prompts, saved secrets, and `inputs` while it types. The two tests cover `Private`; that `capture` uses it was checked by reading. |
| Finding 3, lost input not counted | Fixed, with a small remainder (below) | `discarding` counts each press once and also runs over the queue when the viewer ends with an error. Test `every_press_thrown_away_is_counted_once`. |
| Finding 4, old traffic shown as current | Fixed | Samples carry their time and are placed by age. Test `what_is_old_is_shown_where_it_happened_and_never_as_now`. |
| Doubt 1, MCP limit against the queue | Settled | `QUEUED_WITHIN` is 310 s, enough for one capture ahead plus its own. Test `a_capture_behind_a_slow_one_is_answered_within_its_limit`. Two or more slow ones ahead can still exceed it. |
| Doubt 2, status while reconnecting | Settled | `link_down` is set on the drop and cleared on reconnection or any new stage. The fleet, sidebar and palette show "connecting", and `list_devices` says not connected. Tests in `agent/state.rs`, `viewer_client.rs` and `devices.test.ts`. |

### Remainder (does not block)

- **Minor | `rust/src/viewer/session.rs:834` and `:509` | A press being sent when the video or the ping notices the drop first is not counted.** `live` then drops `inputs` halfway through `send`, so its `inspect_err` never runs. If that press was a tap, `held.contact` stays set and `discarding` takes the next finger press for one already counted, so that one is missed too. The count can be one or two low per drop. Found by reading, not reproduced. Fix: count the command in flight when `inputs` is dropped.

Doubt 3 of round 1 (real thresholds on the relay) stays open: it needs the owner's iPhone.

## Round 3

`1542c287781f7d061c1e154dbfb1ead444f9fb8f` (diff `587166c..HEAD`) | tier high | lenses: Risk (new socket, secrets near captures), Resilience (level change, captures inside the session, shared tunnel), Reliability (automatic level, freshness of the AI's picture) | reviewer: blind

**Verdict: CHANGES_REQUESTED**

Checks run on this sha: `cargo fmt --check`, `clippy --all-targets -D warnings` and `cargo test` pass (unit 238 passed, 2 ignored; all integration suites pass); panel `bun test` 67 pass, `svelte-check` 0 errors; the 6 `rust/web/*.check.js` pass. Not run: panel production build, desktop app, installers, a browser, a real iPhone. Findings 1 to 3 were tried with small programs outside the repository, since deleted: 1 and 2 against `jktcp` 0.1.8 with a simulated peer, 3 against a copy of `level.rs`.

### Findings

1. **Major | `rust/src/device/mod.rs:164` (`round_trip`), started from `rust/src/viewer/session.rs:772` | Measuring the lag stops the video and the input for a whole round trip, every 2 s.**
   `AdapterHandle::connect` is served by the tunnel's only task, which awaits the SYN-ACK inside its loop (`jktcp-0.1.8/src/handle.rs`, `ConnectToPort`; `adapter.rs:237`). Meanwhile it hands over no video datagram and sends nothing: touches, keys and RTCP wait. The comment "it runs beside a stream" does not hold.
   - Automatic is the default, so this affects every iPhone with video open. With the 550-676 ms measured in L3, the picture freezes about 0.6 s out of every 2 s, and a tap in that window leaves that much later. When the round trip takes 3.5-5.6 s, both stop for that long, up to about 10 s if there is no answer. `TRIP_LIMIT` only abandons the wait; it does not free the tunnel.
   - Reproduced with a 600 ms round trip and a datagram every 20 ms: longest gap in the video 614 ms; a packet asked to leave at 601 ms left at 1101 ms, with the SYN-ACK.
   - Automatic therefore worsens the lag it is meant to cure, and more so on a worse link. The L3 figures were taken with the same probe, so they may include this effect.
   - Fix: do not open a port on the video's tunnel while it streams. Time a question over a TCP connection already open in that tunnel, or make `connect` non-blocking in the tunnel's task. Test: a fake peer with a slow SYN-ACK, and video and input still flowing.

2. **Major | `rust/src/viewer/session.rs:751-764`, `rust/src/viewer/key_picture.rs:709` | The AI can be given a picture from before its tap.**
   A key picture counts as fresh once the round trip is answered, on the premise that "what was queued before the answer is read first". It is the other way round: datagrams that arrive during `connect` stay inside the adapter, the answer is returned first, and they are handed over with the next packet. `biased` cannot order what has not reached the socket yet.
   - A page watches over a slow link and a key picture is on its way (asked by the page, or a repeated request of the previous capture). The AI taps and asks for a screenshot. That key picture arrives before the SYN-ACK, is handed over after `round_answered`, and is delivered as fresh. The AI sees the screen from before the tap and acts on it.
   - Reproduced for the ordering: 28 datagrams sent before the answer were read after it. The whole path to a wrong screenshot was not reproduced.
   - The tests call `round_answered` and `publish` by hand in the assumed order, so they cannot see it.
   - Fix: decide by something carried in the video itself, such as the RTP sequence or timestamp seen when the answer arrives with the adapter drained; or always answer from a stream opened after the request when nobody watches, and wait for a second key picture otherwise. Test it through a fake tunnel, not through `Requests`.

3. **Major | `rust/src/viewer/level.rs:112-118`, `:176-183` | Automatic does not go down on a link that is already full.**
   The queue is the round trip minus the lowest one of the last 5 min, but that lowest one may itself have been measured with the link full.
   - The video lags in Normal with the screen moving, and the person picks "Automatic: lowers if the picture lags". `choose(None)` starts with no samples and does not reopen the stream, so 550 ms becomes the zero. With L3's typical round trips (550-676 ms), 30 simulated minutes give no change: it stays in Normal. It corrects itself only when the screen goes quiet, or with two samples in a row 2 s above that false zero.
   - The same after more than 5 min moving in Light: the 80 ms sample expires, 266-278 ms looks calm, it goes up, and Normal at 550-676 ms no longer reaches `SLOW`. In the simulation it stayed in Normal for the rest of the hour when the first sample after reopening was 266 ms or more; with 80 ms it does go down again.
   - Fix: keep the lowest round trip of the connection across `choose` and longer than 5 min, or take it from the vitals connection, which does not carry the video. Going up should not depend on an expired minimum. Tests: those two cases.

### Doubts

1. **CPU inside the session's task.** `light::size_of` decodes the whole JPEG and copies it to RGB (`viewer/light.rs:47-55`) in the same `select!` that moves video and input (`agent/supervisor.rs:417`), without `spawn_blocking`. Each light capture or thumbnail holds that iPhone's session meanwhile. Settle by timing it in release with a 1290x2796 JPEG on the slowest supported computer.
2. **Screen size from lockdown.** `screen_size` is marked "Not yet checked on a real iPhone". A size more than 64 px off, or larger than the frame, falls back to a whole capture; one slightly smaller would be accepted, and both the picture and the page would be cut by those pixels. Settle by comparing it with a PNG on the owner's iPhones.
3. **A decoder that fails once.** One exception in `decode` sets `broken` until the panel is reloaded (`panel/src/lib/decoder.ts:115`), so a passing failure (computer waking up, graphics restarting) brings back the 6 MB captures with no notice. Settle by suspending and waking the computer with the app open. If it happens, retry after a while.

### Spec criteria and lenses

| Criterion | Result |
|---|---|
| Data saving and still picture removed | ✔ route, field, `still.js`, texts and tests gone |
| Levels Normal and Light, 400 for the rest | ✔ `the_level_is_set_without_reconnecting_and_said_in_info` |
| Level changes without dropping the connection or cutting input | ✔ by reading: `Over::Level` holds the gate, never with something pressed; not seen on an iPhone |
| Automatic lowers when the picture lags | ✘ findings 1 and 3 |
| Automatic does not go back and forth | ✔ the wait doubles up to 10 min (`a_link_that_only_takes_light_is_tried_less_and_less_often`) |
| Light captures, and today's one without a decoder, with an odd size or in black | ✔ `viewer/light.rs` tests |
| Only a picture sent after the request | ✘ finding 2 |
| Another iPhone's picture | ✔ requests live in each `Hub`; answers are matched by id |
| A picture of a secret | ✔ `a_jpeg_that_a_secret_crossed_is_not_delivered` |
| `/ws/decoder`: key, same origin, this computer | ✔ `only_the_panel_of_this_computer_opens_the_decoder_socket` |
| A failed capture does not end the session | ✔ by reading: refusals and missing key pictures end only the capture; a broken link still reconnects |
| Remainder of round 2 | ✔ `InFlight`, `Held::tapped` and their two tests |

## Round 4

`5e44316de27280997bc880084ebdd9589eb2260e` (fixes `1542c28..HEAD`) | tier high | scope: only the 3 findings and doubts 1 and 3 of round 3, plus the tests | reviewer: blind

**Verdict: APPROVE** (no blockers; 2 doubts, neither blocking)

Checks run on this sha: `cargo fmt --check`, `clippy --all-targets -D warnings` and `cargo test` pass (unit 245 passed, 2 ignored; all integration suites pass); panel `bun test` 68 pass, `svelte-check` 0 errors; the 6 `rust/web/*.check.js` pass. The fake tunnel tests passed 5 more times in a row. Not run: panel production build, desktop app, installers, a browser, a real iPhone.

"Fails without it" below: in a copy outside the repository, since deleted, that part of the fix was undone and the test failed.

| Round 3 | Result | Evidence |
|---|---|---|
| 1. Measuring the lag stopped video and input | ✔ fixed | `device/probe.rs` asks over a lockdown connection opened before the stream (`viewer/session.rs`, `viewing`). No port is opened on that tunnel while it streams. `a_slow_answer_holds_back_neither_video_nor_input` fails if the question opens a port again; `measuring_the_lag_does_not_stop_the_video` covers the whole loop (passes; not tried without the fix) |
| 2. A picture from before the tap | ✔ fixed | `jktcp` hands over the datagrams of each packet before any TCP data, and `Stream::next_or` gives the answer only with that queue empty and no picture half read. After a restart, answers of the old round are discarded. `a_picture_sent_before_the_answer_is_never_the_fresh_one` fails without the half-read condition |
| 3. Automatic did not go down on a full link | ✔ both cases fixed | The lowest round trip survives `choose` and no longer expires. `choosing_automatic_on_a_link_already_full_goes_down` and `automatic_lowers_a_link_that_was_full_when_it_was_chosen` fail without it; `minutes_moving_in_light_do_not_raise_the_zero` covers the second case (passes; not tried without the fix). See doubt 1 |
| Doubt 1. CPU in the session's task | ✔ settled | The JPEG is decoded in `spawn_blocking`. `a_picture_is_measured_off_the_sessions_task` fails without it |
| Doubt 3. A decoder that fails once | ✔ settled | It connects again after 60 s, and `retry` does not skip that wait. `a decoder that failed once comes back after a while`. Suspending a real computer was not tried |

### Doubts

1. **The zero after reconnecting with the screen moving.** `live` forgets the lowest round trip every time it starts (`viewer/session.rs:1108`): a dropped link, the page's restart, or a change of codec. If the page stays open and the screen keeps moving, the new zero may be measured with the link already full, and automatic stays in Normal until one quiet sample arrives. That sample then fixes it for the rest of the connection, so it is much milder than finding 3. Not reproduced: it depends on whether the first sample, or the one of the vitals connection every 15 s, comes before the link fills. `device.probe()` already times opening its port before the stream, and `viewing` throws that time away. Passing `device.latency()` to `hub.idle_trip` after a successful probe would probably close it.
2. **A probe that dies with the video open.** Any error in one answer ends the probe for good (`device/probe.rs`), and it is only opened again with the next stream. Until then automatic does not measure, and captures on that open stream fall back or fail. The session itself goes on. Settle with a long session on a real iPhone: `video.lag_ms` in `/stats` should not stay `null` while automatic is on and the video is open.
