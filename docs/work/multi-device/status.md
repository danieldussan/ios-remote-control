# Status: multi-device

- [x] Owner: OK for the spike's live steps
- [x] Contract commit (`rust/tests/golden/status.json`)
- [x] 01 spike, decision written in `spike.md`
- [x] 02a core: config, USB by UDID, lock
- [x] 02b sessions: thread per iPhone, video on demand, one viewer server
- [x] 02c API and secrets
- [x] 02d MCP
- [ ] 02e automatic unlock (spec 12): task file pending; needs a live check of how to detect a locked iPhone and reach the keypad
- [x] 03a panel
- [x] 03b viewer page and docs
- [x] Merge, QA with `serve --replay FILE --devices 3` (wide, 390 px, light, dark)
- [x] Blind review (lenses in `plan.md`)
- [x] Live check (below); not covered: panel from a phone, reboot of one iPhone
- [ ] Version 2.0.0 (`rust/`, `panel/`, `desktop/src-tauri/`), release notes: update a standalone MCP

## Live check: 2 iPhones, owner present and OK given first
1. Update over a real 1.0.2 `agent.json` (keep a copy): same iPhone, same mode, no questions asked.
2. Add the second over USB: both connected, switch 10 times, only the viewed one has `video: true`.
3. AI acts on the iPhone not viewed; then two AI sessions, one on each.
4. Two AI sessions on the same one: the second is refused. "Take control" from the viewer works.
5. Unplug one: the other keeps its picture. Plug it back.
6. One on USB and one over Tailscale; panel from a phone.
7. Secret on B while viewing A: the request names B, and the text lands on B.
8. Reboot one: it comes back alone.

## Log
- 2026-12-24: plan written. Baseline gates pass on 2d6cfa4.
- 2026-12-24: review and QA findings fixed; gates pass and desktop release builds at 619af82. Pending: live check, 02e, version.
- Live check findings (fix before 2.0.0): (a) with the only registered iPhone absent and another cabled, the main screen says "Conecta tu iPhone" and "Añadir" is hidden in Conexión; (b) the connection radios do not name their iPhone with one device; (c) check the repeated "cannot read the pymobiledevice3 pairing record" log of the absent iPhone.
- Live check, secret on B while viewing A: approval worked, but iOS asked permission to paste, the prompt closed by itself, nothing was pasted and the agent still answered ok. Also in 1.x: a secret that is not all digits goes through the pasteboard (`paste_secret`), cleared after 500 ms. `type_text` pastes too. Candidate fix: type key by key (needs the iPhone's keyboard layout and a live test); at least do not report success as certain.
- Keyboard probe on B (system es-CO, latinoamerican layout), usage plain/shift: 1e-27 shift = ! " # $ % & / ( ) =; 2d ' ?; 2e ¿ ¡; 2f dead ´ ¨; 30 + *; 31 } ]; 33 ñ Ñ; 34 { [; 35 | °; 36 , ;; 37 . :; 38 - _; 64 | °. @ \ < > not probed (Option layer). In a normal text field iOS capitalizes the first letter and autocorrects typed keys (paste does not); password fields are expected not to. The iPhone does not expose its keyboard layout (A reports en-CO, B es-CO): symbols need a per-iPhone setting or stay pasted.
- Owner chose to keep it (option A). Hint for a later symbol table: the hardware layout follows the system language, though it can be changed by hand.
- Fixed findings (a) and (b): prompt to add the cabled iPhone on the status screen; the connection heading names a single iPhone. (c) did not repeat.
