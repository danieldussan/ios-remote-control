# 01: private typing on the iPhone

**Goal.** One command that types a secret on the iPhone and never leaves it on the pasteboard, whatever fails.

**Owned paths.** `rust/src/secret.rs` (new), `rust/src/device/`, `rust/src/viewer/`, `rust/src/phone/input.rs`.
Also `rust/Cargo.toml`, `Cargo.lock` and `rust/src/lib.rs`, only for the lines named here.

**Out of scope.** Key store, approval, HTTP routes for secrets, MCP, supervisor, panel.
Do not name any folder `secrets/`: permission rules block reading it.

## What you need to know

- Input goes through a queue: `viewer/session.rs`, `Request { command, done }`, taken one by one by `inputs()`, so one command
  is never mixed with another. `done` is dropped, not answered, on failure.
- `send()` wraps `apply()` in `INPUT_TIMEOUT` (10 s). A timeout drops the future halfway.
- `live()` runs `video`, `inputs` and `stop` in a `select!`. When the codec changes, the link fails or the app stops,
  `inputs` is dropped **in the middle of a command**.
- `Held` survives reconnections (the supervisor owns it) and already records what may still be pressed.
- `Hub` is rebuilt with every viewer. The `LIGHT` static in the same file exists for that reason.
- `Input::paste` (`device/input.rs`) sets the pasteboard and presses Cmd+V. The library has no "clear" call:
  use `set_text("", "general")`.
- `GET /clipboard` (`viewer/http.rs`, `copied`) returns the iPhone pasteboard to anyone with the viewer token, and an
  agent can get that token.

## Contract

```rust
// secret.rs. No Debug, Display, Serialize or Clone.
pub struct Secret(Zeroizing<String>);
impl Secret {
    pub fn new(value: String) -> Secret;
    pub fn expose(&self) -> &str;
    /// Keyboard usages when it is 1 to 64 ASCII digits.
    pub fn digits(&self) -> Option<Vec<u8>>;
}
Command::Secret(Secret)                                      // viewer/session.rs
pub struct Viewer { pub sender: mpsc::Sender<Request>, .. }  // viewer/mod.rs
```

## Steps

1. `Cargo.toml`: add `zeroize = "1"` (already in the lock file). `lib.rs`: `pub mod secret;`.
2. `secret.rs`: the type above. Move the digit part of `key_usage` from `phone/input.rs` here as `digit_usage(u8) -> Option<u8>`
   and call it from `key_usage`; the existing `key_tests` must still pass.
   Tests: `"0129"` gives usages; `""`, `"12a"`, full-width digits and 65 digits give `None`.
3. `device/input.rs`:
   - `clear_pasteboard()`: `set_text("", "general")`.
   - `type_keys(&[u8])`: each usage down, 40 ms, all up, 20 ms (the timing of `Gesture::press`).
   - `paste_secret(&str)`: `paste`, wait `PASTE_SETTLE` (500 ms; comment that iOS reads the pasteboard after the key press),
     then `clear_pasteboard`. Clear also when `paste` fails.
4. `viewer/session.rs`, `Held`: add `pasteboard: bool`. For a pasted secret `begin` sets it and `keys`; for a numeric one only
   `keys`. `done` resets both. No other command resets `pasteboard`.
5. `inputs()`: before releasing held touches and keys, and before taking any command, clear the pasteboard if `held.pasteboard`,
   bounded by `INPUT_TIMEOUT`. Reset the flag only on success.
6. `live()`: after the `select!`, if `held.pasteboard`, try `clear_pasteboard` once, bounded by 500 ms, before stopping the stream.
   This covers stop, `/restart` and codec change while the link still works. The agent has 1.9 s to exit and `STOP_GRACE`
   is 1.5 s: do not exceed them.
7. Clipboard guard, in `session.rs` next to `LIGHT`: a small struct over an `AtomicU64`, odd while a secret may be on the pasteboard.
   Enter it before the paste; leave it only when a clear succeeded (steps 3, 5, 6). Entering twice must stay odd.
   `copied()` reads it before asking and after the answer, and refuses with 503 if either is odd or they differ.
   One static instance; unit-test the struct on its own instance.
8. `apply()`: `Command::Secret` uses `type_keys` when `digits()` is some, `paste_secret` otherwise. `replay` accepts and ignores it, as it
   does the rest. Add no HTTP route in `viewer/http.rs` that builds a `Command::Secret`.
9. `viewer/mod.rs`: keep a clone of `command_sender` in `Viewer.sender`. Check that `close()` still refuses what waits: the receiver
   is dropped, so a stale sender fails at once.
10. Tests in `session.rs`: `Held` keeps `pasteboard` after a failed pasted secret, never sets it for a numeric one, and a later
    `Keys([])` does not reset it. In `http.rs`: `copied` answers 503 when the guard moved between question and answer.
    To test "paste, clear, and clear when paste fails" without an iPhone, make that sequence generic over async closures.
    No mock framework.

## Test command

```bash
cd panel && bun install --frozen-lockfile && bun run build   # once: the binary embeds it
cd rust && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

`the_connection_flow_stays_small` must pass: box a large `idevice` future where it is called.

## Done when

- Those commands pass, and every exit in "What you need to know" either clears at once or leaves `held.pasteboard` set.
- `grep -rn "expose()" rust/src` shows only `secret.rs` and the typing code in `device/` and `viewer/`.
- The report says what only the live check can prove: `PASTE_SETTLE`, and whether `""` reads back as empty.
