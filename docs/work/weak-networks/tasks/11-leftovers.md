# 11 Two leftovers: the lost press, and the 6 MB asked to learn the screen size

**Goal.** Every press that is lost is counted. The page stops downloading a capture each time the agent restarts.
**Owns.** `rust/src/viewer/session.rs`, `rust/web/fit.js`, `fit.check.js`, `video.js`. **Needs.** 10.

## A. A press being sent when something else ends the session (review, round 2)
In `session.rs`, `live` runs `viewing` and `inputs` in one `select!`. If the video or the ping fails first, `inputs` is dropped halfway through `send`, so the `inspect_err` that calls `input_lost` never runs. If that press was a tap, `held.contact` stays set, and `discarding` takes the next press for one already counted.

1. A small guard, so that cancelling and failing are the same case:
   `struct InFlight<'a> { stats: &'a Stats, landed: bool }`, whose `Drop` calls `stats.input_lost(now_ms())` unless `landed`.
2. In the loop of `inputs`: create it before `send`, set `landed` after it succeeds, remove the `inspect_err`. Only there: letting go of what an earlier session left pressed is not a new press.
3. Check by reading that the guard drops before the caller reaches `discarding`: `select!` drops its futures when it ends.
4. Tests, with no iPhone:
   - a future holding the guard, cancelled by a `select!`: 1 lost; one that landed: 0; one that failed: 1, not 2;
   - guard lost on a tap, then `discarding` with that `held` and a new tap: 2 in total.

Commit: `fix(stats): count a press cut off by a drop`

## B. The screen size
`fit.js` `screenSize` asks `GET still` when `info.screen` is absent, which is after every start of the agent. The comment says the picture is small. Measured: **6.2 MB, 24 s**, right when the video opens. Without the size the frame is drawn with its padding (1184 × 2576 for 1170 × 2532) and taps near the bottom land up to 1.7 % off, so it is still needed once.

1. Order in `screenSize`: `info.screen`; then the one remembered; only then `still`. Whatever is learned is remembered.
2. Remember it in `localStorage`, key `iosrc-screen:` + `location.pathname` (the page of each iPhone is `/d/{id}/`). `screenSize` receives the store as a parameter, so that the check needs no page. A stored value that is not two positive integers counts as absent. A `localStorage` that throws counts as empty.
3. Correct the comment: it can be megabytes.
4. `fit.check.js`: remembered → `still` is not asked; `info.screen` wins over it and replaces it; garbage stored → asked; a failure stores nothing.

Commit: `fix(viewer): remember the screen size instead of asking for a capture`

## Tests and done
```
cd rust && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
for f in rust/web/*.check.js; do bun "$f" || exit 1; done
```
**Not here:** why iOS sends 6 MB although a JPEG is asked; how often Fleet takes pictures.
