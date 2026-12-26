# 09 Release 2.2.0

**Goal.** Leave 2.2.0 ready on `main`. **No push and no tag**: the owner does that.
**By** the orchestrator, after the second blind review, QA, L4 and L5. **Example:** commit `41bcdd9` (release 2.1.0).

## Steps
1. Version `2.2.0` in `rust/Cargo.toml`, `rust/Cargo.lock` (only `ares-connect-agent`), `panel/package.json`, `desktop/src-tauri/Cargo.toml`, `desktop/src-tauri/Cargo.lock` (only `ares-connect`), `desktop/src-tauri/tauri.conf.json`.
2. `scripts/release-notes.md`, Spanish and English, same shape as today: Statistics, more stable slow connections, video levels and the automatic one, light captures for the AI with the app open, "Si usas el MCP instalado aparte, actualízalo también". Claim only what L4 and L5 showed, and only the levels that exist.
3. All gates:
   - `cd panel && bun install --frozen-lockfile && bun test && bun run check && bun run build`
   - `cd rust && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
   - `for f in rust/web/*.check.js; do bun "$f" || exit 1; done`
   - `bun test ./scripts`
   - The desktop app's, as in `.github/workflows/ci.yml`.
4. Delete `mockups/.serve.log`; commit `docs/work/weak-networks/` without it.

## Done
Gates pass and `rg -n '2\.1\.0' rust/Cargo.toml panel/package.json desktop/src-tauri/tauri.conf.json` finds nothing.
Commit: `build: release 2.2.0`
