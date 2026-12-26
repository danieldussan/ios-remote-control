# Status: weak networks (2.2.0)

- [x] 01 agent: meter (`ca60f69`)
- [x] 02 agent: statistics route (`93cd871`)
- [x] 03 panel: statistics screen (`8489b72`)
- [x] **L1** live, partial: see the log
- [x] 04 agent: slow connections stay open (`9151a8c`)
- [x] 05 agent: captures (`d1f99c8`)
- [x] 06, 07, 08 data saving: built, **withdrawn by the owner**, removed by 10
- [x] Blind review of 01 to 08, approved in round 2 (`75dbb98`)
- [x] **L2** live, partial: see the log
- [x] 10 remove data saving and the still picture
- [x] 11 lost press (rest of review round 2) and screen size
- [x] 12 agent: video levels and the probe
- [x] **L3** live, owner present: what each level does and whether lag shows
- [x] 13 page and panel: choosing the level
- [x] 14 agent: automatic level
- [x] 15 page and panel: automatic
- [ ] 16 agent: one fresh key picture (may go before L3)
- [ ] 17 agent: light captures and the decoder's socket
- [ ] 18 panel: decode for the agent
- [ ] Blind review of 10 to 18
- [ ] QA with a recording (1200, 768, 390 px; light, dark; keyboard; 1 and 3 iPhones; es, en, pt)
- [ ] **L4** live, owner present
- [ ] **L5** live, owner present, with L4: light captures
- [ ] 09 release 2.2.0, no push
- Apart, not 2.2.0: option B, the agent decoding with each system's decoder, on its own branch

## Lenses for the blind review
Input replayed or left pressed after a reconnection · a session that never notices a dead link · a wrong count shown as a fact · anything private in `/stats` or in the copied diagnosis · a capture taken while a secret is typed · the MCP losing its screenshots with the removal · the picture stuck, or input cut, by a change of level · automatic going back and forth · the AI given a picture from before its tap, of another iPhone, or of a secret · taps off because of a wrong crop · the decoder's socket opened by another page or machine · a capture cutting the video or the session.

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

## L3: before showing the levels (owner present, about 10 min of phone use)
On the hotspot. Close the app's viewer first: the probe cuts it. Open a long list on the iPhone, nothing private.
1. `probe levels --network --caps 0,600,300,150 --secs 30 --swipe`. Save the output here.
2. Does each ceiling send at least 25 % less than the one before? If not, try others (`--caps 1000,600,400,200,100`). Fix the table of levels, or remove levels.
3. Is each picture still readable? The owner decides, per level, with small text on screen.
4. Lag: how much `round_trip` goes from a quiet screen to a moving one, with no ceiling. By eye, is the video that late? Write the lowest, the typical and the worst: they correct the constants of 14.
5. Ms from one level to the next: how long the picture freezes.
6. The same by USB: `round_trip` must stay flat.

## L4: before the release
1. Hotspot, automatic: scroll for 5 min. Level, `lag_ms` and number of changes. The video stays close to the phone, by eye, better than in normal.
2. Then a good wifi: it goes back up within a few minutes, and does not swing.
3. Each level by hand; reload and reopen the app: remembered, and per iPhone.
4. A long press and a drag while the level changes: nothing stays pressed, nothing is repeated.
5. Automatic unlock on the hotspot, in automatic.
6. Paused: close to 0 of video. Network cut for 5 s and 30 s while paused: it comes back paused.
7. The AI: screenshot, tap, screenshot.
8. "Copiar diagnóstico": level and lag there; no name, address, key or PIN.
9. USB: same picture and speed as in 2.1.0.

## L5: light captures (with L4)
Hotspot, installed build, nothing private on screen.
1. Nobody watching, app on Fleet: three AI screenshots. Time, bytes ("Peso por captura") and result. Expected: a few seconds and about 100 KB, against 24 s and 6 MB.
2. The same with Control open and the screen moving: the video does not freeze nor change codec.
3. Tap, then screenshot at once, ten times, on a slow link: always the screen **after** the tap.
4. Taps near the bottom and right edges land where the AI pointed. Does the iPhone give its screen size (no full capture after starting the agent)? Note the two numbers.
5. Small text at each level, light against `--full-screenshots`: the owner decides whether the AI can read it.
6. App minimized for 5 min, then a screenshot: light or full, and how long. On each system at hand; say which were not tried.
7. App closed: today's capture, with no error.
8. iPhone turned sideways; screen off; locked.
9. Fleet for 3 min with nobody in Control: KB/s, and whether anything drops.
10. A secret typed from the app during a screenshot: the picture does not show it.

