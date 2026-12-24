# Contracts

Frozen before the units start. A change here needs the orchestrator.

## Owner decisions (2026-12-24, override anything below that says otherwise)
> Si a 1 y 3, el 2 sigue el bypass activa hasta que lo deshabilite el usuario, los riesgos se seguridad son de los usuarios no de nosotros, asi que no ya depende de ellos cuidarse, asi que no nos metemos en eso

- Q1 limits accepted, shown in the app and docs. Q3 only the app window approves.
- Q2 changed: the bypass **stays on until the user turns it off**, across app restarts and account sign-out.
  It is still switched only by the user in the app window (no HTTP, MCP or CLI path). `serve` keeps it in the
  system key store (not a settings file), reads it at start, and writes it only from the owner stdin line.
  `reset` (account closed) still drops approvals and the pending request, not the bypass.
- Do not add further hardening against same-user code.

## Names and values

- Name: `^[A-Z][A-Z0-9_]{0,63}$`. Upper case only, since Windows ignores case.
- Value: 1 to 1024 bytes of UTF-8. Never trimmed.
- "Numeric": 1 to 64 ASCII digits, typed key by key. Anything else is pasted.

## HTTP on the agent (8765, access key cookie as today)

| Route | Body | Answer | Checks |
|---|---|---|---|
| `GET /api/secrets` | - | `{"names":["PIN_CODE"]}` sorted | access key |
| `PUT /api/secrets/{name}` | `{"value":"..."}` | `{"ok":true}` | local only |
| `DELETE /api/secrets/{name}` | - | `{"ok":true}`, also if absent | local only |
| `POST /api/secret/type` | `{"name":"PIN_CODE"}` | `{"ok":true}` | local only, active account |

`type` waits for the user up to 55 s. There is **no** route to approve, deny or change the bypass.

Errors: `{"detail": <Spanish text for people>, "code": <below>}`. `detail` holds at most the name, never a value,
never the text of a library error, never a piece of the body.

| Status | `code` | When |
|---|---|---|
| 400 | `bad_name`, `bad_value`, `bad_body` | invalid input |
| 403 | `denied` | user said no; the same name is refused without asking for 60 s |
| 403 | `no_answer` | 55 s without an answer |
| 403 | `local_only`, `account_required` | existing checks |
| 404 | `unknown_secret` | no such name |
| 409 | `busy` | another secret is waiting for approval |
| 409 | `no_app` | this agent was not started by the app, so nobody can approve |
| 500 | `key_store` | no usable key store, locked, or read-back failed |
| 502 | `typing_failed` | sent but not confirmed; the pasteboard is emptied now or on reconnecting |
| 503 | `not_connected` | the app is not streaming an iPhone |

Order for `type`: account, name exists, connected, approval, **account again**, connected, read value, type.

## Snapshot (`/ws` and `/api/status`)

New field, absent until `serve` sets it:

```json
"secrets": {"owner": true, "bypass": false, "pending": {"id": "<32 hex>", "name": "PIN_CODE"}}
```

`pending` is absent when nothing waits. `owner` says that the app started this agent.
`unsaved` is absent unless turning the bypass off could not be kept in the key store; it counts the failed tries
and goes away once one is kept. The retry is the same `bypass/off` order.

## App to agent: stdin, one JSON object per line

Read only when `IOSRC_EXIT_ON_STDIN_EOF` is set. Lines over 1024 bytes and unknown ones are ignored. EOF still ends the agent.

```json
{"secret":"decide","id":"<32 hex>","allow":true}
{"secret":"bypass","on":true}
```

- `decide` counts only if `id` is the one waiting now.
- Turning the bypass on lets the waiting request through. Secrets typed under the bypass are not remembered as approved.
- On Unix the app passes one end of a `UnixStream::pair()` as stdin, **not a pipe**.

## Panel to app: cancelled navigations

`k` is the nonce the app puts in `window.__aresOwner` (main frame only, new on every start).

```
ares-connect://secret/allow/<id>?k=<nonce>
ares-connect://secret/deny/<id>?k=<nonce>
ares-connect://secret/bypass/on?k=<nonce>      (and /off)
ares-connect://secret/attention?k=<nonce>      asks the system to highlight the window
```

`window.__aresOwner` missing means the panel is not in the app: show the request, without buttons.

## MCP tools

| Tool | Input | Answer |
|---|---|---|
| `list_secrets` (read only) | - | JSON array of names |
| `type_secret` | `name` | `ok`, or a tool error with the `detail` above |

Both are behind the account gate, like every tool.

## Rust types between units 01 and 02

```rust
// rust/src/secret.rs (01). No Debug, Display, Serialize or Clone.
pub struct Secret(Zeroizing<String>);
impl Secret {
    pub fn new(value: String) -> Secret;
    pub fn expose(&self) -> &str;
    /// Keyboard usages when it is 1 to 64 ASCII digits.
    pub fn digits(&self) -> Option<Vec<u8>>;
}
// rust/src/viewer/session.rs (01)
Command::Secret(Secret)
// rust/src/viewer/mod.rs (01): a clone of the sender the HTTP routes use
pub struct Viewer { pub sender: mpsc::Sender<session::Request>, /* ... */ }
```
