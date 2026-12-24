# 03b: desktop bridge and user docs (part 2 of the app unit)

After [03-app.md](03-app.md), same implementer and owned paths.

**Goal.** The app window is the only thing that can tell the agent to approve or to enable the bypass.

## Owner decisions (2026-12-24, override anything below that says otherwise)
> Si a 1 y 3, el 2 sigue el bypass activa hasta que lo deshabilite el usuario, los riesgos se seguridad son de los usuarios no de nosotros, asi que no ya depende de ellos cuidarse, asi que no nos metemos en eso

- Q1 limits accepted, shown in the app and docs. Q3 only the app window approves.
- Q2 changed: the bypass **stays on until the user turns it off**, across app restarts and account sign-out.
  It is still switched only by the user in the app window (no HTTP, MCP or CLI path). `serve` keeps it in the
  system key store (not a settings file), reads it at start, and writes it only from the owner stdin line.
  `reset` (account closed) still drops approvals and the pending request, not the bypass.
- Do not add further hardening against same-user code.

## Why it is built this way

An agent with a shell can read `access.key`, so HTTP cannot carry a decision. The app starts `serve` as a child and holds its stdin.
A pipe is not enough on Linux: any process of the same user can open `/proc/<pid>/fd/0` and write to it (tested). A Unix socket
cannot be reopened that way (`ENXIO`, tested), so stdin must be one end of a socket pair.

## Contract

One JSON object per line on the agent's stdin; EOF ends the agent, as today:

```json
{"secret":"decide","id":"<32 hex>","allow":true}
{"secret":"bypass","on":true}
```

From the page, as navigations to cancel (`k` must equal the nonce):

```
ares-connect://secret/allow/<id>?k=<nonce>     ares-connect://secret/deny/<id>?k=<nonce>
ares-connect://secret/bypass/on?k=<nonce>      ares-connect://secret/bypass/off?k=<nonce>
ares-connect://secret/attention?k=<nonce>
```

## Steps

1. `desktop/src-tauri/src/agent.rs`: keep the child together with the writing end.
   - Unix: `UnixStream::pair()`; the child gets `Stdio::from(OwnedFd::from(theirs))`. Windows: `Stdio::piped()` and `child.stdin.take()`.
     Store it as `Box<dyn Write + Send>`.
   - Both spawn branches (sidecar and development) use the same helper.
   - `stop_child` drops the writing end first: that is the EOF the agent waits for. Make sure that no copy of our end stays open:
     std sets close-on-exec on the pair, and `Command` must drop its copy of the child's end.
   - `tell(&self, order: &Order) -> bool`: writes one line and flushes; false without a child or on error. Give the socket a 1 s write timeout:
     this runs on the window's thread.
   - Tests on Unix with a small `sh` child: a line arrives; dropping our end gives EOF; on Linux, opening `/proc/<pid>/fd/0` fails.
2. `desktop/src-tauri/src/links.rs`: `Navigation::Secret(Order)`, with `enum Order { Decide { id, allow }, Bypass(bool), Attention }`.
   `route(url, nonce)` returns it only for an exact path, an `id` of 32 lower-case hex digits and an equal nonce. Anything else under
   `ares-connect://secret` is cancelled and ignored: neither `Stay` nor handed to the system browser. Build the JSON with
   `serde_json`, never with `format!`.
   Tests: each valid URL; no nonce, wrong nonce, extra path parts, upper-case or short id, `%0a` in the id.
3. `desktop/src-tauri/src/main.rs`:
   - Nonce: `uuid` v4, simple format. `uuid` is already in the lock file through Tauri; add it with `features = ["v4"]`.
   - `.initialization_script(...)`, which runs in the main frame only. **Not** `initialization_script_for_all_frames`: the viewer iframe must not see it.
     The script sets `window.__aresOwner` only when `location.origin` is `http://127.0.0.1:8765`.
   - `on_navigation`: `Secret(Attention)` calls `request_user_attention`; the others call `Agent::tell`. Always return `false`.
   - Never print the URL or the nonce.
   - If the agent was already running, the app has no child: `tell` returns false, the agent reports `owner: false`, and the panel says so.
4. After an update that failed (`update.rs`, `replace`), `agent.start()` must create a new channel. Check that `Agent` handles stop then start.
5. Docs. `docs/mcp.md` and `README.md` are in Spanish and stay so (neutral, "tú"); `README.en.md` in English.
   - `docs/mcp.md`: both tools in the table, a section on saving and using a secret, and a section with **every** limit in
     `../security.md`, "What cannot be guaranteed", in plain words. State that the app must be open and streaming.
   - Correct what stops being true there: "No puede desbloquear el iPhone".
   - macOS asks again for access to the keychain after an update. Windows and macOS are not tested.
   - READMEs: two or three lines and a link.

## Test command

```bash
(cd panel && bun install --frozen-lockfile && bun run build) && (cd rust && cargo build)
t="$(rustc -vV | sed -n 's/^host: //p')"; mkdir -p desktop/src-tauri/binaries
cp rust/target/debug/ares-connect-agent "desktop/src-tauri/binaries/ares-connect-agent-$t"
cd desktop/src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

## Done when

- Those commands and the panel ones pass.
- After merging with 02, in the real window: allow, deny, bypass on and off, and closing the app ends the agent within 5 s.
- In a normal browser at `http://127.0.0.1:8765`, the same request shows no buttons.
- The report says what was not tested: Windows and macOS windows, and whether `request_user_attention` does anything on the owner's compositor.