## Log
- 2026-12-25 L4/L5, partial (Daniel's iPhone, hotspot, Tailscale direct, Linux app): the owner finds the levels good. Screenshots 39 KB, typical 2 s, 0 of 5 failed; 4 in a row each after the action; one with the app hidden was right and on time (its size not measured); screen off gives a black one. 2 automatic unlocks OK (14.6 and 16.6 s); one earlier failure with "can't tell whether it is locked" and then "keypad did not show", cause not found. The chosen level was lost on closing the app (viewer storage is in memory): now kept by the agent. No full capture seen after reopening. The owner accepted the captures as done.
  Not tried live: paused with the network cut, back on good wifi, long press across a level change, USB, landscape, Windows, macOS.
- 2026-12-25: plan written from the code. No iPhone touched, no code changed.
- 2026-12-25: partial L1 (owner, hotspot, DERP mia, ping 150-990 ms, service port 0.6-3.2 s). Diagnosis at ~14:52, period 30 min, 27.7 MB, video paused and existing light mode on: latency 483 ms, 3 drops between 14:47 and 14:50, 3 of 4 screenshots failed, typical 1.9 s, **5.7 MB per screenshot**, 1 tap not sent. Also "Connected over USB" at 14:47 (cable or not: ask).
  - Task 05: 5.7 MB means PNG. Find out whether the JPEG request fails (fallback) or iOS returns PNG anyway, and make captures small.
  - The copied diagnosis lacks the video / captures / rest split and the paused traffic: add it (panel).
  - Owner: the existing light mode made the video clearly better on this link. Tasks 06-08 must not collide with it in name or behavior.
- 2026-12-25: partial L2 (hotspot, direct path, 80 ms): captures of 6.2 MB in 24 s, none of 3 failed; drops recovered in 3-10 s; video 1.2 Mb/s at 19 fps lags while touches apply at once. The owner finds the still picture unusable.
- 2026-12-25: scope changed by the owner: data saving out, video levels and automatic in. Plan rewritten from the code, tasks 10 to 15. No code changed, no iPhone touched.
- 2026-12-25 (live, hotspot, direct): iOS knows only `png` and `jpeg` as capture formats and answers a 6.0 MB PNG to `jpeg`, with no error. Video: first key picture 54 KB in ~1 s (HEVC), 106 KB (H.264 at 150 kb/s). 15 s of video, screen not controlled: no ceiling 681 KB, 600 kb/s 210 KB, 150 kb/s 80 KB, so the ceiling is honored here. Light pictures = a key picture from the video; the agent needs an H.264 decoder for the MCP. Waiting for the owner.
- 2026-12-25: tasks 16 to 18 (light captures, option A) planned from the code. The panel decodes, not the viewer's page. Reading the screen size from lockdown is an assumption to check in L5. No code changed, no iPhone touched.
- 2026-12-25 L3 (hotspot, direct, Settings list, `probe levels --caps 0,600,300,150 --secs 30 --swipe`, two passes):
  no ceiling 2668 / 1966 kb/s, round_trip typical 550 / 676 ms, worst 3.5 / 5.6 s; 600: 796 / 827 kb/s, 266 / 278 ms, worst 0.4 / 0.6 s;
  300: 812 / 843 kb/s; 150: 771 / 821 kb/s. **The ceiling has a floor near 800 kb/s while the screen moves: only two levels (no ceiling, 600).**
  round_trip rises with traffic, so lag is measurable and automatic can be built. More levels need another knob (frame pacing through the frame ack is untried).
- 2026-12-25 spike, discarded: delaying the frame ack (100, 400 ms), sending 1 of 4 or none leaves the video at 700-955 kb/s and 41-50 fps. **Levels are Normal and Light (600 kb/s), plus Automatic**; tasks 13-15 are built with those two.
