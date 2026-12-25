# 01 Spike: input without video, and two iPhones in one process

Owned: `rust/src/bin/probe.rs`, `docs/work/multi-device/spike.md`. Do not touch anything else.

> **Live steps act on real iPhones and cut the app's viewer. Write the code, then stop and ask the owner before running any `probe` command. Close the app first.**

## Why
2.0 keeps up to 10 iPhones connected and streams only the viewed one. Three things can only be learned from hardware.
Known: `Device`, `Stream`, `Input` are `Send`, but the futures of `start_stream`, `input` and `screenshot` are not, so each session needs its own thread. Ten replay sessions already ran that way in one process.

## Useful code
- `probe.rs`: `Args`, `config()`, `start_stream`, `tap` (opens the stream, waits 2 s, taps, takes a screenshot while pumping `stream.next()`).
- `Device::connect(&Target)`, `.start_stream()`, `.input()`, `.screenshot()`, `.language()` (`rust/src/device/mod.rs`). `Target::Usb { udid: Some(..) }` already picks an iPhone.
- `Stream::start` (`rust/src/device/stream.rs`) starts an **audio** stream first, then video. It is private: for S2 copy the audio half into the probe with the public `idevice` builders, or connect `DisplayServiceClient` there. If that needs `Device` internals, skip S2 and say so.

## Steps
1. Add `--udid X` (repeatable) to `Args`; it wins over `agent.json`.
2. `input-idle --x --y --out FILE`: connect, open `input()` **without a stream**, tap, wait 1 s, screenshot. (S1)
3. `input-audio`: the same with only the audio stream open and its reports being sent. (S2)
4. `many --udid A --udid B --secs N [--video 0]`: one `std::thread` per UDID with `stack_size(8 << 20)`, each doing `Handle::block_on`. All connect; the one at index `--video` streams; the others call `language()` every 15 s. Print per device: connect ms, fps, largest gap, ping failures; at the end, process RSS and CPU time. (S3, S5)
5. `on-demand --udid B --x --y --repeat N`: connected and idle; each round opens the stream, waits for the first key picture, taps, stops. Print ms per phase. (S4)
6. Gate, then ask the owner.
7. Live, unlocked iPhones, safe target (an empty spot, or an icon the owner names). Compare screenshots before and after: "sent without an error" is not "landed".
   - S1, S2: 3 taps each.
   - S3: `many` for 60 s with video on A, then on B. Then `on-demand` on B from a second process while A streams.
   - S4: 10 rounds on USB, and on Tailscale if available.
   - S5: numbers of S3 with 0 and 1 videos. Once, a 10 minute idle run: does the tunnel survive? Do other work meanwhile.
   - S6: pull B's cable during S3. A must not notice.
8. Write `docs/work/multi-device/spike.md`: a table S1..S6 with result and numbers, iOS versions, no UDIDs or names. Delete the captures.

## Decision table
| Result | What 02b does |
|---|---|
| S1 lands | Input never opens a stream (`INPUT_NEEDS_STREAM = false`) |
| S1 fails, S2 lands | Still opens the full stream on demand; audio-only is noted as a later saving |
| S1 and S2 fail | Full stream on demand, 10 s linger |
| S3 or S6 fails | Stop. Tell the orchestrator: one child process per iPhone instead of one thread |
| S4 above 3 s | Tell the orchestrator: longer linger |
| Tunnel dies when idle | Shorter ping; write the interval that worked |

## Gate
```bash
(cd panel && bun install --frozen-lockfile && bun run build)   # once: the panel goes inside the binary
cd rust && cargo fmt --check && cargo clippy --all-targets -- -D warnings
```
Done: gate passes, `spike.md` has the six results (or "not run" and why) and names the chosen rows. Commit: `test(probe): measure idle input and parallel iPhones`.
