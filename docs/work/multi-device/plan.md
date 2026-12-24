# Plan: multi-device (2.0)

Goal: one agent process holds up to 10 iPhones, each with its own connection, state and lock; UI and MCP choose which one.
Non-goals: headless service, cron, alerts, chat, UI toolkit, plan limits, thumbnails, video grid. Spec: `spec.md`. Shared shapes: `contracts.md`. Progress: `status.md`.

## Verified for this plan (code read + experiments, 2026-12-24)
| Question | Result |
|---|---|
| Can sessions coexist in one process? | App layer: yes. Ten `Supervisor`s, each on its own 8 MiB thread sharing one tokio runtime, ran, stopped and joined in a throwaway test (replay, no iPhone). Real iPhones: not tested, spike S3 |
| What is not `Send`? | The futures of `start_stream`, `input` and `screenshot` (compiler: `RsdService` "not general enough"). `Device`, `Stream`, `Input` and the `Device::connect` future are `Send`. So: one thread per iPhone |
| Global state in `idevice`? | One static, the handshake UUID. It must be equal on every connection, so sharing it is right |
| Input without video? | Not settled. `idevice` docs and ours say iOS drops input without a media stream; only a real iPhone proves it (S1, S2). The design works either way: `Phone::gesture` already opens a stream for one gesture and closes it |
| Our own globals that break with 2 iPhones | `LIGHT`, `PASTEBOARD` (`viewer/session.rs`); DDI temp folder named by pid (`device/ddi.rs`); "first iPhone on the cable" (`device/lockdown.rs`); viewer cookie `iosrc` with `Path=/`, shared by all ports of a host; Tailscale publishes a single viewer port |
| Baseline | fmt, clippy, agent tests, panel check, tests and build pass on 2d6cfa4 |

## Design
- `agent.json` gains `devices[]`; 1.x files migrate on load (contracts §1).
- One OS thread per iPhone runs today's `Supervisor`. A `Registry` starts and stops them.
- One viewer server for all, under `/d/<id>/`: cookies do not clash and Tailscale keeps its two ports.
- A stream is open only while someone views, or around an input. Otherwise the tunnel stays up with a ping.
- Lock: an OS file lock per iPhone (`std::fs::File::try_lock`, no new dependency). It covers the agent, several MCP processes and the app being closed, and the OS frees it if a process dies.

## Units
| Unit | Files | Owner paths | Depends on | Gate |
|---|---|---|---|---|
| 1 Spike | `tasks/01-spike.md` | `rust/src/bin/probe.rs`, `docs/work/multi-device/spike.md` | owner's OK for live steps | fmt, clippy, `spike.md` filled |
| 2 Agent | `tasks/02a-core.md` → `02b-sessions.md` → `02c-api.md` → `02d-mcp.md` | `rust/**` except `rust/web/**` and `probe.rs` | contracts; 02b needs the spike | `cargo fmt --check`, clippy, `cargo test` |
| 3 App | `tasks/03a-panel.md` → `03b-viewer-docs.md` | `panel/**`, `rust/web/**`, `docs/mcp.md`, `README*.md`, `scripts/releases-readme.md` | contracts only | `bun test`, `bun run check`, `bun run build`, `rust/web/*.check.js` |

One worktree per unit. The files of a unit run in order, one session and one commit each.

## Merge order
1. Contract commit: `rust/tests/golden/status.json`, copied from contracts §2 (the orchestrator lands it).
2. Unit 1. Read `spike.md` against the decision table in `01-spike.md`.
3. Units 2 and 3 in parallel (02a does not need the spike and may start with unit 1).
4. Merge 2, then 3. QA with `serve --replay FILE --devices 3`.
5. Blind review (high risk). Lenses: secret typed on the wrong iPhone, lock bypass, MCP default device, migration data loss.
6. Live check with 2 iPhones (list in `status.md`, owner's OK first), then the 2.0.0 version bump.

## Risks
- **S3 fails on real iPhones**: fall back to one child process per iPhone. Registry, API and UI stay; only the thread spawn in 02b changes.
- **First input on an idle iPhone is slow**: it waits for the first picture (366 ms measured over USB; unknown over Tailscale). A 10 s linger hides it for the next ones.
- **Rollback to 1.0.x**: 1.x ignores `devices[]` and uses the mirrored fields of the first iPhone. If 1.x then saves settings, the other iPhones are lost and must be added again.
- **An old standalone MCP (1.x)** ignores the lock. Release notes must ask to update it.
- **Memory and network with 10**: only 2 iPhones to test with; 10 is an extrapolation from S5.
- **Behaviour change**: in 1.x USB mode used any iPhone on the cable. In 2.0 a device entry is one iPhone; a different one appears as "found, add it".

## Defaults taken (say so if you disagree)
- With several iPhones the MCP never guesses: a missing `device` is an error.
- The AI holds an iPhone until 30 s after its last action; a person until 5 s after theirs. A person can always take control.
- Reading (screenshot, apps, layout) does not need the lock.
- Two people viewing two iPhones means two videos: "viewed" is per viewer.
