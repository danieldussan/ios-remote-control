# 01 Spike: can the agent recognise the system passcode prompt?

**Goal.** Find a reading that says "the iOS passcode prompt is showing now" and that no app can fake. This decides whether the feature is built.

**Owns:** `rust/src/bin/probe.rs`, `rust/src/device/prompt.rs` (new), `rust/src/device/mod.rs`, `rust/Cargo.toml`, `rust/Cargo.lock`,
`rust/probes/fake-passcode.html` (new), `docs/work/passcode-prompts/spike.md` (new).

**Out of scope:** the agent, the MCP, the panel. The probe never reads, asks for or types a PIN.

## Part 1: code, touching no iPhone
The `idevice` library is pinned by git revision in `rust/Cargo.toml`. Already compiled in: `AppServiceClient::list_processes()`
(`ProcessToken { pid, executable_url: Option<{ relative }> }`). `rust/src/device/services.rs` shows how that client is opened.

1. `rust/Cargo.toml`: add the `idevice` features `syslog_relay` (it holds `os_trace_relay`) and `dvt`. Whichever the verdict does not need comes out again.
2. `rust/src/device/prompt.rs`: `impl Device { pub async fn processes(&mut self) -> anyhow::Result<Vec<(u32, String)>> }`, pid and path. Register it in `device/mod.rs`.
3. `probe prompts --secs N --out FILE`, one iPhone, no stream and no input. Reuse the `MARK` on Enter of `vitals`. It prints, with `t=`:
   - **P** processes that appear or leave, every 500 ms, with path, pid and the ms of each reading;
   - **L** from `OsTraceRelayClient::start_trace(None)`, on its own connection: only lines whose `filename` (path of the sending process) ends in
     `coreauthd`, `SpringBoard`, or contains `LocalAuthentication` or `CoreAuth`; for SpringBoard only those that mention one of those names or `passcode`.
     Drop the rest unread: the log holds private data;
   - **N** Instruments notifications (`dvt::notifications`): type, name, pid, state;
   - **S** `password_protected()`, every 2 s.
   A source that fails prints `FAILED` once and the others go on. `--out` gets the same lines, mode 0600.
   `LocalAuthenticationUIService` and `CoreAuthUI` are guesses from older iOS: **P** must print *every* change, not only those names.
4. `rust/probes/fake-passcode.html`: one static page that copies the prompt (wording, X, focused numeric password field). It sends and stores nothing, and says "TEST" at the bottom.
5. One unit test: a pure function `is_system(path)` is true under `/Applications/` and `/System/`, also as `file://` URLs, and false for
   `/private/var/containers/Bundle/Application/...`, an empty path, and an app path that merely contains `/Applications/` or `..`.
6. Write `spike.md` with the commands and the empty table of Part 2, then commit. Mark every value "not verified".

Test, from `rust/` (`panel` must be built first: `cd panel && bun install --frozen-lockfile && bun run build`):
```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

## Part 2: live, LATER
**Only with the owner present and their OK, and when no other session uses that iPhone or the `iphone` MCP.** The owner does everything on the phone by hand.
No PIN goes in a command, a file or the table. In the fake page and in "wrong code" only `0000` is typed (if the real one is 0000, use another).

```bash
OUT="$XDG_RUNTIME_DIR/ares-prompts" && mkdir -p -m 700 "$OUT"
./target/debug/probe prompts --udid "$B" --secs 600 --out "$OUT/usb.log"     # Enter at each action
./target/debug/probe prompts --network --secs 600 --out "$OUT/network.log"
```

| # | Case | Times | Must read |
|---|---|---|---|
| 1 | WhatsApp, link a device: Face ID trying | 5 | off, or told apart from 2 |
| 2 | the same, number pad showing | 10 | **on** |
| 3 | closed with the X (note the seconds until off) | 10 | off in ≤ 1 s |
| 4 | right code typed by hand | 3 | off in ≤ 1 s |
| 5 | `0000` typed by hand, **once** | 1 | stays on |
| 6 | another app that asks for the code (Notes, a bank) | 3 | on |
| 7 | fake page in Safari, field focused | 5 | **off** |
| 8 | WhatsApp's own two-step PIN, or another app's own PIN screen | 3 | **off** |
| 9 | 2, then the X, then 7 at once | 5 | **off** in 7 |
| 10 | prompt open, then go home; app switcher | 3 | off |
| 11 | locked with the keypad showing; unlocked and idle | 3 | off |
| 12 | Settings, "Face ID and code" | 1 | note it |

Do cases 2, 3, 7 and 9 over the network too. Note iOS version, model, ms per reading, and `PasswordProtected` in case 2.
Limit: a native app that opens the real prompt and closes it by code is not tested here (it needs a Mac to build). Say so in the verdict.

## Verdict
- **A:** one source is right in every row, comes from the process path and not from message text, and takes ≤ 1 s per reading. Write its exact rule: path, start, end, number pad against Face ID.
- **B:** it appears but never says "closed". Try to join two sources; if that fails, C.
- **C:** none. Write "the agent cannot tell them apart" and stop: the mitigations are in `plan.md` and the owner chooses.

One wrong row in 7, 8 or 9 is never A, whatever the average.

**Done:** `spike.md` has the table filled, the verdict and its rule; `rm -r "$OUT"` was run; the owner was told. Do not start 02.
