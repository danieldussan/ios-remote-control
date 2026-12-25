# Blind review: UI 2.0 and automatic unlock

`8d0eb51` (base `60d9593`) | tier: high | reviewer: blind
Lenses: Risk (PIN, secrets, local-only routes), Resilience (races, timeouts, partial failure), Reliability (would a test catch it).
Verdict: **CHANGES_REQUESTED**

All findings come from reading the code; none was reproduced on a device or with a new test. No PIN leak and no path to a second typing of the PIN for the same lock was found.

## Findings

1. **Major | rust/src/agent/mod.rs:117-141 | The activity log survives sign-out or an account closure if the account was not open when the app started.**
   - Failure: "Guardar el registro" is on, and the app starts with an expired lease (`Checking` or `Offline`). The loop body runs once, skips the erase (`was_open` is false, state is not `SignedOut`), then waits only for `is_open`. A later sign-out, or a move to `Inactive`/`Suspended`, is never handled. `activity/<id>.json` and the restored entries stay, and the next account that signs in sees them.
   - Starting directly in `Inactive` or `Suspended` keeps the files too. Breaks criterion 11. The only test covers Active -> SignedOut.
   - Fix: react to every status change while closed; erase on `SignedOut`, `Inactive` and `Suspended`, and keep only for `Checking`/`Offline`/`SigningIn` at start.
   - Related: `viewer/http.rs` `input` and `take` add entries directly, without the account check in `DeviceState::record`. An input that ends just after the erase is recorded again, and `save` writes it to disk.

2. **Major | rust/src/agent/unlock_api.rs `set`, rust/src/agent/device_api.rs:153-173 | The PIN can stay in the key store with the option off or the iPhone removed, with no way to delete it from the app.**
   - Turn on: the PIN is stored, then writing `agent.json` fails (disk full), or the iPhone was removed while the key store prompt was open. The answer is `write`, and the stored PIN is not deleted.
   - Turn off: the key store is locked, so the flag goes off but the delete fails. `UnlockDialog.svelte` shows the "disable" button only while `enabled`, so the delete cannot be retried.
   - Remove: the delete fails, only a log line is written, and the route answers ok. The id is gone, so nothing refers to that PIN again.
   - Breaks criterion 15 and "option on <=> a PIN is stored".
   - Fix: delete the PIN when the flag write fails; keep a list of pending deletions (ids only) and retry at start; tell the owner when a removal left the PIN behind.

3. **Major | rust/src/agent/secret_api.rs `typed` | A secret can be typed on the lock screen after a slow approval.**
   - Failure: automatic unlock is on. The MCP confirms the iPhone unlocked, then `type_secret` waits up to 55 s for the owner. With a 30 s auto-lock the iPhone locks meanwhile. After the approval the code checks account, registration and control again, but not the lock, and sends the keys. The AI is told "ok".
   - If the secret is 4 or 6 digits it may count as a wrong passcode try, outside the one-attempt marker. Breaks criterion 14.
   - Fix: take a fresh lock reading right before sending `Command::Secret`; on "locked" refuse with a "look again" error.

4. **Major | rust/src/phone/app.rs `ensure_unlocked` | A timeout is treated as "nobody can say", so the AI's action goes to a locked iPhone.**
   - Failure: the key store asks for its password and nobody answers. The agent waits 60 s for it (`VAULT_TIMEOUT`), but the MCP's own 60 s (`UNLOCK_WITHIN`) started earlier and ends first. That error is not a `Refusal`, so it becomes `Ok(None)` and `act` sends the tap or text to the lock screen and reports ok.
   - Breaks criterion 14. The spec allows acting only for `lock_unknown` or no app running.
   - Fix: only a failed connection means "no app"; a timeout after connecting must stop the tool. Make the MCP limit longer than the agent's.

## Doubts

1. **iPhones with a home button (SE).** `model::way` gives every `iPhone*` the swipe from the bottom edge. On those models that gesture opens Control Center, so the only attempt may be typed with no keypad showing. `spike.md` lists them as not verified. Settle: try one, or do not offer unlock for those models.
2. **`/api/logs` after sign-out.** It is not behind the account check and is not cleared: up to 200 lines with device names, secret names with their outcome, and now "desbloqueado". The secret lines predate this change. Question for the owner: does criterion 11 cover this log?
3. **`x-ares-actor: ai` is trusted.** The agent does not check that the caller holds the lock file, so any client with the access key can start an unlock beside a working AI. Settle: decide whether holding the key is enough, or refuse when the lock file is free.

## Criteria checked

| Criterion | Result |
|---|---|
| 11 pictures: memory only, erased on closure and removal | OK: `thumbs.rs` `erase`/`reset`; captures in flight are dropped |
| 11 activity log: erased on closure | FAIL: finding 1 |
| 11 keep-log setting only on the computer | OK: `PUT /api/settings` is under `local_only` (`api.rs`) |
| 12 log content | OK: `activity::Kind` has no field for text, clipboard or coordinates |
| 13 off by default, per iPhone, PIN set only on the computer | OK: `config.rs` default; `PUT .../unlock` is under `local_only` and `open_only` |
| 14 unlock first, do not act on the lock screen | FAIL: findings 3 and 4 |
| 15 no PIN in answers, logs, files or `Debug` | OK: parsed by hand; `Secret` has no `Debug`, `Clone` or `Serialize` |
| 15 PIN deleted on off or removal | FAIL: finding 2 |
| 16 one attempt, also across restarts; never without a "locked" reading | OK: `unlock.rs` writes the marker before the last reading; a lost answer keeps it |
| 16 taking control stops the AI's unlock | OK: `check()` after each wait and right before typing |
| Task 05: only listed iPads are tapped | OK: `device/model.rs`; other iPads get `unsupported_model` |

Criteria 1-10 (screens, nothing lost) were not checked: outside the lenses given.

## Checks run by the reviewer

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`: exit 0; 231 passed, 2 ignored.
- `bun test src` in `panel`: 46 passed. The six `rust/web/*.check.js`: exit 0.
- Not run: panel type check and build, desktop build, anything on a real device.
- The owner's running app was not touched. No repository file was edited.
