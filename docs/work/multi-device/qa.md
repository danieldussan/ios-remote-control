# QA: multi-device UI (panel + viewer), HEAD 6cce795. Criterion 12 skipped. No code edited.

## Verdict
No blocker found. 1 medium, 2 low, 1 pre-existing 390 px issue.
Screenshots: /run/user/1000/ds-reports/qa-multi-device-shots/

## Setup (only simulated iPhones)
- Panel and debug agent rebuilt from HEAD.
- A: `serve --port 18765 --replay rec.hevc --devices 3` (ffmpeg testsrc hevc), viewer 18766.
- B (deviation from the requested command): `serve --port 18775` WITHOUT --replay, 10 entries, fake usbmuxd (cable = SIM-1, SIM-11). Needed because replay always returns `found: []`, so add / limit / error states are unreachable there.
- Both inside bwrap with /run/usbmuxd replaced by the fake socket, private D-Bus + keyring, isolated IOSRC_CONFIG/HOME, test account lease, fake `tailscale`/`xdg-open` (agent only ran `tailscale status --json`). Real config, iPhones, keyring and Tailscale untouched. All processes stopped.

## Bugs

### 1. MEDIUM: iPhone added by USB shows "Paired" although it was never paired
Steps: B (or real: Connection > Your iPhones > Add). Select an iPhone that has a UDID but no pairing record > Connection > Network.
Expected: "Not paired" until "Pair over USB" succeeds.
Actual: green dot "Paired: iPhone 1". cfgB has no pairing record. Saving then shows only "That didn't work. Try again." (no host given).
Cause (read in code): `panel/src/lib/components/ConnectionForm.svelte:73-74` treats `udid != null` as paired. On main the UDID was stored by pairing; on this branch `add` and `claim` (`rust/src/agent/supervisor.rs:253`) store it without pairing. User may skip pairing and expect network mode to work.
Screenshot: bug-paired.png. Console/network: none specific.
Not verified on a real iPhone (whether another step creates the pairing record silently); `pair_usb` is only called from the pair route.

### 2. LOW (a11y): focus lost to <body> after removing the selected iPhone while it is streaming
Steps: A, wide. Select iPhone 1 > viewer "Connection" > Your iPhones > Remove (iPhone 1) > Remove.
Expected: focus on "Search again" (what `DevicesSection.svelte` `remove()` does).
Actual: `document.activeElement` = BODY, drawer stays open; next Tab has no useful start point. Reproduced 2/2 in A with real clicks.
Not reproduced in B (non-streaming iPhones, removing the selected one too): focus went to "Search again". Likely the viewer iframe swap or the button being disabled during reload; not confirmed.
Screenshot: bug-focus.png (drawer after removal).

### 3. LOW (seen only with replay): repeated names get an empty suffix "iPhone 2 · "
Steps: A > rename iPhone 1 to "iPhone 2".
Expected: "iPhone 2 · 0001" style. Actual: "iPhone 2 · " for both, indistinguishable (list, drawer, remove buttons, heading).
Cause: `panel/src/lib/devices.ts` `device.device?.udid ?? device.id`; replay reports `udid: ""`, and `??` does not fall back on "". A real connected iPhone should report a UDID, so probably not user-visible.
Screenshot: a-dup-name.png

## 390 px header (compared with main)
`git diff main` shows no change to `rust/web/viewer.css`, the viewer header markup/header CSS, `panel/.../Header.svelte` or `theme.css`, so both below PREDATE this branch. Comparison is by diff; main was not built and run.
- Embedded viewer header: title and status squeezed to 0 width (only Full screen, More, Connect your AI, Connection). With several iPhones this hides the name of the one being controlled; only the chip strip shows it. a-390-light.png (standalone viewer does show the title: v-390.png). No horizontal page overflow.
- Panel header (agent down / status cards): status chip collapses to a dot, "Connect your AI" text touches its button edges. a-down-390.png. Same shot: logo image broken while the agent is down.

## Passed
- List only with 2+ iPhones; back to single-iPhone layout with 1 (criterion 1, UI only).
- Switching by click and keyboard (arrows/Home/End move, Enter selects, roving tabindex); choice survives reload.
- Only the viewed iPhone has `video: true`; the previous one drops within ~12 s and stays connected (criterion 3).
- Rename: blank disabled, 64-char limit, HTML/`$&`/emoji rendered as text, long names clamp; Esc cancels only the form, focus returns to Rename.
- Remove: confirm names the iPhone, Cancel focused first; removing the last leaves one "New iPhone" (per contracts).
- Add from cable; limit 10: notice + disabled Add, API 409 `limit`; enabled after a removal.
- Error states: Trust this computer / Needs attention, Not connected, agent down + retry.
- Secrets: several iPhones and no device = 400 `device_required`; dialog names the iPhone ("Type PIN_CODE on iPhone 3?"), approval for 3 did not cover 1, deny = 403 (criterion 10).
- MCP (two real `mcp` processes): list_devices; missing/unknown device errors list the iPhones and do nothing; second AI on the same iPhone refused; parallel on another works (criteria 5-7).
- AI badge + "The AI is using this iPhone / Take control"; Enter takes control, AI then refused (criterion 6).
- Wide and 390 px, light and dark: list, drawer, secret dialog, AI card: no horizontal overflow.

## Not covered
- Video pictures: headless Chromium has no HEVC, viewer shows "cannot show the video". So picture switching (criterion 2) not seen.
- Unplug/reboot isolation (8), remote access from a phone over Tailscale (11), real connected iPhones, real desktop-app approve buttons (approved through agent stdin), reduced motion.
- Console noise: 503 on `/d/{id}/language` every ~15 s in replay (no iPhone behind it); 401 on `/api/auth/check` before login.

## Fixes (on top of 3866b7d)
1. Fixed. Every `/api/devices` entry now carries `paired` (a usable `~/.pymobiledevice3/remote_<udid>.plist`, not checked against the iPhone); the panel reads it instead of `udid`. Saving network mode without pairing or address now says what to do. The save rule itself is unchanged.
2. Fixed. Cause: the removal focused "Search again" and the reload then disabled it. It uses `aria-disabled` now.
3. Fixed. An empty UDID falls back to the id.
- Embedded viewer header: at 520 px and below "Connect your AI" and "Connection" are icons (names kept for screen readers) and the iPhone name takes up to two lines. A very long name is still cut after two lines, suffix included.
- Panel header: at 640 px and below the same icons; the chip shows the iPhone name instead of collapsing to a dot; the logo is inlined so it survives the agent being down.

Checked in headless Chromium with 3 replay iPhones in the same sandbox as above: 320, 390, 560, 1065 and 1100 px, light and dark. Not checked: real iPhones, a real pairing, screen readers.
