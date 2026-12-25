# Plan: UI redesign and automatic unlock (2.0)

Goal: ship the approved mockup over the multi-device agent, plus unlock with the PIN.
Non-goals: Automatizar, Asistente, alerts, several videos, new UI toolkit, new runtime dependencies.
`spec.md` what · `contracts.md` shared shapes · `status.md` progress and live check · `tasks/` one file per session.

## What the agent can really provide (code read 2026-12-24; no iPhone was touched)
| Data | Finding | Proven? |
|---|---|---|
| Battery, iOS version | `LockdownClient::get_value`, the call that already reads the language over USB and network. Key `BatteryCurrentCapacity`, domain `com.apple.mobile.battery` | Call: yes. Those keys: **spike** |
| fps | The viewer page already counts drawn frames (`rust/web/video.js`). Only the viewed iPhone has video | Yes |
| Thumbnails | `Device::capture()` gives JPEG and works without a stream; `side.rs` already keeps a second connection for it | Yes. Cost over a slow link: **spike** |
| Activity | Input reaches the agent marked `ai` or person (`viewer/http.rs`); secrets too. `launch_app` and `move_to_folder` go straight from the MCP to the iPhone, so the MCP must report them. Without the app open nothing is logged | Yes |
| Is it locked? | Three sources without reading the screen: (a) CoreDevice `getlockstate` on `com.apple.coredevice.deviceinfo`; `idevice` lacks it, but `CoreDeviceServiceClient::invoke` and `RsdService` are public, so about 20 lines of ours. (b) lockdown `PasswordProtected`, which pymobiledevice3 documents as "currently locked". (c) SpringBoard `lockstate` through the notification proxy, iOS 27.2+, not in `idevice` | Exist: yes. What they answer in each state: **spike** |
| Reach the keypad | `home`, swipe up, wait: seen on an iPhone (`probe wake`) with Face ID. Nothing was typed | Timing, and typing there: **spike** |
| PIN by HID digits | Worked on a lock screen in the 1.0.1 live check | Yes |
| Panel fonts | Both OFL-1.1. `scripts/notices.ts` only covers npm and cargo, so it needs a section for them | Yes |

Reading the screen to detect a lock is rejected: chat text has already fooled that kind of check.

## Design
- **Panel (Svelte)** owns the shell and every screen. **Viewer (plain JS, iframe)** owns the whole Control screen while there is a picture: its token, input focus and clipboard code already live there. Both share `tokens.css` and the fonts. When there is no picture, the panel draws Control.
- Views are `location.hash` values, not routes: one page, and the back button works on a phone.
- Leaving Control removes the iframe, so the video stops by itself.
- Inside the viewer every key goes to the iPhone, Ctrl+K and digits included. There "Buscar" is F3; Ctrl+K and 1-9 work in the rest of the app.
- Vitals (battery, lock) are read by `side.rs` every 15 s, on its own connection.
- Unlocking runs in the agent, never in the MCP. The MCP only asks "make sure it is unlocked".
- A marker file is written **before** the PIN is typed and removed only once the iPhone is seen unlocked. That is what makes "once per lock" survive a crash.

## Units (3 in parallel, one worktree each)
| Unit | Files, in order | Owner paths | Gate |
|---|---|---|---|
| Foundation (alone, first) | `00-foundation` | the files it lists | all gates |
| A Agent | `01-spike` → `02a-vitals` → `02b-activity` → `02c-unlock` | `rust/**` except `rust/web/**`; `spike.md` here | fmt, clippy, `cargo test` |
| B Panel | `03a-shell-fleet` → `03b-secrets-settings` → `03c-wizard-desktop-docs` | `panel/**`, `desktop/src-tauri/**`, `README*.md`, `docs/mcp.md`, `scripts/releases-readme.md` | `bun test`, check, build; desktop fmt, clippy, test |
| C Viewer | `04a-control-layout` → `04b-states-activity` | `rust/web/**` | `bun rust/web/*.check.js`, the served-files test |

B and C need only the contracts. In A, `02a` and `02b` can start before the spike; **`02c` cannot**.

## Merge order
1. Foundation. 2. Units A, B, C in parallel. 3. Merge A, then C, then B.
4. QA with `serve --replay FILE --devices 3` (unit A makes the recording fake battery, lock and unlock).
5. Blind review, high risk. Lenses: PIN leak (log, error, response, `Debug`), a second attempt, PIN typed into an app, unlock while a person is in control, pictures or activity left after sign-out or removal, a lost 1.x function.
6. Live check with the owner (`status.md`), then version 2.0.0.

## Risks
- **The PIN lands in an app.** If Face ID opens the iPhone just before typing, digits go to whatever is on screen. The lock is read again right before; a window of about 0.1 s over USB, more over a slow link, remains.
- **No source tells the lock reliably.** Then 02c stops, the option is not shown, and the rest of 2.0 ships.
- **After a reboot** the iPhone wants its PIN before anything connects: the agent cannot unlock it. Stated in the UI and docs.
- **iPhones with a home button** reach the keypad another way; there is none to test. Documented as unverified.
- **One more connection per iPhone** for vitals. Only two iPhones to measure; ten is an extrapolation.
- **The largest diff is the panel.** Criterion 9 is the checklist against losing functions.

## For the owner to decide
1. **OK for the live spike**, present and with both iPhones. It types the real PIN once, on B. *Recommended: yes; without it there is no automatic unlock.*
2. **Where the PIN is kept.** *Recommended: its own entry per iPhone, hidden from the AI.* The mockup reuses the secret `PIN_CODE`, but then the AI could ask to type it in any app.
3. **Tile pictures and activity: memory only, or disk?** *Recommended: memory only.* Nothing private is left on disk; the cost is that both start empty each time the app opens.
4. **Unlock button from a remote phone.** *Recommended: yes, if the option is on; setting the PIN stays on the computer.* Whoever has the remote key can then open the iPhone.
5. **With a single iPhone**: *recommended: the app opens in Control, with the new sidebar.* This replaces "looks the same" in criterion 1 of multi-device.

## Defaults taken (say so if you disagree)
- PIN of 4 or 6 digits. After a failure: wait until the iPhone is unlocked by hand or a new PIN is saved.
- Looking at a locked iPhone does not unlock it; only an AI action or the button does.
- Without automatic unlock, a locked iPhone keeps its picture usable, so it can still be unlocked by hand from the viewer.
