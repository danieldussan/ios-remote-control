# 17 Agent: light captures, decoded by the open app

**Goal.** The MCP's screenshot and the Fleet thumbnails use a key picture of the video (about 54 KB) that the open app turns into a JPEG. With no app able to decode, today's capture (6 MB).
**Owns.** `rust/src/**`, `rust/tests/**`. **Needs.** 16. The panel's side is 18; here a test plays its part.

## Facts read in the code
- `viewer/side.rs` serves every picture, one at a time, inside `private().unseen(..)`: a capture that a secret crosses is taken again. The light one goes inside the same `attempt`, so it is covered too.
- `GET /d/{id}/still` serves the MCP, and the page once to learn the screen size. The PNG a person saves is `Ask::Screenshot`: **it stays as is**.
- The video is padded (1184 × 2576 for 1170 × 2532). Uncropped, the AI's taps land up to 1.7 % off. Today the screen size is learned **only from a full capture**, so without step 3 a light one could never be cropped.
- The MCP is another process and takes whatever `/still` gives: JPEG or PNG at native size.

## Contract
From 16: `Hub::key_picture(&self, hevc: bool) -> oneshot::Receiver<KeyPicture { codec: String, annexb: Bytes }>`.

`GET /ws/decoder` on the agent's own server: access key, same origin, **this computer only** (`local_only`). An open socket means "I can decode". One picture at a time.
1. Panel → agent, once, text: `{"hevc": true}`. H.264 is taken for granted.
2. Agent → panel, binary, big endian: `u32 id | u16 width | u16 height | u8 n | n bytes of codec | Annex-B`. Width and height: the real screen, 0 and 0 when unknown.
3. Panel → agent, binary: `u32 id | JPEG`. No JPEG after the id: it cannot decode, and the agent closes the socket.

Another `id` is ignored. 5 s with no answer: the agent closes the socket.
`GET /d/{id}/still?full=1`: always today's capture.

## Commit 1: `feat(agent): let the open app decode a picture`
1. New `viewer/decoder.rs`: `Decoders` (clonable), the connected ones, newest used first. `any() -> Option<hevc>` and `jpeg(KeyPicture, screen: Option<Size>) -> anyhow::Result<Vec<u8>>`. Packing and unpacking are pure functions.
2. What comes back is input from outside: at most 16 MB (`max_message_size`), JPEG by its header, sides from 1 to 8192.
3. New `agent/decoder_api.rs` with the socket. In `api.rs`, behind `account_api::local_only`. In `auth.rs` `guard`, the two `path == "/ws"` checks must also cover `/ws/decoder`: otherwise a foreign page could open it.
4. `Decoders` lives in `agent::state::Shared` and reaches each `Kept`, where `side.rs` finds it.

## Commit 2: `feat(agent): light captures`
1. `side::run` also receives the `Hub`. `capture`, for `Still` and `Thumb`, tries the light way first: a decoder connected, then `key_picture`, then `jpeg`. All within `LIGHT_WITHIN` = 20 s.

   | Case | `Still` | `Thumb` |
   |---|---|---|
   | No decoder, or it failed | today's capture | today's capture |
   | Screen size unknown | today's capture, which teaches it | light, uncropped |
   | No key picture in time | today's capture | nothing; the next one will ask again |
   | JPEG not the size of the screen, either way up | today's capture, which corrects it | light |

   After a key picture that did not come, that iPhone does not try the light way for 60 s: a `Still` goes straight to today's capture and a `Thumb` gives nothing.
2. `arrival.rs`: `QUEUED_WITHIN` = 2 × (`CEILING` + `LIGHT_WITHIN`) + 10 s, so that whoever waits outlasts both ways.
3. Screen size with no capture: `Device::screen_size()` reads `ScreenWidth` and `ScreenHeight` of the lockdown domain `com.apple.mobile.iTunes`. **Not verified on a real iPhone**: L5 does. Read once per connection next to `Fixed`; failure or a missing key is not an error. It never replaces a size learned from a capture; a capture always replaces it.
4. Statistics: a light capture counts once in `stats.capture`, with its whole time and the bytes of the **key picture**, not of the JPEG. A light try that ends in today's capture counts only as the latter. Do not call `stats.screen` with a light JPEG. Its traffic is counted as video, because it is.
5. `still?full=1`: a new `Ask::Full`, or a flag on `Still`; whichever is shorter. `viewer_client.rs` `still(full)`; `Phone::screenshot` receives it, and the MCP passes `--full-screenshots`. No query when it is false. An older app ignores the query.
6. `supervisor/replay.rs`: `Still` and `Thumb` use the light way if there is a decoder, and the fake picture otherwise.
7. Correct the comments that say "as the iPhone encodes it" where it is no longer true.

## Tests (no iPhone)
- Socket: without the key, from another origin, or with `x-forwarded-for`: refused, all three. The pack and unpack round trip. A wrong `id`, a non-JPEG, one too large, silence, and "I cannot".
- Each row of the table, with `replay` and a fake decoder in the test. No decoder: exactly what is answered today.
- A hold of `private` during a light capture: that JPEG is not delivered.
- Two sockets, the newest closes: the other is used.
- `tests/phone.rs`: `/still` with no query, and `?full=1` with the flag.
- A full capture replaces the size read from lockdown, not the other way round.

## Done
`cd rust && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
**Not here:** decoding in the agent (option B, another branch), how often Fleet asks, the PNG a person saves.
