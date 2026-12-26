# 05 Agent: captures that arrive or say why not

**Goal.** A capture that keeps arriving is not cut, a stalled one fails with a clear reason, and none is repeated in a bigger format.
**Owns.** `rust/src/**`, `rust/tests/**`. **Needs.** 01, 04. **Not here:** the page that uses `/still` (07).

## What is wrong today
- `device/services.rs` `capture()`: any JPEG error, a broken link included, tries again as PNG, several times larger.
- `side.rs` cuts at 30 s in total and `phone.rs` at 60 s, even with data arriving. Cutting drops the connection, and the next request pays for a new tunnel.
- The MCP takes captures over a tunnel of its own (`Phone::screenshot`), next to the two the app already has.

## Contract: `GET /d/{id}/still`, viewer server, viewer token
The screen now as the iPhone encodes it: JPEG, or PNG only if the iPhone refuses JPEG. `Content-Type` says which, `Cache-Control: no-store`. 503: not connected or the link failed. 504: stalled. The viewer's `/info` also gets `"screen": [w, h]`, absent until a capture was read.

## Steps
1. `capture()`: use PNG only when the iPhone **answered** with a refusal. `IdeviceError::Socket` and `IdeviceError::Timeout` are returned as they are.
2. A stall rule instead of a total. One helper, used by `side.rs` and `phone.rs`: run the work, look at the connection's received bytes every second, fail as `stalled` after 20 s without new ones, and at 150 s in any case. `Meter` needs a per-connection byte count for this (`received()`), so other connections of the same iPhone do not count.
   - Only for captures. Other questions in `side.rs` keep their 30 s and other MCP actions their 60 s.
   - An error type with three cases (`Stalled`, `Link`, `Refused`), which is also the `reason` of the event `capture_failed`.
3. `side.rs`: a capture that nobody waits for any more stops (`reply.closed()`). Captures waiting for the same picture share one answer only if that is a few lines; otherwise leave it.
4. `viewer/http.rs`: the route `/still` over a new `Ask::Still` with `Result<Vec<u8>, Reason>`, so that 503 and 504 can be told apart. `screen` in `info` from the stats.
5. Raise the waits outside to more than 150 s where a capture passes: `tile_api.rs` `ANSWER_WITHIN` for `screenshot` only, not for `lock`. Its error says `capture_stalled` or `not_connected`.
6. MCP: `Phone::screenshot` first asks the app, `Viewer::find(...)` then `viewer.still()`, with its own HTTP client of 160 s.
   - No app, not streaming, 404 (a 1.x app) or 503: its own tunnel, as today. That is the one retry, over a fresh connection.
   - 504: no second try. Error: "el iPhone dejó de enviar la captura: la red está muy lenta. Espera un momento y vuelve a intentarlo". Spanish, like the other MCP messages.
   - Same picture and size as today for the model: `mcp.rs` does not change. `rust/tests/golden/tools.json` must not change.
   - Input is never retried. Leave `forget_on_error` as it is.
7. `Ask::Screenshot` (the PNG that a person saves) stays PNG, with the stall rule.

## Tests
- Stall helper with paused time: bytes every 15 s → finishes after 100 s; none for 20 s → `Stalled`; always a trickle → ends at 150 s.
- The choice between JPEG and PNG as a pure function over the error.
- `rust/tests/phone.rs` with its fake app: `/still` is used; 404 and 503 fall back; 504 does not.
- `/still` needs the right iPhone's token (`viewer/mod.rs` has the pattern).

## Done
`cd rust && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
Commit: `fix(agent): let slow captures finish and say why one failed`
