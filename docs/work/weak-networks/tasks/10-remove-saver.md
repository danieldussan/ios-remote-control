# 10 Remove data saving and the still-picture mode

**Goal.** No trace of the setting or the mode in code, texts and docs. Light mode works exactly as before them.
**Owns.** `rust/**`, `panel/**`, `README.md`, `README.en.md`. One implementer, nothing in parallel. **Needs.** Nothing.
It came in `321f2ce` (agent), `52e54f1` (page), `2b5b3f6` (panel), `53d30e3` (docs). Read them with `git show`. **Do not `git revert`:** later fixes touch the same files, and those commits also carry things that stay.

## What stays (easy to delete by mistake)
- Route `GET /d/{id}/still`, `Ask::Still`, `pictured`, `viewer_client.rs` `still()`, `phone.rs` `app_still`, and their tests: **the MCP takes its screenshots there**. `web/fit.js` also asks it for the screen size (11 changes that).
- `viewer/private.rs` and every use of `kept.private()`, in `thumbs.rs` too.
- In the page: `help_paused` with "casi sin gastar datos".
- In the panel: `capture_stalled` / `err_capture_stalled`; in `stats.ts`, `withoutVideo` and the video / captures / rest split of `diagnosis`, with `stats_quiet` and `stats_quiet_none`.
- In the docs: the "Estadísticas" line of both READMEs and the paragraph about slow captures in `docs/mcp.md`.
- Light mode, in all three places.

## Commit 1: `refactor(agent): remove data saving`
1. `config.rs`: field `data_saver`, its default, test `data_saving_is_off_unless_saved`. It was never released; an `agent.json` that still has it loads, because unknown fields are ignored. Add nothing for it.
2. `registry.rs` `set_data_saver`; `agent/device_api.rs` `set_data_saver`; its route in `agent/api.rs`.
3. `agent/state.rs`: `Card.data_saver`, `set_data_saver`, the uses in tests. `viewer/session.rs`: `Reported.data_saver`.
4. `agent/fleet.rs`: the two calls, the test `data_saving_does_not_reconnect`, and the two lines in the test of ten iPhones.
5. `agent/thumbs.rs` `get()`: the condition, the end of its comment, the test `with_data_saving_…`.
6. Tests: `viewer/http.rs` (`info_gives_the_screen…`, one assert), `tests/api.rs` (route list and `data_saving_is_saved…`), `tests/control.rs` (three exact `/info` strings), `tests/golden/status.json`.

## Commit 2: `refactor(viewer): remove the still-picture mode`
1. Delete `web/still.js` and `web/still.check.js`, and the `/still.js` line of `PAGES` in `viewer/http.rs`.
2. `viewer.js`: `setupTools()` without arguments, and `watch()` at once, no longer waiting for `info`. Drop the imports left over.
3. `video.js`: `stop()` and `watching` go; `watch()` is `for (;;)` again, `draw` checks only `paused`.
4. `remote.js`: no `acts`, no `acted` event; `ask` is private again and takes no signal.
5. `tools.js`: no `modes` parameter. `askLanguage` runs on `live` and `unsupported`.
6. `ui.js`: `setPicture`, `picture`, `visiting`, `#still-retry`, `#still-bar`; `render` is private again. `#pause` is disabled in `expired` and `unsupported`.
7. `states.js` and `states.check.js`: state `still`, `picture`, `still_loading`, `still_failed`.
8. `index.html`: `#still-bar`, `#still-retry`, `#age`. `layout.css`: the "still picture" block, `#age`, `data-old`, `data-busy`, `[data-state="still"]`, the canvas transition.
9. `i18n.js`: `state_still`, `still_*`, `back_to_still`, `help_still_*`, `retry`.

## Commit 3: `refactor(panel): remove data saving`
1. `agent.svelte.ts`: field and `setDataSaver`. `ThisIphone.svelte`: function and `Switch` line (`Switch` is still used below). `DeviceTile.svelte`: one line.
2. `Verdict.svelte`: `onsave`, `.save`. `Stats.svelte`: `saver`, `suggestsSaver`, the `nav` import. `stats.ts`: `suggestsSaver` and the `saver` parameter of `facts` and `diagnosis`. `stats.test.ts`: its two tests, and the last argument in the diagnosis test.
3. Texts: `data_saver` (shell), `data_saver_d` (settings), `stats_save`, `stats_save_why` (stats).
4. READMEs: remove the "Ahorro de datos" / "Data saving" paragraph; the row about a slow network says "Mira **Estadísticas** y activa **Modo ligero**." / "Check **Statistics** and turn on **Modo ligero** (light mode)."

## Tests
```
cd rust && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
for f in rust/web/*.check.js; do bun "$f" || exit 1; done
cd panel && bun install --frozen-lockfile && bun test && bun run check && bun run build
```

## Done
Tests pass on each commit. This finds nothing:
`rg -ni 'data.?saver|ahorro de datos|data saving|economia de dados|still_|still-|setupStill|"still"' rust/src rust/web rust/tests panel/src README.md README.en.md` except the `"still"` of `fit.js` and `fit.check.js`.
With `serve --port 18765 --replay FILE --devices 2` and its own `IOSRC_CONFIG` in the scratchpad (never the owner's app or ports): video opens by itself, pause and resume work, light mode still switches.
