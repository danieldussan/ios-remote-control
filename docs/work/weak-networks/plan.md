# Plan: Ares Connect 2.2.0, weak networks

Spec: [`spec.md`](spec.md) (its last section replaces scope item 3) · Contracts: [`contracts.md`](contracts.md) · Status and live checks: [`status.md`](status.md)

**Goal.** See what each connection does, stop causing drops and traffic ourselves, and keep the picture close to the phone on a slow link, with video levels and an automatic one.
**Non-goals.** Data saving and the still picture (removed), statistics on disk, alerts, changing Tailscale, a new video encoder, patching `jktcp`, making captures smaller.

## Done
01 to 05: statistics, slow connections, captures; approved in review round 2. 06 to 08 (data saving) are built and **10 removes them**: their files stay only as history.

## What the code says about levels
| Finding | Where | What follows |
|---|---|---|
| The only setting we know is one bitrate written over six ceilings of the offer. None is known for resolution or fps | `device/offer.rs` | Levels are ceilings |
| 600 kb/s and 1.5 Mb/s gave similar video, and light mode sent more than its ceiling | measured on 2026-12-23 | Lower levels may do nothing: L3 before showing them |
| Changing the mode opens a whole new connection, though a pause already renegotiates on the same one | `viewer/http.rs` `quality`, `session.rs` `viewing` | Levels change without dropping it |
| Everything goes in one TCP connection: a slow link loses nothing, it queues | `device/tunnel.rs` | It explains video late and touches at once |
| A port opened inside that tunnel answers behind the queued video | `device/tunnel.rs`, `jktcp` | The lag is measurable, without the iPhone's clock. To be confirmed in L3 |
| The still route serves the MCP too | `viewer_client.rs` | It is not removed |
| At each start of the agent the page asks for a 6 MB capture to learn the screen size | `web/fit.js` | Fixed in 11 |

## Tasks
| Task | Owns | Needs |
|---|---|---|
| [10](tasks/10-remove-saver.md) remove data saving | `rust/`, `panel/`, READMEs | – |
| [11](tasks/11-leftovers.md) lost press, screen size | `viewer/session.rs`, `web/fit.js`, `web/video.js` | 10 |
| [12](tasks/12-agent-levels.md) levels and probe | `rust/src`, `rust/tests` | 11 |
| **L3** live, owner present | – | 12 |
| [13](tasks/13-page-levels.md) choosing the level | `rust/web`, `panel`, READMEs | L3 |
| [14](tasks/14-agent-auto.md) automatic | `rust/src`, `rust/tests` | L3 |
| [15](tasks/15-page-auto.md) automatic on screen | `rust/web`, `panel`, READMEs | 13, 14 |
| [09](tasks/09-release.md) release 2.2.0 | versions, notes | review, QA, L4 |

**Merge order.** 10 → 11 → 12 → **L3** → 13 and 14 → 15 → blind review (high risk: the video and input session) → QA → **L4** → 09. One implementer in sequence is enough; only 13 and 14 may run side by side.

## What L3 decides
- **A level that does not send at least 25 % less than the one before is not shipped.** Two names for the same video would be a lie. First try other ceilings; if iOS does not go lower, ship fewer levels and tell the owner.
- **If the lag cannot be seen**, 14 and 15 are not built, and the owner decides.
- **If the new ceiling is not applied on the same connection**, go back to `Restart`; automatic then needs longer waits.

## Risks
- Each change of level freezes the picture for some round trips (about 1 s at 80 ms, several on a bad relay). Hence few changes, and never with something pressed.
- With a quiet screen little is sent, so the link looks recovered: automatic goes up and comes down again when something moves. The doubling wait limits it, it does not prevent it.
- A person far from the agent (remote access) has a second link that is not measured.
- A capture of 6 MB shares the link with the video for 24 s, and automatic will see it as lag.
- Without data saving, Fleet again asks each iPhone for a picture every 20 s while it is on screen: 6 MB each on a phone on mobile data.

## Questions for the owner (none blocks 10 to 12)
1. **Fleet on mobile data.** Recommended: after a capture that took T, wait at least 10 × T before the next automatic one. Not planned, because it is new scope.
2. Default taken: automatic is on for every iPhone nobody chose a level for.
