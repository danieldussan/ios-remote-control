# Plan: secrets the agent can use but never read

Spec: [spec.md](spec.md) (owner's, do not edit). Contracts: [contracts.md](contracts.md).
Limits to show the owner and review targets: [security.md](security.md). Progress: [status.md](status.md).

## Owner decisions (2026-12-24, override anything below that says otherwise)
> Si a 1 y 3, el 2 sigue el bypass activa hasta que lo deshabilite el usuario, los riesgos se seguridad son de los usuarios no de nosotros, asi que no ya depende de ellos cuidarse, asi que no nos metemos en eso

- Q1 limits accepted, shown in the app and docs. Q3 only the app window approves.
- Q2 changed: the bypass **stays on until the user turns it off**, across app restarts and account sign-out.
  It is still switched only by the user in the app window (no HTTP, MCP or CLI path). `serve` keeps it in the
  system key store (not a settings file), reads it at start, and writes it only from the owner stdin line.
  `reset` (account closed) still drops approvals and the pending request, not the bypass.
- Do not add further hardening against same-user code.

## Goal

The user saves a secret in the app. The agent asks for it by name; the `serve` process, and only it,
reads the value and types it on the iPhone after the user approves in the app window.

## Non-goals

- Changing `wab-register`, syncing, reading back, export or import (spec).
- Typing secrets with the app closed: approval needs the app, so the MCP's own iPhone session never types them.
- A new CLI command: scripts use the MCP tool.
- A master password. It is the only real defence against code running as the same user; owner's call (Q1).

## Design in one picture

```
AI --stdio--> mcp process --HTTP, access key, NAME only--> serve process --> iPhone
                                                             |  ^   ^
                              system key store <-- value ----+  |   | stdin (socketpair on Unix): decisions
                                                                |   |
          panel page <--WS: pending name, bypass, owner---------+  desktop app (Tauri)
              |                                                     ^
              +---- ares-connect://secret/...?k=<nonce> (cancelled navigation) ----+
```

- `access.key` is readable by an agent with a shell, so **no HTTP route approves or enables the bypass**.
- Decisions go panel -> Tauri (cancelled navigation, as "update" does today) -> `serve` over its stdin.
- The value never enters the MCP process and is never sent on a loopback route after it is saved.
- Approvals and the bypass live in memory: a file could be edited by the agent. Both end when the app
  closes or the account stops being active. "Session" = one run of the app's agent.

## Units

| # | Unit | Owned paths | Depends on | Done when |
|---|---|---|---|---|
| [01](tasks/01-phone-typing.md) | Private typing on the iPhone | `rust/src/secret.rs`, `rust/src/device/`, `rust/src/viewer/`, `rust/src/phone/input.rs` | - | A `Command::Secret` types digits by key, or pastes and empties the pasteboard, on every exit path |
| [02](tasks/02-agent.md) | Key store, approvals, API, MCP tools ([part 2](tasks/02b-agent-api.md)) | `rust/src/vault.rs`, `rust/src/agent/`, `rust/src/mcp.rs`, `rust/src/phone.rs`, `rust/src/phone/secret.rs`, `rust/src/viewer_client.rs`, `rust/tests/` | 01 | Contracts served; no route or tool approves |
| [03](tasks/03-app.md) | Panel UI, desktop bridge, user docs ([part 2](tasks/03b-desktop-docs.md)) | `panel/`, `desktop/`, `docs/mcp.md`, `README*.md` | contracts only | User can save, approve, deny and bypass in the app |

Shared files, edited in sequence and never at once: `rust/Cargo.toml`, `rust/Cargo.lock`, `rust/src/lib.rs` (01, then 02).

## Test commands

There is no `bun check` here. These are the CI commands. All passed on the base commit `d05e65f`
except desktop `clippy`, which was not run.

```bash
# panel (needed before rust: the panel is embedded in the binary)
cd panel && bun install --frozen-lockfile && bun test && bun run check && bun run build
# rust
cd rust && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
# desktop (needs the agent as sidecar, once)
t="$(rustc -vV | sed -n 's/^host: //p')"; mkdir -p desktop/src-tauri/binaries
cp rust/target/debug/ares-connect-agent "desktop/src-tauri/binaries/ares-connect-agent-$t"
cd desktop/src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

`rust/` and `desktop/` have separate target folders: run them at the same time with `-j` at half the cores each.

## Merge order

1. Commit these docs (contracts are frozen here; there is no shared code to land first).
2. 01 -> 02. 03 in parallel with both, against the contracts.
3. Integration check with `serve --replay`, then blind review ([security.md](security.md)), then the live check.

## Live check (real iPhone, owner present, a throwaway secret)

- [ ] Digits reach the lock screen keypad.
- [ ] A text secret is pasted whole, and the pasteboard reads empty afterwards. Tune `PASTE_SETTLE` if not.
- [ ] Cable pulled during a paste: the pasteboard is empty after reconnecting.
- [ ] Real key store: save, restart the app, type. Repeat with the keyring locked, and with no Secret Service.
- [ ] Windows and macOS: only compiled by the release workflow. Nobody has tested them; say so in the release notes.

## Risks

| Risk | Handling |
|---|---|
| Same-user code reads the key store directly | Cannot be prevented; written down and shown to the owner |
| An approved secret is typed into a visible field and read by screenshot | Cannot be prevented; the approval dialog says so |
| Paste is asynchronous: emptying too early pastes nothing, too late leaves a window | `PASTE_SETTLE`, live check |
| `set_text("")` may leave an empty item, not an empty pasteboard | Live check; the library has no clear call |
| macOS asks again for keychain access after each update (ad-hoc signature) | Documented |
| Folder named `secrets/` is blocked by the agents' permission rules | No path in this work uses that name |

## Questions for the owner (defaults apply unless told otherwise)

- **Q1.** Are the limits in [security.md](security.md) acceptable? Default: yes, shown in the app and docs.
- **Q2.** The bypass switches itself off when the app closes. Default: yes; remembering it would need
  storage that the agent could also write.
- **Q3.** Only the app window can approve, not the panel on another device. Default: yes.
