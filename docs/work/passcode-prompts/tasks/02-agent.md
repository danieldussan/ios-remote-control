# 02 Agent: type the saved PIN in the system prompt, once

**Start only if** `docs/work/passcode-prompts/spike.md` says **A** and the owner said yes. Its rule defines "prompt showing". Do not invent another one.

**Goal.** `complete_passcode` in the MCP → the agent types that iPhone's saved PIN only while the iOS passcode prompt is showing.

**Owns:** `rust/src/**`, `rust/tests/**`, `rust/Cargo.*`. **Not yours:** `rust/web/**`, `panel/**`, docs. No real iPhone and no `iphone` MCP.

## Contracts (copied)
- `Entry.complete_prompts: bool`, default false. `set_auto_unlock(id, false)` clears it in the same write. Status card: `"complete_prompts"`, always present; not in `Reported`.
- `PUT /api/devices/{id}/prompts` `{"enabled": bool}` → `{"ok": true}`, in the `typing` router group (account open and local only). Turning on: 409 `unlock_required` without automatic unlock, 409 `unsupported_model` unless `model::way()` is `Way::Swipe`.
- `POST /api/devices/{id}/prompt` `{}` → `{"completed": true}`, in the `control` group. New codes: `prompts_off` 409, `no_prompt` 409, `prompt_unknown` 503, `prompt_failed` 409, `locked` 409. The others exactly as in `unlock`.
- Activity: `{"kind":"prompt","by":"ai"|"person","outcome":"ok"|<code>}`, for every request on a known, connected iPhone. It counts as an action.
- Marker: the same `unlock/<id>.tried`. Empty = by the unlock; containing `prompt` = by this. Either one blocks both. Reading "unlocked" removes only the empty one. Saving the PIN removes any.

## Steps
1. **Contracts, own commit.** `config.rs` (`Entry`), `registry.rs` (`set_complete_prompts`, and the clearing in `set_auto_unlock`), `agent/state.rs` (`Card`, setter), `agent/fleet.rs`
   (the two places that call `set_auto_unlock`), `activity.rs` (`Kind::Prompt { by, outcome }`, like `Kind::Secret`), `tests/golden/status.json`.
2. **Marker. The trap of this task.** A prompt appears on an *unlocked* iPhone, and today two places delete the marker on any unlocked reading: `DeviceState::set_vitals`
   in `agent/state.rs` (also run by the periodic vitals) and the start of `unlock::run`. Left alone, a wrong PIN would be typed again seconds later.
   In `agent/unlock.rs` add `seen_unlocked(marker)`, which keeps a file containing `prompt` (and one it cannot read), and use it in both.
   In `set_vitals`, replace `set_unlock_failed(false)` by `sync_marker()`.
3. **Reading.** Turn the spike's rule into `Device::passcode_prompt() -> anyhow::Result<bool>` in `device/prompt.rs`, with the decision in a pure function.
   `true` only with the number pad, if the spike can tell. Add `Ask::Prompt(oneshot::Sender<bool>)` in `viewer/side.rs` (enum, `abandoned`, the match that answers), `agent/supervisor/replay.rs`
   (answers `false`), and `DeviceState::read_prompt()` next to `read_locked`. A failure or timeout is `None`. Remove the `idevice` feature the rule does not use.
4. **Sequence**, `agent/prompt.rs`: `trait PromptSteps: Steps { async fn prompt(&mut self) -> Option<bool>; }` and `run(steps, marker) -> Result<(), Failure>`:
   1. option off → `prompts_off`; not `Way::Swipe` → `unsupported_model`; marker exists → `prompt_failed`;
   2. `locked()`: `Some(true)` → `locked`, `None` → `lock_unknown`; `prompt()`: `Some(false)` → `no_prompt`, `None` → `prompt_unknown`;
   3. `take_turn()`, `check()`, `pin()` (the key store may take a minute), `watch()`, `check()`;
   4. write the marker with `prompt`; if it cannot be written, stop with `write`;
   5. **last thing before typing:** `prompt()` again, then `check()`. Not `Some(true)`, or refused → remove the marker, type nothing;
   6. send `Command::Secret(pin)` **once**. `Sent::No` → remove the marker, `no_prompt`. `Sent::Lost` → go on;
   7. up to 5 s, every 500 ms: `prompt() == Some(false)` → remove the marker, done. Otherwise `prompt_failed` and the marker stays.
   No home, swipe or tap here: they would close the prompt. No retry anywhere.
5. **Routes**, `agent/prompt_api.rs`. Reuse from `unlock_api.rs`, making it `pub(super)` instead of copying: `Iphone`, `Caller`, `Synced`, `valid_pin`, `answer`. `Iphone` needs to know which option `enabled()` and
   `check()` look at: a field, so turning off `complete_prompts` midway stops this and not the unlock. Hold `device.unlocking` and `api.thumbs.hold` as `unlock_api::run` does. Register both routes in `agent/api.rs`.
6. **MCP.** `phone/app.rs`: `complete_passcode()`, `POST` with `UNLOCK_WITHIN`; every error is an error (never `Ok(None)` like the unlock). `mcp.rs`: the tool, through `act` with `IfLocked::Stop`, description:
   > Escribe el código guardado de este iPhone en la confirmación de iOS que está en pantalla ("Ingresa el código del iPhone"), sin mostrártelo. Úsala solo cuando la captura ya pida el código, no mientras intenta Face ID; el teclado numérico no sale en la captura. Antes confirma con el usuario la acción que se autoriza. Es un solo intento: si falla, no insistas y avisa al usuario.

   Update `tests/golden/tools.json`.

## Tests (the ones that matter)
- `agent/prompt.rs`, with a fake like the one in `unlock.rs`: typed once when showing; **never** typed when `prompt()` is `Some(false)` or `None`, at the start or right before typing; never when locked, off, or a person takes control at any wait.
- A wrong PIN is typed once: again, after a restart, **and after `set_vitals` reads unlocked and `unlock::run` sees it open**. Saving the PIN allows one more.
- `tests/api.rs`: `PUT` refused remotely and without automatic unlock; turning automatic unlock off clears the option; refused requests are in the activity; the PIN is in no answer, log, status, activity or file (copy the check that ends `the_panel_and_the_ai_unlock_and_the_pin_is_typed_once`).
- `tests/mcp.rs`: the tool posts to `/api/devices/<id>/prompt` and passes the refusal on.

```bash
cd panel && bun install --frozen-lockfile && bun run build
cd ../rust && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

**Done:** that passes, and the only code that sends the PIN outside the unlock is step 4.6. The real-iPhone check is in `status.md`, later, with the owner.

**Out of scope:** iPad, approvals per use, app lists, tapping "Usar código", retries, a panel button.
