# 15 Page and panel: "Automática"

**Goal.** Automatic can be chosen, and the person can see what it chose.
**Owns.** `rust/web/**`, `panel/**`, `README.md`, `README.en.md`. **Needs.** 13 and 14.

## Contract
- `POST quality` `{"level": "auto"}`; any other level turns it off.
- `info` and `/stats`: `auto: bool`, and `level`, the one in use now. An iPhone nobody chose for is in automatic.
- `/stats` `video.lag_ms`: number or `null`.

## Steps
1. Page: "Automática" first in the group, with the hint "Baja si la imagen se atrasa" / "Lowers if the picture lags" / "Diminui se a imagem atrasar" ("Automatic", "Automática"). While it is on, its hint also names the level in use: "Ahora: Ligera".
2. That text changes by itself: it is not a live region, and there is no toast for each change.
3. Nothing stored: send nothing, the agent is already in automatic. Update the check of the choice.
4. Panel, video card: "Calidad del video: Automática · Ligera", and a row "Retraso del video" with `lag_ms` ("—" when `null`), in the warning color from 1000 ms. The diagnosis gets both from `facts`.
5. READMEs: the line on the levels says that it adjusts by itself, and that choosing one turns that off.

## Tests and done
```
for f in rust/web/*.check.js; do bun "$f" || exit 1; done
cd rust && cargo test
cd panel && bun install --frozen-lockfile && bun test && bun run check && bun run build
```
`stats.test.ts`: automatic, fixed, `null` lag, slow lag. Look at it at 1200 and 390 px, light and dark, with the keyboard, es, en, pt. The hint must not move the layout when the level changes.
Commit: `feat: automatic video level on screen`
