# 03 Panel, log and docs

**Start only if** the spike verdict is **A** and the owner said yes.

**Goal.** The owner turns the option on per iPhone, understands what it risks, and sees each use in the activity log.

**Owns:** `panel/**`, `rust/web/**`, `README.md`, `README.en.md`, `docs/mcp.md`. **Not yours:** `rust/src/**`, `rust/tests/**`. Do not touch any iPhone.

## Contracts (copied)
- Each device in the status has `complete_prompts: boolean` (absent in an older agent: treat as false) and `auto_unlock`.
- `PUT /api/devices/{id}/prompts` `{"enabled": boolean}` → `{"ok": true}`, only on this computer. Errors `{"code","detail"}`: `unlock_required`, `unsupported_model`, `local_only`, `write`.
- Turning automatic unlock off turns this off too: the next status says so.
- Activity entry: `{"kind":"prompt","by":"ai"|"person","outcome":"ok"|<code>}`.

## Steps
1. `panel/src/lib/agent.svelte.ts`: `complete_prompts?: boolean` in the device type; `setPrompts(id, enabled)` next to `setUnlock`, with `PUT`.
2. `panel/src/lib/i18n/settings.ts`, es / en / pt:
   - `complete_prompts`: "Confirmar con el PIN dentro de las apps" / "Confirm with the PIN inside apps" / "Confirmar com o PIN dentro dos apps".
   - `complete_prompts_d`: "Tu IA podrá aprobar lo que una app pida confirmar con el código. Actívalo solo si confías en las apps de este iPhone." and its translations.
   - `complete_prompts_needs`: "Primero activa el desbloqueo automático." and its translations.
3. `panel/src/lib/components/ThisIphone.svelte`, right under the automatic unlock switch, reusing `Switch` and the existing `action`:
   - iPhone with `auto_unlock` on, on this computer: the switch, saved at once, with the `saved` toast.
   - `auto_unlock` off: the hint `complete_prompts_needs`, no switch.
   - Not on this computer: the `local_only` hint, as automatic unlock does. iPad or unsupported model: nothing.
   - An error shows in the `ErrorNote` that is there; add `unlock_required` to its messages. Block the switch while `action.busy`.
4. `rust/web/activity.js`: kind `prompt`. `ok` → `log_prompt_ok_ai` or `log_prompt_ok_person`; anything else → `log_prompt_failed`. In `rust/web/i18n.js`, es / en / pt:
   "La IA confirmó con el PIN" / "Confirmaste con el PIN" / "No se escribió el PIN o no funcionó en una confirmación".
   Add one assertion per line to `rust/web/activity.check.js`.
5. `docs/mcp.md`: a section after "Desbloqueo automático" and a row for `complete_passcode` where the tools are listed. Say: what it does, off by default, one attempt; after a failure the PIN
   must be saved again and automatic unlock also waits; it checks that the prompt is from iOS; **what it does not protect**: the AI can approve whatever an app really asks, and a
   hostile app could close the prompt while the PIN is being typed. State which iPhone and iOS it was tried on, from `spike.md`.
6. `README.md` and `README.en.md`: one line in the automatic unlock section.

## Test
```bash
cd panel && bun install --frozen-lockfile && bun test && bun run check && bun run build
cd .. && bun rust/web/activity.check.js && bun rust/web/i18n.check.js
```
Look at Settings in the browser with fake iPhones, never real ones: light, dark, 390 px, keyboard only.

**Done:** that passes, the switch cannot be turned on without automatic unlock, and the three languages are complete.

**Out of scope:** a button to complete a prompt from the panel or viewer, new components, asking for the PIN again.
