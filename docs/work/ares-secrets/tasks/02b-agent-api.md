# 02b: snapshot, API and MCP tools (part 2 of the agent unit)

After [02-agent.md](02-agent.md), same implementer, same owned paths and rules.

## Owner decisions (2026-12-24, override anything below that says otherwise)
> Si a 1 y 3, el 2 sigue el bypass activa hasta que lo deshabilite el usuario, los riesgos se seguridad son de los usuarios no de nosotros, asi que no ya depende de ellos cuidarse, asi que no nos metemos en eso

- Q1 limits accepted, shown in the app and docs. Q3 only the app window approves.
- Q2 changed: the bypass **stays on until the user turns it off**, across app restarts and account sign-out.
  It is still switched only by the user in the app window (no HTTP, MCP or CLI path). `serve` keeps it in the
  system key store (not a settings file), reads it at start, and writes it only from the owner stdin line.
  `reset` (account closed) still drops approvals and the pending request, not the bypass.
- Do not add further hardening against same-user code.

## Contract

| Route | Body | Answer | Checks |
|---|---|---|---|
| `GET /api/secrets` | - | `{"names":[...]}` sorted | access key |
| `PUT /api/secrets/{name}` | `{"value":"..."}` | `{"ok":true}` | local only |
| `DELETE /api/secrets/{name}` | - | `{"ok":true}`, also if absent | local only |
| `POST /api/secret/type` | `{"name":"..."}` | `{"ok":true}` | local only, active account |

Errors are `{"detail": <Spanish>, "code": <code>}`: 400 `bad_name` `bad_value` `bad_body`; 403 `denied` `no_answer`;
404 `unknown_secret`; 409 `busy` `no_app`; 500 `key_store`; 502 `typing_failed`; 503 `not_connected`.
`local_only` and `account_required` come from the existing middleware.

Snapshot field, omitted while `None`:
`"secrets": {"owner": bool, "bypass": bool, "pending": {"id","name"}}`, with `pending` omitted when nothing waits.

## Steps

1. `agent/state.rs`: put `secrets` into the snapshot the way `account` is: kept by `Shared`, added only in `compose`.
   The test that expects exactly `{"stage":"starting","account":{...}}` must pass unchanged.
   Add `typist: Mutex<Option<mpsc::Sender<session::Request>>>` with a setter and a getter.
2. `agent/supervisor.rs`: set the typist from `viewer.sender` when the viewer is announced (`stream` and `replay`), and clear it
   after `viewer.close()`.
3. Account closed: wherever `Shared` learns that `gate::is_open` became false, call `approvals.reset()`. One small task in
   `serve` over `shared.watch_account()` is enough. The route below checks again by itself.
4. `agent/secret_api.rs`, wired in `api.rs`. `Api` gains `vault: Arc<Vault>` and `approvals: Arc<Approvals>`.
   - `PUT` and `type` take `Bytes` and parse by hand. The `Json` extractor quotes the body in its errors.
   - Vault calls block and may show a system prompt: `spawn_blocking`, with a 60 s limit that maps to `key_store`.
   - `PUT` and `DELETE` call `approvals.forget(name)`.
   - `type`, in this order: name is saved; typist present, else `not_connected` (do not bother the user for nothing);
     `approvals.ask`; `gate::refusal` again; typist again; read the value; send `Command::Secret`; wait for `done`, bounded by 15 s.
     `try_send` failing is `not_connected`; `done` dropped or late is `typing_failed`.
   - Log the name and the result with `shared.log`: under the bypass this is the only trace the user has.
   - `type` needs both middlewares, `open_only` and `local_only`.
5. `agent/mod.rs`: build `Vault` with `SystemStore` and `Approvals`; publish the first `secrets` value before serving.
6. `phone/secret.rs`: `Phone::secret_names()` and `Phone::type_secret(name)`, over HTTP to `agent_url` with `access.key`, as
   `viewer_client.rs` does (`proxy(None)`, no redirects). Give its `http()` a timeout parameter: 5 s today, 140 s for `type`,
   which covers the approval, the key store and the typing. Turn off `http_status_as_error` to read `detail`.
   App not reachable: `abre la app Ares Connect: ella guarda y escribe las claves`. Percent-encoding is not needed: the name goes in the body.
7. `mcp.rs`: tools `list_secrets` (read only) and `type_secret { name }`, both through `self.run`, so the account gate covers them.
   Descriptions in Spanish like the rest. `type_secret` must say: it types in the focused field; the user may have to approve
   in the app; never ask the user for the value; check that the field is the right one and hides what is typed.
   Add one line to `INSTRUCTIONS`: for passwords and codes use `list_secrets` and `type_secret`.
8. `tests/golden/tools.json`: add both tools and the new instructions. `tests/mcp.rs`: add both to the signed-out list.
9. `tests/api.rs` with a `HashMap` store, a fake typist and `Approvals`:
   - `type` joins the gated list, and is refused through remote access; so are `PUT` and `DELETE`.
   - A foreign `Origin` cannot `PUT`, `DELETE` or `type`.
   - Allow, deny and no answer; `no_app` without owner; nothing reaches the typist unless allowed.
   - Account closed while waiting, then approved: refused, nothing typed.
   - Client disconnects while waiting: `pending` disappears.
   - **Leak test**: with a unique value, run every route, including malformed bodies such as `"VALUE"` and `{"value":["VALUE"]}`, a failing
     store and a failing typist. The value is in no answer, snapshot, log line or file of the settings folder.
   - **No approval route**: with the right key, `POST`, `PUT` and `DELETE` on `/api/secret/approve`, `/allow`, `/decide` and `/bypass`, plus text sent
     on `/ws`, leave `pending` and `bypass` as they were.
10. `tests/`: run the real binary with `serve --port 0`, a temporary `IOSRC_CONFIG` and a piped stdin; send the bypass line and see it in
    `/api/status`. Without the variable, the same line changes nothing. This test must not save or read any secret.

## Test command

```bash
cd panel && bun install --frozen-lockfile && bun run build   # once: the binary embeds it
cd rust && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
cd rust && cargo test -- --ignored real_key_store            # only by hand: it may open a system prompt
```

Optional, may lack a C toolchain here: `cargo check --target x86_64-pc-windows-gnu`. Otherwise the manual run of the `release`
workflow compiles Windows and macOS.

## Done when

- Both commands pass, and `grep -rn "\.decide(\|set_bypass(" rust/src` shows `agent/owner.rs` as the only caller outside tests.
- `bun scripts/notices.ts` accepts the new licences, or the report says it was not run.
- The report lists what was not verified: Windows, macOS, locked keyring, no Secret Service.
