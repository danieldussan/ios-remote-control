# Status: weak networks (2.2.0)

- [ ] 01 agent: meter
- [ ] 02 agent: statistics route
- [ ] 03 panel: statistics screen
- [ ] **L1** live, owner present (before changing `STOP_TIMEOUT` or adding causes)
- [ ] 04 agent: slow connections stay open
- [ ] 05 agent: captures
- [ ] 06 agent: data-saving setting
- [ ] 07 page: still picture
- [ ] 08 panel: switch and docs
- [ ] Blind review
- [ ] QA with a recording (1200, 768, 390 px; light, dark; keyboard; 1 and 3 iPhones; es, en, pt)
- [ ] **L2** live, owner present
- [ ] 09 release 2.2.0, no push

## Lenses for the blind review
Input replayed or left pressed after a reconnection · a session that never notices a dead link · a wrong count shown as a fact · anything private in `/stats` or in the copied diagnosis · a capture taken while a secret is typed · the MCP behaving differently with data saving on.

## L1: where the traffic and the drops come from
One iPhone over Tailscale by relay, on mobile data. Write numbers, not impressions.
1. Control open with video, 2 min: KB/s of video and rest; fps; latency.
2. Pause and wait 3 min. Video must fall to 0. Which type keeps sending, and for how long? (Expected: captures, the PNG of the video start.)
3. Drops in those 3 min, and whether the page came back with video. (Expected: a drop every time latency passes ~1.7 s.)
4. Close the window for 3 min, open Statistics: what is sent with nobody watching.
5. Fleet for 3 min: KB/s of captures and size of one.
6. Three captures from the MCP: time and result.
7. Compare the latency shown with `ping` to the iPhone.
8. Compare the total of one minute with the system's own count for that connection. They should agree within ~10 %.

## L2: the same, after the fixes
1. Repeat 1 to 6. Paused: close to 0. No drop with latency of 2-4 s.
2. Cut the network for 5 s and for 30 s, with the video paused: it comes back paused, and nothing typed meanwhile appears.
3. A slow capture arrives after more than 30 s, or fails saying why.
4. Data saving on: Control opens with a still picture and 0 KB/s of video; tap, type, swipe, Home; each refreshes the picture. Restart the app: still on.
5. "Ver video" and back. Automatic unlock with data saving on.
6. The AI: screenshot, tap, screenshot, with data saving on and off.
7. "Copiar diagnóstico": read the text; no name, address, key or PIN.
8. USB: same picture quality and speed as in 2.1.0.

## Log
- 2026-12-25: plan written from the code. No iPhone touched, no code changed.
- 2026-12-25: partial L1 (owner, hotspot, DERP mia, ping 150-990 ms, service port 0.6-3.2 s). Diagnosis at ~14:52, period 30 min, 27.7 MB, video paused and existing light mode on: latency 483 ms, 3 drops between 14:47 and 14:50, 3 of 4 screenshots failed, typical 1.9 s, **5.7 MB per screenshot**, 1 tap not sent. Also "Connected over USB" at 14:47 (cable or not: ask).
  - Task 05: 5.7 MB means PNG. Find out whether the JPEG request fails (fallback) or iOS returns PNG anyway, and make captures small.
  - The copied diagnosis lacks the video / captures / rest split and the paused traffic: add it (panel).
  - Owner: the existing light mode made the video clearly better on this link. Tasks 06-08 must not collide with it in name or behavior.
