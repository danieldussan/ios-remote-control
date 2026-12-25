# 04b Viewer: states, pause and activity

Unit C, after 04a. Owned: `rust/web/**`. Same rules: CSP `default-src 'self'`, no new served file.

## Contract (excerpt)
- `GET info` → `{ link, busy, ios?, battery?, charging?, locked?, auto_unlock, unlock_failed }`. Absent = unknown; unknown `locked` shows nothing. The page already asks every 3 s (`tools.js` `askInfo`).
- `GET activity` → `{ entries: [ { at (unix ms), kind, count, … } ] }`, newest first:

| `kind` | Fields | Text (es) |
|---|---|---|
| `used` | `by` | La IA usó el iPhone / Usaste el iPhone |
| `text` | `by` | La IA escribió un texto / Escribiste un texto |
| `app_opened` | `by`, `app` | La IA abrió {app} |
| `apps_moved` | `by` | La IA ordenó apps |
| `took_control` | `by` | Tomaste el control |
| `locked` | `by` | La IA bloqueó el iPhone / Bloqueaste el iPhone |
| `secret` | `name`, `outcome` | Secreto {name} escrito / no se escribió |
| `unlocked` | `by` | Se desbloqueó solo (ai) / Lo desbloqueaste (person) |
| `unlock_failed` | `by` | No se pudo desbloquear |
| `connected` | `link` | Conectado por {link} |
| `disconnected` | none | Se perdió la conexión |

- Message `{ iosrc: "unlock" }` to the panel: it calls the agent and shows the result. This page never handles a PIN.

## Steps
1. One place decides what covers the picture, a pure function in `states.js` (already served) with its check file (`states.check.js`, not served): session expired > unsupported > paused > reconnecting > locked > nothing. The AI card is apart: it goes above the picture and does not cover it.
2. Locked:
   - With `auto_unlock`: veil "iPhone bloqueado" with "Desbloquear" (inside the app) and **"Ver pantalla"**, which removes it until the next lock.
   - After `unlock_failed`: say the PIN did not open it and that it will not be tried again; "Ver pantalla" to do it by hand.
   - Without `auto_unlock`: no veil, only the chip "Bloqueado". The owner unlocks by hand from here today, and that must keep working.
3. Pause: aborts the stream and stops the reconnection loop in `video.js`; the agent closes the video after 3 s. The veil has "Reanudar video". While paused, buttons and tools still work, but touches on the covered picture and typed keys do not go through. `#fps` disappears. Not remembered across reloads.
4. `activity.js`: read when the tab opens and every 5 s while it is visible. A list with `<time>` (hour; the day too when it is not today), "× n" when `count` > 1. Build nodes with `textContent`: `app` and `name` come from outside. An unknown `kind` is skipped. Empty, loading and error states. A note says it is erased when the app closes.
5. "Última actividad" in the "Este iPhone" card, from the first entry, as relative time (`Intl.RelativeTimeFormat`).
6. Battery: the number and "cargando"; warning colour at 20 % or less, not by colour alone.
7. Texts in three languages.

## Gate
```bash
cd rust && for f in web/*.check.js; do bun "$f" || exit 1; done && cargo test --lib viewer
```
Then with the recording: pause and resume 5 times, an AI holding the iPhone, lock and unlock (needs unit A merged; before that, change the `info` answer in the browser), reduced motion.
Done: gate passes; every state seen in light and dark. Commit: `feat(viewer): locked, paused and activity states`.
Out of scope: unlocking itself, storing the log.
