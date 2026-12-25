# 03b Viewer page and docs

Owned: `rust/web/**`, `docs/mcp.md`, `README.md`, `README.en.md`, `scripts/releases-readme.md`. Plain JS, no build step.
Do not add files to `rust/web/`: the list of served ones is in `rust/src/viewer/http.rs`, which unit 2 owns.

## Contract (excerpt)
- The page now lives at `/d/{id}/`. Its requests are relative (`fetch("info")`), so they keep working; do not add any that starts with `/`.
- Input while an AI is using the iPhone: `423 { "code": "ai_busy" }`.
- `POST take` with `{}`: 204 = control is yours; 503 = the AI did not let go.
- `GET info` → `{ "link", "busy": "ai" | "person" | absent }`.
- An iPhone nobody views is connected without video: the first picture may take a second or more.

## Steps
1. `remote.js`: `request` tells a 423 apart. The queue is dropped as with any failure, but instead of `action_lost` show the notice of step 2. Releases are never refused by the agent.
2. `index.html`, `ui.js`, `layout.css`: a notice over the bottom of the screen, "La IA está usando este iPhone" with the button "Tomar el control". `role="status"`; it must not take the focus or cover the dock. It appears on a 423 or when `info` says `ai`, and goes away when it no longer does. Ask `info` every 3 s, only while the page is visible.
3. The button uses `busy()` and `POST take`. 204 → hide and `done(..)`; otherwise `failed(..)`.
4. `video.js`: stay in `connecting` until the first picture, without flashing `reconnecting`. Check that nothing assumes a picture arrives at once.
5. Texts in es, en and pt in `i18n.js`.
6. `docs/mcp.md` (Spanish):
   - `list_devices`, the `device` parameter, and what happens without it when there are several.
   - Replace "puedes tocar tú también, pero no a la vez que la IA": now it takes turns, with "Tomar el control".
   - Secrets: the app names the iPhone; the approval is for that secret on that iPhone; the bypass covers all.
   - "Conexión" is per iPhone. The layout backup has the device id in its name.
   - Update a standalone MCP together with the app: a 1.x one does not take turns.
7. READMEs: several iPhones, up to 10, video only for the one being viewed. Do not claim anything the live check has not covered.

## Gate
```bash
for f in rust/web/*.check.js; do bun "$f" || exit 1; done
```
When unit 2 is merged, also `cd rust && cargo test viewer` (it checks that every file the page asks for is served) and look at the notice with `serve --replay FILE --devices 2`, wide and at 390 px, light and dark.
Done: gate passes. Commits: `feat(viewer): show when the AI is using the iPhone`, `docs: explain several iPhones`.
Out of scope: Rust code, panel.
