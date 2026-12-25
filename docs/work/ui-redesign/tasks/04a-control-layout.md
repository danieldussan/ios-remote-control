# 04a Viewer: the Control screen

Unit C. Owned: `rust/web/**`. Plain JS modules and CSS: no framework, no build. Skills: `ds-ux-polish`, `emil:emil-design-eng`.
Target: the Control screen of `docs/work/ui-redesign/mockups/01-ares-connect.html`, without its sidebar (the panel draws it; this page is an iframe beside it). It must also work opened on its own.

## Rules of this page
- CSP is `default-src 'self'`: no inline style or script, nothing from outside.
- Every file served is listed in `rust/src/viewer/http.rs`. Already there for you: `/tokens.css`, `/tabs.js`, `/states.js`, `/activity.js`, `/fonts/*.woff2`. Do not add others.
- `input.js`, `remote.js`, `keys.js`, `typing.js`, `video.js` and `fit.js` hold fixes that cost real bugs (one request in flight, tap vs. long press, never replaying, padding crop). Change only what this file asks.
- Buttons do not take the focus from the iPhone's keyboard (`setupView`): new ones must be in that list.

## Steps
1. `index.html` links `tokens.css`; `viewer.css` drops its own `:root` colours, uses the shared names and declares `@font-face` with **relative** urls (`fonts/…`): the cookie only covers `/d/{id}/`.
2. Header: name, then `iOS · link · battery`, a state chip with fps, and "Buscar" with `F3`, only inside the app.
3. Two columns: stage and a 320 px tool column. One column under 868 px of **this page's** width, which is the mockup's 1100 minus the sidebar. The stage always fits the height.
4. iPhone frame around the canvas. The rounded corners must not hide touchable content nor change the canvas box: `input.js` measures it.
5. Buttons under the iPhone: Inicio, Bloquear, Vol −, Vol +, Captura, Ampliar; on touch screens also Escribir (`#keyboard-open`).
6. `tabs.js`: accessible tabs (`role="tablist"`, arrows, Home/End, one tab stop) for Acciones, Texto and Actividad (empty until 04b).
   - Acciones: Guardar captura, Copiar captura, Escribir un secreto (inside the app), Pausar video (04b), Reiniciar conexión, Modo ligero as a switch, zoom (−, fit, +), Atajos.
   - Texto: today's clipboard both ways, the iPhone's language and Cambiar teclado. State the language as the system's, not as the keyboard's: it can be changed by hand.
7. "Este iPhone" card: connection, automatic unlock, last activity, and "Ajustes de este iPhone" → `settings` message.
8. Arrow keys on a focused tab belong to the tabs, not to the iPhone: extend `ownsKey`. F3 → `palette` message; add it to the help dialog. Remove the `ai` message and its button.
9. Phone, 390 px: the picture first, buttons in one row, tools below. No sideways scroll. The name of the iPhone is always readable (it was not before).
10. Texts in `i18n.js`, three languages.

## Nothing may be lost
Zoom, full screen, light mode (remembered), restart, save and copy capture, paste, fetch, language and retry, switch keyboard, on-screen keyboard, F1 F2 F4 F8 F9, Ctrl+V, Shift+Tab, reconnect after an expired session, AI notice.

## Gate
```bash
cd rust && for f in web/*.check.js; do bun "$f" || exit 1; done && cargo test --lib viewer
```
Then, with `serve --replay FILE --devices 3` (another port, another `IOSRC_CONFIG`): 968, 768 and 390 px wide, light and dark, by keyboard, inside the panel and alone.
Done: gate passes, and the list above is in the report, item by item. Commit: `feat(viewer): new control screen`.
Out of scope: locked, paused and activity (04b); Rust code.
