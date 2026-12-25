# 01 Live spike: lock state, battery, keypad, pictures

Unit A. Owned: `rust/src/bin/probe.rs`, `rust/src/device/` (small readers only), `docs/work/ui-redesign/spike.md`.
**Needs the owner present and their OK.** Write and compile the probes first, then ask. Two iPhones on iOS 27.2.1: A over Tailscale, B over USB. Before running: the desktop app closed, or on another iPhone.

## Never
Print or save a PIN; type one except in step 5; try a wrong one; read the screen by OCR.

## Readers to write (they stay in `rust/src/device/`)
- `lockstate.rs`: a struct over `idevice::core_device::CoreDeviceServiceClient<Box<dyn ReadWrite>>` that implements `idevice::RsdService` with the name `com.apple.coredevice.deviceinfo`, and calls `invoke("com.apple.coredevice.feature.getlockstate", None)`. Model: `DiagnostisServiceClient` in `idevice`.
- In `device/mod.rs`, beside `language()`: `PasswordProtected` (no domain); `BatteryCurrentCapacity` and `BatteryIsCharging` (domain `com.apple.mobile.battery`); `ProductVersion`.
- Only if both lock sources fail: the notification proxy service (`com.apple.mobile.notification_proxy.remote`), `{Command: "GetNotificationState", Name: "com.apple.springboard.lockstate"}`, iOS 27.2+.

## Steps
1. `probe vitals --secs N --every N`: prints raw values with times and how long each call took. No UDID in the output.
2. Run it on A and B through each state, writing down what every source says:

| State | getlockstate | PasswordProtected |
|---|---|---|
| in use | | |
| locked, screen off | | |
| locked, screen on | | |
| keypad showing | | |
| opened by Face ID, still on the lock screen | | |
| unlocked again | | |

   And: seconds until a change shows; whether reading every 15 s stops the iPhone from locking itself or lights its screen.
3. Battery and iOS against what each iPhone shows, on both links.
4. `probe wake` on both, 5 times each, taking the time until the keypad shows (captures looked at by a person). Fixed waits = the worst case plus a margin. Note what happens when Face ID sees its owner.
5. On B, once: the full sequence with the PIN the owner already saved in the key store, read through `Vault` and typed with `Input::type_keys`. The probe reads the lock state right before typing and refuses unless it says locked. Then note how long until it says unlocked.
6. `Device::capture()` every 20 s for 3 minutes beside a live stream, on A: time per capture, bytes, fps before and during. Also what it returns with the screen off.

## Decision table for `spike.md`
| Result | Then |
|---|---|
| getlockstate right in every state | use it alone |
| only PasswordProtected right | use it alone |
| neither | notification proxy; if that fails too, stop: 02c is not built and the owner is told |
| "opened by Face ID" reads as unlocked | 02c still swipes up before it answers |
| captures cost more than 20 % of the fps on A | no refresh over the network while someone watches a video |

Record: chosen source, meaning of its values, the waits in ms, typical and worst times per link.

## Gate
`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test` in `rust/`.
Done: `spike.md` filled, with "not verified" where it applies. Commit: `feat(probe): read lock state and battery`.
Out of scope: routes, UI, retries.
