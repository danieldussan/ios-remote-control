# Contracts: passcode prompts

Valid only with spike verdict A. Landed first inside 02, in their own commit.

## Settings (`agent.json`, each device)
`complete_prompts: bool`, default `false`. `Registry::set_auto_unlock(id, false)` also sets it to `false`, in the same write.

## Status (`/api/status`, `/ws`, each device)
`"complete_prompts": bool`, always present. Not in the viewer's own info.

## Routes
| Route | Who | Body | Answer |
|---|---|---|---|
| `PUT /api/devices/{id}/prompts` | `typing` group: account open **and** this computer only | `{"enabled": bool}` | `{"ok": true}` |
| `POST /api/devices/{id}/prompt` | `control` group: account open | `{}` | `{"completed": true}` |

`PUT` with `true`: 409 `unlock_required` if automatic unlock is off; 409 `unsupported_model` if the model is not a Face ID iPhone.

`POST` errors, as `{"code", "detail"}`, `detail` in Spanish. The codes that exist keep their status:

| Code | Status | Meaning |
|---|---|---|
| `prompts_off` | 409 | the option is off |
| `no_prompt` | 409 | the PIN never left (the attempt is spent) |
| `pin_unproven` | 409 | the saved PIN has not opened this iPhone yet |
| `prompt_limit` | 409 | 3 confirmations used since the last automatic unlock with the PIN |
| `prompt_unsure` | 502 | the PIN left and no answer came: it may or may not have been typed; the attempt is spent |
| `prompt_failed` | 409 | an earlier attempt never ended (marker) |
| `locked` | 409 | the iPhone is locked: this is for the unlock |
| `lock_unknown`, `person_control`, `ai_busy`, `key_store`, `write`, `account_required`, `unknown_device`, `not_connected`, `unsupported_model` | as in `unlock` | same |

## MCP
Tool `complete_passcode`, argument `device` (optional, like the others). Answers `ok` or the `detail`. Never the PIN or its length.

## Activity
`{"kind": "prompt", "by": "ai" | "person", "outcome": "ok" | <code>}`. Recorded for every request on a known, connected iPhone, also refused ones.

## Marker
The same file as the unlock, `unlock/<id>.tried`. Empty: written by the unlock. Containing `prompt`: written by this.
- It exists, whatever it holds: neither the unlock nor this types.
- Reading "unlocked" removes the empty one, never the `prompt` one.
- The `prompt` one goes once the request ends; it stays only after a crash, until the owner saves the PIN again.

## Attempts left
`unlock/<id>.ok`: exists while the saved PIN is known to open the iPhone; holds how many confirmations are left. An automatic unlock that typed the PIN and opened it writes `3`. Each request rewrites it with one less before typing; if that fails, nothing is typed. Saving a PIN deletes it.
