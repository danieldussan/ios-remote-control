# Status: ui-redesign

- [x] Owner: approved decisions 1 to 5 of `plan.md` as recommended; activity log optionally kept on disk (spec 11)
- [x] 00 foundation
- [x] A 01 spike (owner present), result in `spike.md`
- [x] A 02a vitals, thumbnails, tile actions
- [x] A 02b activity
- [x] A 02c automatic unlock
- [x] B 03a shell and fleet
- [x] B 03b secrets and settings
- [x] B 03c wizard, desktop, docs
- [x] C 04a control layout
- [x] C 04b states and activity
- [ ] Merge, QA with a recording (1200, 1000, 390 px; light, dark; keyboard; 1, 3 and 10 iPhones; es, en, pt)
- [x] Blind review (lenses in `plan.md`)
- [ ] Live check
- [ ] Version 2.0.0 (`rust/`, `panel/`, `desktop/src-tauri/`) and release notes; tick 02e in `../multi-device/status.md`

## Live check: 2 iPhones, owner present
1. Battery, iOS and lock state are right on both links. Lock one by hand: Flota says so within 20 s.
2. Tiles refresh over Tailscale without making the live picture or taps noticeably worse.
3. Automatic unlock on B: let it lock, ask the AI to open an app. It opens, once, with nobody touching it.
4. Same, but ask for a tap: B unlocks, the tap is not made, the AI looks again.
5. One wrong PIN on B, saved on purpose: one attempt, a clear message, no second one, also after restarting the app. Then unlock by hand and save the right one.
6. Option off: the AI is told it is locked and nothing is typed.
7. "Tomar control" while it unlocks: the PIN is not typed afterwards.
8. Search the app's log, `agent.json`, its folder and the AI transcript for the PIN: absent.
9. From a phone: Flota, Control, the on-screen keyboard, unlock.
10. Install over 1.0.2: same iPhone, account and secrets.

## Log
- 2026-12-24: plan written. No code and no iPhone touched.

## Live check log, 2026-12-24
- Item 3 (B): locked, AI asked to open Calculator: unlocked and opened. A first try typed 3 of 4 digits (owner had brought another iPhone close); the retry with a fresh app passed. Watch for dropped digits.
- Item 4 (B): tap asked while locked: unlocked, tap not made, AI told to look again. Passed.
- After a lock, the status took 16 s to 50 s to say locked.
- iPad: PIN typing not tried; owner: "Lo del ipad no importa dejalo asi, es practicamente lo mismo".
