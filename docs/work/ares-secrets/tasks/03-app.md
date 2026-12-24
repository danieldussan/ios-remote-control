# 03: panel UI (part 1 of the app unit)

Same implementer and branch as [03b-desktop-docs.md](03b-desktop-docs.md). Can run in parallel with 01 and 02.

**Goal.** The user saves, replaces and deletes secrets, answers requests and controls the bypass in the app.

**Owned paths (both parts).** `panel/`, `desktop/`, `docs/mcp.md`, `README.md`, `README.en.md`.

**Out of scope.** `rust/`. Do not add a route or change the contract. Do not name any folder `secrets/`.

## Owner decisions (2026-12-24, override anything below that says otherwise)
> Si a 1 y 3, el 2 sigue el bypass activa hasta que lo deshabilite el usuario, los riesgos se seguridad son de los usuarios no de nosotros, asi que no ya depende de ellos cuidarse, asi que no nos metemos en eso

- Q1 limits accepted, shown in the app and docs. Q3 only the app window approves.
- Q2 changed: the bypass **stays on until the user turns it off**, across app restarts and account sign-out.
  It is still switched only by the user in the app window (no HTTP, MCP or CLI path). `serve` keeps it in the
  system key store (not a settings file), reads it at start, and writes it only from the owner stdin line.
  `reset` (account closed) still drops approvals and the pending request, not the bypass.
- Do not add further hardening against same-user code.

## Contract

Snapshot (WS), absent on an older agent:
`"secrets": {"owner": bool, "bypass": bool, "pending"?: {"id": "<32 hex>", "name": "PIN_CODE"}}`

| Route | Body | Answer |
|---|---|---|
| `GET /api/secrets` | - | `{"names":["PIN_CODE"]}` |
| `PUT /api/secrets/{name}` | `{"value":"..."}` | `{"ok":true}` |
| `DELETE /api/secrets/{name}` | - | `{"ok":true}` |

Errors: `{"detail": <Spanish>, "code": "bad_name"|"bad_value"|"bad_body"|"key_store"|"local_only"}`.
Name: `^[A-Z][A-Z0-9_]{0,63}$`. Value: 1 to 1024 bytes, never trimmed.

Decisions never go over HTTP. They are navigations that the desktop app cancels, as `ares-connect://update` is today:

```
ares-connect://secret/allow/<id>?k=<nonce>     ares-connect://secret/deny/<id>?k=<nonce>
ares-connect://secret/bypass/on?k=<nonce>      ares-connect://secret/bypass/off?k=<nonce>
ares-connect://secret/attention?k=<nonce>
```

The nonce is `window.__aresOwner`. Undefined means that the panel is in a browser, not in the app.

## Steps

Before writing UI, load the skills `ds-ui-stack` and `ds-ux-polish`. Reuse `Action`, `ErrorNote`, `theme.css` and the patterns of
`AccountSection.svelte` (inline confirmation, no browser dialogs).

1. `lib/agent.svelte.ts`: type `Secrets`, field in `Snapshot`, `api.secrets()`, `api.saveSecret(name, value)`, `api.deleteSecret(name)`.
   Add `code` to `ApiError`, so that messages are chosen by code and not by the agent's Spanish text.
2. `lib/secrets.ts` (a file, not a folder), pure and with a bun test: `validName`, `toName` (upper case, spaces and `-` to `_`), and
   `orderUrl(kind, id, nonce)`. `orderUrl` returns `null` without a nonce.
3. `components/SecretsSection.svelte`, in `Settings.svelte` after `Remote`, local only (`local_only` text otherwise):
   - List of names, each with Replace and Delete (Delete confirms inline). Empty, loading and error states.
   - Form: name, and value as `type="password"` with `autocomplete="new-password"`, `spellcheck="false"`, `autocapitalize="off"`. No "show" button.
     Clear the value from state on success, on failure and on unmount. Never log it.
   - Replacing says that the old value cannot be shown. An existing name typed as new says that it will be replaced.
   - `key_store` error: say that nothing was saved, and that the system needs a password store (Linux: GNOME Keyring or KWallet, unlocked).
   - Bypass switch, off by default, state read from the snapshot (never optimistic). Turning it on takes a second, explicit step with
     the warning below. Without a nonce or `owner: false`: disabled, with the reason.
   - A short "What this does not protect against" block (`<details>`), text below.
4. `components/SecretRequest.svelte`, mounted in `+page.svelte` outside `Settings`:
   - `<dialog>` with `showModal()`, so it covers the viewer iframe and the settings drawer. Opens when `pending` appears,
     closes when it goes, and starts over when the `id` changes.
   - Shows the name, that it will be typed **in the field selected on the iPhone now**, and that if the field shows its text the AI can read it.
   - Focus starts on Deny. Escape denies. Allow is disabled for the first 600 ms of each id, so that a key press or click meant for
     something else does not approve.
   - Allow and Deny set `location.href = orderUrl(...)`, then wait for the snapshot. If nothing changes in 3 s, show an error with Retry.
   - Without a nonce: no buttons, "Answer in the Ares Connect window on the computer". `owner: false` never has a `pending`.
   - On a new id, send `attention` once.
5. Bypass notice in `+page.svelte`: a row with the existing `.notice` look, visible while streaming (the header is hidden then), with
   `role="status"` and a "Turn off" button when there is a nonce. It cannot be dismissed.
6. `lib/i18n.ts`: every text in `es`, `en` and `pt` (the type requires the three). Neutral Spanish with "tú". English source:
   - Bypass warning: "While this is on, your AI and any program on this computer that uses Ares Connect can type any saved secret without
     asking you. It turns off when you close the app."
   - Limits: "Your AI never receives the value from Ares Connect. But it can read it if it is typed in a field that shows its text. A program
     running with your user on this computer could also read your system's password store or act as you. Save only what you accept under those conditions."
7. `lib/view.test.ts`: a snapshot with `secrets` gives the same view. New `lib/secrets.test.ts` for step 2.

## Test command

```bash
cd panel && bun install --frozen-lockfile && bun test && bun run check && bun run build
```

Look at it with `bun run dev` against a small Bun script in your scratch folder that serves `/api/*` and `/ws` with the contract above.
Use the skill `ds-dev-ports` first: the owner's app may be using 8765 and must not be stopped.
Check with the keyboard only, 420 px wide, light and dark, and reduced motion.

Continue with [03b-desktop-docs.md](03b-desktop-docs.md).
