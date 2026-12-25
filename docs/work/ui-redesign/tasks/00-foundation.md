# 00 Foundation: contracts, tokens and fonts

Runs alone, before the three units. One commit. It must leave every gate green and the UI as it is today.

## Owned
`rust/tests/golden/status.json`, `rust/src/agent/state.rs`, `rust/src/viewer/http.rs` (assets only), `panel/src/lib/{agent.svelte.ts,tokens.css}`, `panel/static/fonts/`, `rust/web/{tabs.js,states.js,activity.js,i18n.check.js}`, `scripts/notices.ts`.

## Steps
1. Golden: to the first iPhone add `"ios": "27.2.1", "battery": 80, "charging": true, "locked": false, "auto_unlock": true, "unlock_failed": false, "last_activity": 1766600000000`; to the second `"auto_unlock": false, "unlock_failed": false`.
2. `state.rs`: `#[derive(Default, Clone, PartialEq, Serialize)] struct Vitals { ios: Option<String>, battery: Option<u8>, charging: Option<bool>, locked: Option<bool> }`, flattened in `Card` with absent options skipped; `auto_unlock: bool`, `unlock_failed: bool`, `last_activity: Option<u64>`. Setters `set_vitals`, `set_auto_unlock`, `set_unlock_failed`, `set_last_activity` in the style of `set_busy` (publish only on change). Extend the golden test. Nobody calls them yet.
3. `agent.svelte.ts`: the same optional fields in `DeviceState`.
4. Fonts, from the npm packages (download once, commit the files; no dependency added):
   - `@fontsource-variable/schibsted-grotesk` 5.3.1: `schibsted-grotesk-latin-wght-normal.woff2`, `…-latin-ext-wght-normal.woff2`
   - `@fontsource/ibm-plex-mono` 5.3.2: `ibm-plex-mono-latin-400-normal.woff2`, `…-latin-500-normal.woff2` and both `latin-ext`
   - each `LICENSE` as `OFL-schibsted-grotesk.txt` and `OFL-ibm-plex-mono.txt`
5. `tokens.css`: only `:root { color-scheme: light dark; … }` with these, light then dark, as `light-dark()`:
   `--bg #eef2f8 #070c16` · `--panel #fff #0d1525` · `--panel-2 #f4f7fc #121c30` · `--line #dbe2ee #1f2c47` · `--fg #0b1220 #eaf2ff` · `--fg-2 #46536b #9aabc8` · `--sig #0a6f8a #24e6ff` · `--sig-fg #fff #041c39` · `--sig-soft #0a6f8a17 #24e6ff14` · `--ai #5b4fd1 #b6c0ff` · `--ok #137a48 #4fe39a` · `--warn #9a5b00 #ffc35a` · `--err #c0282d #ff7b80`. Also `--out: cubic-bezier(.23,1,.32,1)`, `--font: "Schibsted Grotesk", ui-sans-serif, system-ui, sans-serif`, `--mono: "IBM Plex Mono", ui-monospace, monospace`.
   No `@font-face` here: the relative paths differ, so the panel and the viewer each declare theirs.
6. `viewer/http.rs`: the asset table takes bytes (`include_bytes!`). Add `/tokens.css` from `panel/src/lib/tokens.css`, the six `/fonts/…woff2` from `panel/static/fonts/` (`font/woff2`), `/tabs.js`, `/states.js` and `/activity.js` (files with one comment line for now). Keep the CSP `default-src 'self'`. Adapt `every_file_the_page_asks_for_is_served` and make it look at `url("…")` in the CSS too.
7. `i18n.check.js`: also read `../../panel/src/lib/tokens.css` for the defined variables.
8. `scripts/notices.ts`: a `# Fonts` section with the two OFL files; fail if a `.woff2` has no licence next to it.

## Gate
```bash
cd panel && bun install --frozen-lockfile && bun test && bun run check && bun run build
cd ../rust && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
for f in web/*.check.js; do bun "$f" || exit 1; done
cd .. && bun test ./scripts
```
Done: gates pass, the screens look as before. Commit: `feat(ui): add shared tokens, fonts and status fields`.
Out of scope: any visible change.
