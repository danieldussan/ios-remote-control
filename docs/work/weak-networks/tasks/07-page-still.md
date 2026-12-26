# 07 Viewer page: control on a still picture

**Goal.** With data saving on, Control opens without video: a still picture, refreshed on demand and after each action, on which the person taps and types. And, for everyone, the page stops asking for a PNG at every video start.
**Owns.** `rust/web/**`, plus the one line for `/still.js` in `PAGES` of `rust/src/viewer/http.rs`. **Needs.** 05 and 06 merged.
Skills: `ds-ui-stack`, `ds-ux-polish`. Plain JavaScript modules, no build step.

## What the agent gives
- `GET info` (asked every 3 s, local): `data_saver: bool` and `screen: [w, h]`, absent until a capture was read.
- `GET still`: the screen now, JPEG or PNG. 503: not connected or the link failed. 504: the iPhone stopped sending. It can take up to 150 s.
- Input routes do not need the video.

## Steps
1. First commit, `fix(viewer): do not ask for a full capture at every video start`. `video.js` `measure()`: use `info.screen`; only if it is absent, `GET still` (not `screenshot`), once, and cancel it on pause. Until then the whole frame is drawn, as today.
2. `states.js`: a new state `still`. `veil` treats it like `live` (the lock can cover it), `blocks` does not. In `ui.js` it is not `OFFLINE`, so the controls work. Update `states.check.js`.
3. `viewer.js`: wait for the first `info` before `watch()`; with data saving on, start `still.js` and open **no** `stream.bin`. If `info` fails, keep trying; do not open the video by default.
4. New `still.js`:
   - `refresh()`: one request at a time; asked again meanwhile → exactly one more afterwards. Draws on the same canvas, at the picture's own size, so `input.js` `point()` works unchanged.
   - `acted()`: 900 ms after the last action, `refresh()`. Fast typing or a long drag gives one picture at the end, not one per key.
   - The scheduling is a pure piece (injected clock and fetch) with its own `still.check.js`.
   - A failure keeps the last picture and shows its age, with a retry. After a 504 it does not retry by itself.
5. `remote.js`: after an input request that worked, except for letting go of keys and points in the middle of a drag, raise a DOM event `acted`. `still.js` listens only while it is the active mode.
6. `index.html`, `viewer.css`, `i18n.js` (es, en, pt):
   - Chip: "Imagen fija · hace 12 s", and "Actualizando…" while one is on its way. The old picture stays visible and usable.
   - Two buttons: "Actualizar imagen" and "Ver video". "Ver video" is for this visit only and does not change the setting; then the pause button reads "Volver a imagen fija".
   - Before the first picture: a loading state, and an error state with a retry.
   - A 3 s `aria-live` is noise: announce only a new picture asked for by hand, and failures.
   - `help_paused` says "sin gastar datos". It is not true: change it to "casi sin gastar datos", in the three languages.
7. If the setting changes while the page is open (`info`), switch mode without reloading.
8. A tap on an old picture is the main danger of this mode: while the picture is older than 60 s, or the last refresh failed, dim it slightly and show the age in the warning color. Do not block it.

## Tests
`for f in rust/web/*.check.js; do bun "$f" || exit 1; done`
`still.check.js`: five quick actions → one request; an action during a request → one more; a failure keeps the picture; stopping cancels. `states.check.js`: `still` with the iPhone locked and not.

## Done
Those checks, and `cd rust && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test` (it checks that every file the page asks for is served).
Look at it with `serve --port 18765 --replay FILE --devices 2` and its own `IOSRC_CONFIG` in the scratchpad (never the owner's app or ports): in the network tab there is no `stream.bin` with data saving on. 1200, 768 and 390 px, light and dark, keyboard.
Second commit: `feat(viewer): control the iPhone on a still picture`
