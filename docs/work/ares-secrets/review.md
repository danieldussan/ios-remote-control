# Blind review: ares-secrets

`ecd819576c90c10cebf97403bf49138c09380604` against `04b8b2b` | tier: high | reviewer: blind
Lenses: Risk (approval boundary, secret values), Resilience (key store failures, cut links), Reliability (tests on those paths).

**Verdict: CHANGES_REQUESTED** (1 blocker, 1 major, 1 minor)

## Findings

### 1. Blocker | `rust/src/vault.rs:14-15`, `:167-178` | On Windows an HTTP call can enable the bypass
The bypass is kept as user `bypass` in the same service as the secrets. The comment says no secret can have that name
because it is lower case, but `BYPASS` is a valid secret name and Windows ignores case:
- the crate builds the target as `{user}.{service}` (`windows-native-keyring-store-1.1.0/src/cred.rs:34-58`);
- Microsoft's `CREDENTIALW` page says of `TargetName`: "This member is case-insensitive".

So `bypass.app.aresbot.connect` and `BYPASS.app.aresbot.connect` are one credential.

Failure: an agent with the access key sends `PUT /api/secrets/BYPASS {"value":"x"}`. At the next app start
`Vault::bypass()` finds an entry (`is_some()`, any value counts), `restore()` runs, and every secret is typed without
asking. This breaks criterion 5 and the "no HTTP, MCP or CLI path" owner decision. It is a plain API call, not the
accepted same-user key store limit. An innocent user who saves a secret called `BYPASS` gets the same result.
The reverse also fails: turning the bypass off deletes that secret, and `DELETE /api/secrets/BYPASS` turns off the kept bypass.

Fix: use a key that cannot match any secret name when case is ignored (for example `bypass-mode`; `-` is not valid in
names) or a separate service. Add a test with a case-insensitive `KeyStore`; the current one uses a case-sensitive
`HashMap`, so it cannot see this.

Evidence limit: from the crate source and Microsoft's documentation; not run on Windows.

### 2. Major | `rust/src/agent/owner.rs:49-54` | A bypass that the user turned off can come back on
`heard` turns the bypass off in memory and publishes that, then deletes the kept entry. If the delete fails, the only
trace is a log line. The panel shows it off, with no error.

Failure: bypass on, keyring locked (or its unlock prompt dismissed), user clicks "Turn off". `keep_bypass(false)` returns
`Unusable`, the panel says off. Next start with the keyring unlocked: `restore()` turns it on again and secrets are typed
without asking. The user's last decision is lost and it fails open (criterion 4, attack point 7). Quitting while the
prompt is open gives the same result.

Fix: publish the failure in the snapshot and show "off for now, could not be saved", with a retry. Test it with the
`broken` store, which no `owner.rs` test uses today.

### 3. Minor | `rust/src/mcp.rs:189-201`, `rust/src/phone/secret.rs:33-58` | Cancelling the MCP call does not withdraw the request
The action runs in `spawn_blocking`, and the HTTP call in another one. Neither stops when its caller is dropped, so the
agent never sees a disconnect and `Withdraw` does not run.

Failure: the user interrupts the AI while the approval is open. The dialog stays for up to 55 s; pressing Allow still
types the secret into whatever field is focused by then, and the name stays approved for the session. The withdrawal works for direct
HTTP callers only (attack point 5, "after the caller left").

Fix: make this request with a client whose connection closes when the future is dropped, and select on the MCP cancellation.

## Doubts

1. **Clearing the pasteboard is never confirmed.** `set_text` discards the content of `SET_REPLY`
   (`idevice/.../pasteboard.rs:339-341`), so a refusal by iOS would count as cleared and `PASTEBOARD.leave()` would open
   `GET /clipboard` again. Settle it on a real iPhone, locked and unlocked: paste a secret, then read the pasteboard.
2. **A clear that always fails may block all input.** `inputs` starts with `clear_secret(...).await?`
   (`viewer/session.rs`), so an error ends the session before any input is accepted, and the next session starts the same
   way. If the service fails on a locked iPhone, a text secret sent there could leave it uncontrollable until it is
   unlocked by hand. Settle it with the same live test on the lock screen.
3. **macOS is unverified.** I did not compile or run it. For Windows, only the agent library was type-checked.

## Acceptance criteria

| # | Result | Evidence |
|---|---|---|
| 1 | Pass | `tests/api.rs` `secrets_are_saved_listed_and_removed`; hand-made parse errors, `Unusable` has no payload, `Secret` has no `Debug` |
| 2 | Pass in code, live check pending | `device/input.rs` `paste_then_clear`, `session.rs` `clear_secret`; doubts 1 and 2 |
| 3 | Pass, except cancelled MCP calls | `approvals.rs` tests; finding 3 |
| 4 | **Fail** | finding 2 |
| 5 | **Fail on Windows** | finding 1; no other path to `decide` or `set_bypass` found |
| 6 | Pass | `Vault::save` reads back; `a_store_that_loses_or_refuses_writes_adds_no_name` |
| 7 | Pass | `open_only` on the route, checked again after the approval in `secret_api.rs` `typed` |
| 8 | Partly verified | Linux tests pass, Windows library type-checks, macOS not checked; Spanish and English texts not compared one by one |

## Attack points from security.md

1. Other paths to `decide` or `set_bypass`: only finding 1. Without the app, `owner` is false and typing is refused.
2. Values surfacing: none found in replies, errors, logs or snapshots.
3. Clipboard race: the guard covers before, during and after, and stays closed across reconnects. Depends on doubt 1.
4. Exits of the paste: timeout, cut link, codec change, restart and sign-out keep the pending clear, since `Held` outlives
   the flow (`supervisor.rs:110`). On app exit there is one attempt of 500 ms; if it fails, the record is lost with the process.
5. Approval confusion: ids are matched, replacing a secret or closing the account drops the request. Only finding 3.
6. Bridge: exact nonce and id checks, one JSON line per order. The script also checks the origin, so the viewer frame does not get the nonce.
7. Fail closed: saving does; turning the bypass off does not (finding 2).
8. Remote access: save, delete and type are all behind `local_only`; only the list is open.

## Checks run

- `cargo test` in `rust`: 144 passed, 0 failed, 2 ignored (one is the real key store test, not run on purpose).
- `cargo clippy --all-targets`: finished without warnings in the output seen.
- `cargo check --lib --target x86_64-pc-windows-gnu`: passes.
- `cargo test` in `desktop/src-tauri`: 13 passed. `bun test` in `panel`: 17 passed. `bun run check`: 0 errors.
- Not done: real iPhone, real key store, Windows or macOS run, desktop app window.

