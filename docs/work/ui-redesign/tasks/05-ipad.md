# 05 iPad: unlock and wording

Owner 2026-12-24: the iPad is supported ("la puedo controlar sin problema"); its lock screen asks for Touch ID and needs "Usar código" before the passcode.

## Seen on the owner's iPad (iPadOS 27.3.1, home button, Touch ID, USB, portrait, Spanish)
- `PasswordProtected=true` when locked, as on iPhones.
- Home press: within ~1.2 s a Touch ID sheet shows "Touch ID / Usar código / Cancelar". No swipe needed.
- A tap at x = 32768, y = 33685 (of 0..65535) on "Usar código" shows the 4-digit keypad.
- Not seen: typing the PIN there, landscape, other iPad models.

## Commit 1: `feat(agent): unlock an iPad with a home button`
- Same guards as the iPhone path (marker, one attempt, lock read again right before typing, take control cancels). Sequence: home, wait 1800 ms, tap, wait for the keypad, type.
- Only for iPads that have a home button and Touch ID (decide by `ProductType`, from a list you can justify). Every other iPad: automatic unlock is not offered and not attempted, with a clear reason. Never tap blind on a model that is not on the list.
- A tap on a sheet that is not there must not lead to the PIN being typed elsewhere: the lock read stays the gate.

## Commit 2: `feat(ui): call an iPad an iPad`
- The status says which kind each device is; texts about one device (panel, viewer, MCP messages, unlock dialog) say iPad for an iPad, in es, en and pt. Generic texts ("add a device") may stay. No mixed-language technical details in the "unsupported iOS" notice.

## Gate
As 02c. No real device: use the replay agent. Record in `spike.md` what stays not verified.
