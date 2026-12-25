# 02c Agent and MCP: automatic unlock

Unit A, after 02b. **Blocked until `docs/work/ui-redesign/spike.md` names a lock source and the waits.** Owned: `rust/**` except `rust/web/**`. Security-critical.

## Rules
- The PIN lives only in the OS key store. Never in a log, error, answer, file, `Debug` or the MCP process.
- Typed at most once per lock, also across restarts. Never typed unless a fresh reading says "locked".
- Opt-in per iPhone. Option on ⇔ a PIN is stored, so turning it on always needs the PIN.

## Contract (excerpt)
- `POST /api/devices/{id}/unlock` `{}`, account open → `{ "was_locked": bool }`: unlocked now. `x-ares-actor: ai` = holds the lock file; `person` = the panel.
- `PUT /api/devices/{id}/unlock`, account open + local → `{ "enabled": true, "pin": "1234" }` or `{ "enabled": false }`.
- Codes: `bad_pin` 400 (4 or 6 ASCII digits), `key_store` 500, `not_connected` 503, `ai_busy` 423, `person_control` 409, `locked` 409 (option off), `unlock_failed` 409, `no_keypad` 502 (nothing typed), `lock_unknown` 503.
- Status: `auto_unlock`, `unlock_failed`.

## Steps
1. `config.rs`: `Entry.auto_unlock: bool` (`serde(default)`). `registry.rs`: setter. 1.x ignores the field.
2. `vault.rs`: `keep_pin`, `pin`, `forget_pin` under `unlock-<id>`. Lowercase and `-` make it an invalid secret name, as with `bypass-mode`: `list_secrets` and `type_secret` cannot reach it. Read it back after writing, as `save` does.
3. `PUT`: parse by hand (`secret_api::field`), never the `Json` extractor. On: store the PIN, then the flag, then remove the marker. Off: flag first, then delete the PIN; if deleting fails answer `key_store` and stay off. Removing an iPhone deletes its PIN and marker.
4. New `agent/unlock.rs`: the sequence over a small trait (read lock, send command, wait) so that tests use a fake. One at a time per iPhone.
   1. Read the lock. Unlocked → remove the marker, `was_locked: false`. Unknown → `lock_unknown`.
   2. Option off → `locked`. Marker present → `unlock_failed`.
   3. Turn, as in `secret_api::typed`: `ai` already holds it; a person takes `person.turn()`. Listen to `person.taking()`: with `ai`, a "take" at any point stops the sequence.
   4. Read the PIN. Then `home`, wait, swipe up, wait: times from the spike. Read the lock during the wait: if it opened (Face ID), finish.
   5. Check again: account open, iPhone registered, option on, nobody took control. Write the marker `unlock/<id>.tried` next to `agent.json` with `write_private`; if that fails, stop.
   6. Read the lock once more. Only on "locked", send `Command::Secret(pin)`. Otherwise remove the marker and finish.
   7. Read the lock for up to 5 s. Unlocked → remove the marker, `was_locked: true`. Otherwise keep it and answer `unlock_failed`. If the link dropped while typing, the marker stays too.
5. The marker is also removed when the periodic reading says unlocked. `unlock_failed` in the status = the marker exists.
6. MCP (`mcp.rs` `act`, inside the turn), only if the entry has `auto_unlock`:
   - Skip when that iPhone was confirmed unlocked less than 20 s ago. iOS locks after 30 s at the earliest.
   - `lock` and the volume buttons never unlock; `lock` forgets the confirmation.
   - `was_locked: true` and the tool is `tap`, `swipe`, `type_text`, `type_secret` or `press_key`: **do not act**. Error: "el iPhone estaba bloqueado y ya se desbloqueó; no se hizo la acción: toma otra captura". The coordinates and the focus were those of the locked screen.
   - `launch_app`, `press_button home`, `move_to_folder`: go on.
   - `unlock_failed`, `no_keypad`, `locked`, `person_control`: stop with a message for the user. `lock_unknown` or no app running: act as today.
7. Activity: `unlocked` / `unlock_failed` with `by`. Recording mode: `Command::Secret` opens the fake lock when the PIN is `123456`.

## Tests (fake steps and clock)
Success; Face ID before typing → PIN never sent; wrong PIN → one send, a second call sends nothing, also with a new instance over the same folder; seen unlocked → allowed again; new PIN → allowed again; "take" in each wait → not sent; unknown lock → not sent; marker cannot be written → not sent; two calls at once → one send; `PUT` remote → 403; the PIN is not in any body, log line, activity entry or file of the folder; `secret/type` with `unlock-<id>` → `bad_name`; MCP: tap after an unlock is not sent, `launch_app` is, `lock` does not unlock.

## Gate
```bash
cd rust && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```
Done: gate passes; the live steps are in `status.md`. Commit: `feat(agent): unlock an iPhone with its PIN`.
Out of scope: alphanumeric passcodes, unlocking after a reboot, unlocking for a screenshot.
