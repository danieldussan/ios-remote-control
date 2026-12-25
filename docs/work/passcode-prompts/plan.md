# Plan: passcode prompts

Spec: [`spec.md`](spec.md) · Contracts: [`contracts.md`](contracts.md) · Status: [`status.md`](status.md)

**Goal.** The AI asks, the agent types the saved PIN into the iOS passcode prompt of an app, once, only if that prompt is really the system's.

**Non-goals.** Payments or App Store passwords, alphanumeric codes, iPads and home-button iPhones, tapping through Face ID
(the AI does that with `tap`), a panel button for it, approving each use (only if the spike fails).

## Can the agent tell the prompt from an imitation?
**Not today, and it is not known yet whether it can.** Nothing the agent reads now is enough:

| Reading | Why it is not proof |
|---|---|
| Screenshot, wording, X, app name | an app can draw all of it |
| Number pad missing from the screenshot | an app can hide its own views from captures too |
| `PasswordProtected` | says the iPhone is locked; expected `false` with a prompt inside an app (to confirm) |
| Darwin notifications | any app can post one |

**Candidate:** iOS should draw this prompt in a system process, not in the app. An app cannot choose the path of its executable
(`/Applications/...` or `/System/...` against `/private/var/containers/Bundle/Application/...`). Three ways to see that process, cheapest first:
CoreDevice `listprocesses` (already compiled in), the system log with the sender's path (`os_trace_relay`), Instruments app-state notifications (`dvt`).
Unknown: the process name on iOS 27, whether it leaves when the prompt closes, and whether it tells Face ID from the number pad. Task 01 answers that.

## Gate after 01

| Result of the spike | Then |
|---|---|
| **A.** On in every real prompt, off in every imitation and own PIN screen, off within 1 s of closing | build 02 and 03 |
| **B.** Appears, but does not go away or says nothing about closing | not enough alone; only with a second source that reports the closing. If none: C |
| **C.** Nothing reliable | **stop, 02 and 03 are not built.** The owner chooses a mitigation below |

**If C, recommended mitigation:** the owner approves *each* use in the app window, next to the live picture, with the text
"Ares Connect cannot verify that iOS is asking for this". Never remembered, not covered by "type without asking", one attempt.
It breaks the owner's limit "only in the system prompt" by moving that judgement to a person, so it needs their explicit yes.
Also, a slow approval can outlast the prompt (seen in WAB 75). The other choice is to leave it manual. A list of trusted apps alone is not enough.

## Units

| Unit | Owns | Depends on | Done when |
|---|---|---|---|
| [01 spike](tasks/01-spike.md) | `rust/src/bin/probe.rs`, `rust/src/device/{prompt,mod}.rs`, `rust/Cargo.*`, `rust/probes/fake-passcode.html`, `spike.md` | nothing; the live part needs the owner | verdict A, B or C written with its readings |
| [02 agent](tasks/02-agent.md) | `rust/src/**`, `rust/tests/**`, `rust/Cargo.*` | 01 = A, owner's OK | tests pass, PIN typed only on a positive reading |
| [03 panel and docs](tasks/03-panel.md) | `panel/**`, `rust/web/**`, `README.md`, `README.en.md`, `docs/mcp.md` | contracts, 01 = A | switch, log lines and docs in place |

**Merge order:** 01 (code) → live spike → owner's gate → 02 → 03. 02 and 03 share no files and may run in parallel; the default is one after the other.
Then blind review (high risk) → [live check](status.md) with the owner → merge.

## Review lenses
Any path that types without a fresh positive reading · any path that removes the marker without proof of success · the PIN leaking
into errors, logs or thumbnails · turning the option on from the MCP or remotely · a race with a person taking control.

## Risks
- **Closing it mid-typing.** A hostile app can open the real prompt, close it and show a field of its own. Reading right before typing narrows
  this to the typing time (4 digits took 284 ms), it does not remove it. Accepted only if the owner agrees (question 1).
- **A real prompt can approve something harmful.** It proves iOS asks, not that the action is wanted. The AI must confirm with the user first.
- **iOS updates** may rename the process. Then nothing is typed: it fails closed.
- **Shared marker.** A failed prompt also stops automatic unlock until the PIN is saved again. Strict on purpose.

## Questions for the owner
1. Is the remaining window (an app closing the real prompt while the PIN is typed) acceptable? Recommended: yes, for iPhones with only known apps; the switch says so.
2. After 01: build (A) or choose a mitigation (C)?
