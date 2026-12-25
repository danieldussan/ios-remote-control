# 02a Agent core: registry file, USB by UDID, lock

Owned in this unit: `rust/**` except `rust/web/**` and `rust/src/bin/probe.rs`. First of four files (02a → 02d), one commit each. The app must still work with one iPhone after this one.

## Contract (excerpt)
`agent.json`:
```json
{ "viewer_port": 8766,
  "devices": [ { "id": "a1b2c3d4", "name": "iPhone de Ana", "udid": "0000-A", "mode": "auto", "host": "100.1.1.1", "port": 49152 } ],
  "mode": "auto", "host": "100.1.1.1", "port": 49152, "udid": "0000-A", "name": "iPhone de Ana" }
```
- `id`: 8 lowercase hex, random, stable. `udid: null` = unassigned: takes the first cable iPhone no other entry has. At most one unassigned; `devices` is never empty (default: one unassigned); at most 10; unique ids and UDIDs.
- Top-level `mode/host/port/udid/name` mirror `devices[0]` on save (1.x reads them) and are ignored on load when `devices` exists.
- No `devices` → migrate: one entry from the top-level fields, new id, saved once at `serve` start; the old file is kept as `agent.v1.json`. Until then readers use the id `default`.
- Exists but does not parse → renamed to `agent.bad.json` before defaults are written.

Lock, in `locks/` next to `agent.json`: `<id>.lock` (exclusive OS lock) and `<id>.person` (unix ms; while in the future, an AI must release and refuse).

## Steps
1. `src/config.rs` is 302 lines: move the 1.x folder migration and its tests to `src/config/folder.rs` unchanged.
2. `config.rs`: `Entry { id, name, udid, mode, host, port }` and `Config { viewer_port, devices }`. Load through a private raw struct that also has the 1.x fields. Keep `Config::load(path)` read-only.
3. `src/registry.rs`: `Registry { path, config: Mutex<Config>, changed: watch::Sender<..> }` with `open` (migrates), `list`, `add(udid, name)`, `rename`, `remove`, `set_connection`, `claim(id, udid, name)`. It is the **only writer**: `write_private` names its temporary file by pid, so two writers in one process would clash. Errors: `Limit`, `Duplicate`, `Unknown`.
4. `src/device/lockdown.rs`: `cable()` returns the first iPhone on USB. Give `cable, provider, present, detect, developer_mode, reveal, enable, accept` a `&Which`: `Udid(String)` or `Unclaimed(Vec<String>)` (UDIDs to skip). Add `attached() -> Vec<String>`.
5. `src/agent/devmode.rs`: `Usb` holds which entry it serves and reads `Which` from the registry on each call. `src/device/pairing.rs`: `pair_usb` passes its UDID to `lockdown::provider`.
6. `src/device/ddi.rs`: a static `tokio::sync::Mutex<()>` around everything after "not installed". The temporary folder is named by pid, and a re-download deletes the cache another iPhone may be reading. `ponytail:` installs one at a time.
7. `src/turn.rs`, the lock, with std only (`File::try_lock`, Rust 1.89+):
   - `Turn::try_take(dir, id) -> io::Result<Option<Turn>>`; dropping it releases.
   - `person_until(dir, id)`, `set_person(dir, id, until)`. An unreadable file means nobody.
   - `AiTurns`: a map id → `Turn` + last use + actions running. `begin(id)` fails if a person is in control (and releases), waits up to 3 s for the lock, and returns a guard. A lock is dropped 30 s after its last guard, never while one is alive.
   - Ids become file names: accept only `default` or 8 hex.
8. Adapt `api.rs`, `supervisor.rs`, `phone.rs`, `main.rs` to use `devices[0]` for now. `devmode` on the command line takes the first iPhone on the cable, as today.

## Tests (next to the code)
- 1.x file (USB without UDID; auto with host and UDID) → one entry with the same values, `agent.v1.json` equal to the original, second open changes no id.
- Mirror fields follow `devices[0]`; a broken file ends up in `agent.bad.json`; the 11th and a repeated UDID are refused; removing the last leaves one unassigned.
- Lock: a second `try_take` in the same process and in a child process fails; it works after drop; `set_person` makes `begin` fail and release; the 30 s release (paused time).

## Gate
```bash
(cd panel && bun install --frozen-lockfile && bun run build)   # once per worktree
cd rust && cargo fmt --check
CARGO_TARGET_DIR=target/clippy cargo clippy --all-targets -- -D warnings & a=$!
cargo test & b=$!
wait $a && wait $b
```
Done: gate passes; `serve --replay` works with a 1.x `agent.json`. Commit: `feat(agent): keep a registry of iPhones and a lock for each`.
Out of scope: more than one session at a time, new routes, MCP parameter.
