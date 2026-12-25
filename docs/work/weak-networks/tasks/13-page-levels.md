# 13 Page and panel: choosing the level

**Goal.** The person picks a level where the light mode switch was, sees which one is in use, and it is remembered for each iPhone.
**Owns.** `rust/web/**`, `panel/**`, `README.md`, `README.en.md`. **Needs.** 12 and the result of **L3**, which says which levels exist. Skills: `ds-ui-stack`, `ds-ux-polish`.

## Contract
- `POST quality` `{"level": "normal"|"light"|"fast"|"ultra"}` → 204, 400 for anything else.
- `info` (every 3 s): `"level"`, `"auto": bool`. `/stats`: `video.level`, `video.auto` (`video.light` is gone).
- The iPhone sends one video to everyone who watches: the level belongs to the iPhone, not to the page.

## Texts (es / en / pt)
| Key | Name | Hint |
|---|---|---|
| normal | Normal / Normal / Normal | La mejor imagen / Best picture / A melhor imagem |
| light | Ligera / Light / Leve | Menos nitidez, menos datos / Less sharp, less data / Menos nitidez, menos dados |
| fast | Rápida / Fast / Rápida | Para datos móviles / For mobile data / Para dados móveis |
| ultra | Ultraligera / Ultra light / Ultraleve | Solo para redes muy lentas / Only for very slow networks / Só para redes muito lentas |

Title: "Calidad del video" / "Video quality" / "Qualidade do vídeo". A level that L3 dropped is not shown, nor written here.

## Commit 1: `feat(viewer): choose the video level`
1. `index.html`: in place of `#light-line`, a labelled `role="radiogroup"` with one `role="radio"` button per level: name and hint. One tab stop; arrows, Home and End move **and** choose, reusing `nextTab` of `tabs.js`. Up and Down must work too: extend `nextTab` and its check.
2. `tools.js`, in place of `setupLight`:
   - On opening, if a level is stored for this iPhone, send it. If none is, send nothing.
   - Choosing: `busy`, then send, then store. On failure keep the old mark and say `mode_failed`.
   - The mark follows `info`, not the store, so two pages of the same iPhone show the same. An `info` asked before the change must not put the old mark back.
   - Store: `localStorage`, `iosrc-level:` + `location.pathname`. The old `iosrc-light` = `1` counts as `light` where nothing newer is stored.
3. The picture freezes a moment while the level changes. The chip already says "Reconectando" after 3 s: leave that.
4. `layout.css`: 44 px targets on touch, visible focus, the choice not marked by color alone. Delete `.switch` and the old `light*` texts if nothing uses them.
5. The choice is a pure piece (stored, `info`, what was asked) with a check of its own.

## Commit 2: `feat(panel): show the video level`
`agent.svelte.ts` type, `stats.ts` row "Calidad del video: Ligera" in place of "Modo ligero" (the diagnosis takes it from there), `i18n/stats.ts`, `stats.test.ts`.

## Commit 3: `docs: video levels`
Both READMEs: one line on the levels; in the table, "El vídeo va a saltos" and the slow network row point to **Calidad del video**.

## Tests and done
```
for f in rust/web/*.check.js; do bun "$f" || exit 1; done
cd rust && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
cd panel && bun install --frozen-lockfile && bun test && bun run check && bun run build
```
Look at it with `serve --port 18765 --replay FILE --devices 2` and its own `IOSRC_CONFIG` in the scratchpad: 1200, 768 and 390 px, light and dark, keyboard only, es, en, pt; two pages of one iPhone agree, two iPhones do not mix. A recording does not get lighter: here only the choice is checked.
**Not here:** the "Automática" option (15).
