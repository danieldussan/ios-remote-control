# Security: what holds, what does not, what to attack

## Who can call what

Assume an agent with a shell as the same user. It can read `~/.config/ares-connect/access.key`.

| Interface | Reachable by that agent | Can approve or enable the bypass |
|---|---|---|
| MCP tools | yes | no: no such tool |
| HTTP and WS on 8765 | yes, with the access key | no: no such route |
| Viewer on 8766 | yes, token is in `/api/status` | no |
| Panel opened in a normal browser | yes | no: `ares-connect://` only means something inside the app window |
| `/proc/<agent>/fd/0` (Linux) | yes | no: a socket cannot be reopened. **A pipe can: tested on this machine**, hence the socketpair |
| Page inside the viewer iframe | only by taking its port | no: it lacks the nonce of the main frame |

## What cannot be guaranteed (show to the owner)

Approval stops an agent that uses the interfaces it was given, including one tricked by text on screen.
It does not stop code written to attack, running as the same user:

1. **Read the key store directly.** On Linux any program of the user can ask an unlocked keyring
   (`secret-tool lookup ...`). Windows Credential Manager is the same. macOS asks the user first.
2. **Start its own agent** and hold its stdin, as the app does. That agent would obey it.
3. **Click for the user**: synthetic input (X11, Windows, macOS with Accessibility permission).
4. **Replace or debug the app**, open WebView debugging, take over port 8765 before the app starts, or
   read memory where the system allows it. On Windows it can also duplicate the stdin handle.
5. **Read the value from the iPhone.** Once approved, the agent chooses where it is typed: in a visible
   field, a screenshot shows it. For less than a second a pasted text is also on the iPhone pasteboard,
   where a program with its own connection to the iPhone, or Apple's shared clipboard, could take it.
6. **Replace or delete** a secret with the access key. It gains no value from that, and it drops the approval.
7. **Plain text on disk chosen by the user's system**: a GNOME keyring with an empty password is not
   encrypted. The app cannot detect it.
8. If the process is killed in the middle of a paste, nobody empties the pasteboard.

Also: with the bypass on, any program holding the access key can type any saved secret.
A real barrier for 1 and 2 needs a master password, a separate system user or a hardware prompt.

## What the reviewer must attack

Blind review: give only the sha, `spec.md`, `contracts.md` and this file.

1. **Any path to `decide` or `set_bypass` other than stdin.** Routes, WS input, config file, environment,
   CLI, replay mode, `serve` started without the app (`owner` must be false and typing refused).
2. **Any place a value can surface**: JSON rejections that quote the body, `Debug` or `Display` of
   key store errors (`BadEncoding` carries the bytes), `Shared::log`, panics, MCP errors, snapshots, the panel's state.
3. **Clipboard race**: `GET /clipboard` before, during and after a secret paste; forcing a reconnect in the
   middle with `/restart` or `/stream.bin?h264=1`; the window before the new session empties it.
4. **Every exit of the paste**: timeout, link cut, codec change, `/restart`, sign-out, app exit.
5. **Approval confusion**: a click for request A landing on B; approval after timeout or after the caller
   left; secret replaced while pending; two callers; account closed while waiting; case tricks in names.
6. **Bridge**: nonce missing, wrong or in a log; ids or URLs that inject a second line into stdin; nonce visible to a subframe.
7. **Fail closed**: no key store, locked keyring, wrong features compiled in for a platform.
   Saving must never report success without a read-back.
8. **Remote access**: every secret route except the list is refused through Tailscale.

The bypass is remembered in the key store (owner decision): code running as the same user could write it there.
