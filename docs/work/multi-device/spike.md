# Spike results (2026-12-24, two iPhones on iOS 27.2.1: A over Tailscale, B over USB)

| # | Question | Result |
|---|---|---|
| S1 | Taps with no media stream | **Land** on both (B several, A two). A screenshot 1 s later may still show the old screen |
| S2 | Audio-only stream | Not run: S1 passed |
| S3 | Two iPhones, one process, one thread each | **Pass**. Video 23 fps (A) / 28 fps (B), the other pinging with 0 failures. 11 MB RSS, 0.5 s CPU per 45 s. Also two processes at once |
| S4 | Open stream, key picture, tap | ~0.4 s on both links (10 rounds each) |
| S5 | 10 min idle | Tunnel alive, 0 of 40 pings failed at 15 s, also while B locked itself |
| S6 | Pull B's cable | A kept 23 fps (one 667 ms gap). The probe never reconnects B; reconnection is the agent's job, **not verified** |

Chosen: `INPUT_NEEDS_STREAM = false`, one thread per iPhone.

## Locked iPhone (for 02e)
No stream needed: `home` button wakes it, a swipe up starts Face ID, a few seconds later the keypad shows (`probe wake`). Nothing was typed. **Open:** how to tell that it is locked without reading the screen.
