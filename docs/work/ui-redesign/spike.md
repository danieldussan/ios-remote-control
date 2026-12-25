# Live spike: lock state, battery, keypad, pictures

**Status: run 2026-12-24 with the owner. Results in "Results" below; the empty tables are the plan and stay as written.**

## Results
- `getlockstate`: "is not implemented" on both iPhones (iOS 27.2.1). Not usable.
- **Chosen source: lockdown `PasswordProtected`.** true = locked. Read true: locked screen off, keypad showing (A and B). Read false: in use, and A opened by Face ID while still on the lock screen.
- So 02c must treat false as unlocked but still swipe up before it answers. The notification proxy is not needed.
- Time per reading: B (USB) 3-7 ms; A (Tailscale) 130-210 ms. Both links had occasional `device socket io failed` after 5-8 s: a failed read means unknown, never unlocked.
- Wake on B (`probe wake`, once): lock screen 0.3-1.5 s after home; keypad between 1.7 and 4.5 s after the swipe (Face ID is tried first). **Waits: 1800 ms after home, 5000 ms after swipe.**
- Full sequence on B, once: PIN (4 digits) typed in 284 ms, read unlocked 259 ms later. About 10 s in total.
- Not verified: wake timing on A, `--wait-*` over a slow link, captures beside a stream (step 6), whether polling every 15 s affects auto-lock, iPhones with a home button.

Task: `tasks/01-spike.md`. Needs the owner present and their OK. A = over Tailscale, B = over USB, both iOS 27.2.1.

## Before

Close the desktop app, or have it on another iPhone. No PIN value goes in a command, a file or this page.

```bash
cd rust && cargo build --bin probe
P=./target/debug/probe
OUT="$XDG_RUNTIME_DIR/ares-spike" && mkdir -p -m 700 "$OUT"   # captures are private screens
jq -r '.devices[] | "\(.name) \(.mode) \(.udid != null)"' ~/.config/ares-connect/agent.json
B=$(jq -r '.devices[1].udid' ~/.config/ares-connect/agent.json)   # adjust the index to B; never paste it here
```

`--network` is always the **first** iPhone of `agent.json`: A must be that one. B goes by cable with `--udid "$B"`.
If B has no UDID stored and is the only iPhone on the cable, take it from `idevice_id -l`.

## Step 2: lock sources (also step 1)

Press Enter at each physical action: the probe prints `MARK`, and the delay is from that line to the first changed reading.

```bash
$P vitals --network --secs 600 --every 1
$P vitals --udid "$B" --secs 600 --every 1
# does polling keep it awake or light the screen? Leave it alone, unlocked:
$P vitals --network --secs 300 --every 15
$P vitals --udid "$B" --secs 300 --every 15
```

| State | A getlockstate | A PasswordProtected | B getlockstate | B PasswordProtected |
|---|---|---|---|---|
| in use | | | | |
| locked, screen off | | | | |
| locked, screen on | | | | |
| keypad showing | | | | |
| opened by Face ID, still on the lock screen | | | | |
| unlocked again | | | | |

- Seconds until a change shows: not verified.
- Reading every 15 s, stops auto-lock or lights the screen: not verified.
- Time per reading (the `(N ms)` of each line), typical and worst, per link: not verified.

## Step 3: battery and iOS

The same `vitals` output (`battery and iOS` lines) against what each iPhone shows.

| iPhone | percent | charging | iOS |
|---|---|---|---|
| A (network) | not verified | not verified | not verified |
| B (USB) | not verified | not verified | not verified |

## Step 4: wake and keypad

Lock the iPhone, then run; 5 times each. Nothing is typed. File names are `...-<asked>-<arrived>ms.jpg`, counted from the home press (`-home-`) or from the end of the swipe (`-swipe-`). The first file showing the keypad gives the time. `--secs` (default 4) is how long it captures after each action.

```bash
for i in 1 2 3 4 5; do read -r -p "lock A, Enter "; $P wake --network --secs 5 --out "$OUT/A$i"; done
for i in 1 2 3 4 5; do read -r -p "lock B, Enter "; $P wake --udid "$B" --secs 5 --out "$OUT/B$i"; done
```

- Home press to lock screen, swipe to keypad, per link: not verified.
- When Face ID sees its owner: not verified.
- Fixed waits (`--wait-home`, `--wait-swipe` = worst case + margin): not verified.

## Step 5: the full sequence, once, on B

Owner watching. Lock B first. `NAME` = the name of the saved secret that holds B's PIN (never the value).
`--locked-if` = the source key and value that step 2 showed **only** while locked, for example `PasswordProtected=true`
or `<a getlockstate key>=true`. A wrong choice here types the PIN into an unlocked iPhone: take it from the table, do not guess.

```bash
$P unlock --udid "$B" --secret NAME --locked-if KEY=VALUE --wait-home MS --wait-swipe MS
```

It refuses unless the secret is 4 or 6 digits and the reading says locked, before waking and again right before typing.
**If it fails after "PIN typed", do not run it again.**

- Time until it reads unlocked (`unlocked after N ms`): not verified.

## Step 6: captures beside a stream, on A

Play a video on A, or the fps means nothing. 60 s of stream alone, then a capture every 20 s for 3 minutes.

```bash
$P captures --network --baseline 60 --secs 180 --every 20 --out "$OUT/cap"
# screen off: lock A first, one capture, no stream
$P captures --network --secs 0 --no-stream --out "$OUT/off"
```

- Time and bytes per capture: not verified.
- fps before / during: not verified.
- Screen off: not verified.

## Decision

| Result | Then |
|---|---|
| getlockstate right in every state | use it alone |
| only PasswordProtected right | use it alone |
| neither | notification proxy; if that fails too, stop: 02c is not built and the owner is told |
| "opened by Face ID" reads as unlocked | 02c still swipes up before it answers |
| captures cost more than 20 % of the fps on A | no refresh over the network while someone watches a video |

The notification proxy reader is **not written**: only needed if both sources fail.

- Chosen source and the meaning of its values: not verified.
- Waits in ms, typical and worst times per link: not verified.

After the run: `rm -r "$OUT"`.

## iPad (owner, 2026-12-24)

Seen on the owner's iPad (iPadOS 27.3.1, home button, Touch ID, USB, portrait, Spanish): `PasswordProtected=true` when locked;
home shows the Touch ID sheet within about 1.2 s, no swipe; a tap at x = 32768, y = 33685 (of 0..65535) on "Usar código"
shows the 4-digit keypad. The unlock sequence is built on this and checked only with fakes and the replay agent.

Not verified:
- Typing the PIN on an iPad, and the whole sequence on a real one.
- The wait after the tap (2000 ms, not measured) and after home (1800 ms, taken from the iPhone).
- The tap position on any other iPad model of the list, in landscape, or with a 6-digit passcode.
- That every model of the list asks for Touch ID this way (the list is every iPad with a home button, from Apple's "Identify your iPad model").
- `ProductType` read over the network.
- The iPad wording and the hidden unlock in the panel and viewer: checked by unit tests and the build, not seen on screen.
