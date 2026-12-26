# 18 Panel: decode the pictures the agent asks for

**Goal.** While the app is open, on any screen, the panel turns the agent's key pictures into JPEG. Nothing to see and nothing to configure.
**Owns.** `panel/**`, `README.md`, `README.en.md`. **Needs.** the contract of 17, and 17 built to check it whole.

## Why the panel and not the viewer's page
The page of each iPhone exists only while Control shows it. The panel is always there, for every iPhone. Do not import from `rust/web`: they are two builds.

## Contract
`/ws/decoder`, on the panel's own origin. An open socket means "I can decode".
1. Panel → agent, once, text: `{"hevc": bool}`.
2. Agent → panel, binary, big endian: `u32 id | u16 width | u16 height | u8 n | n bytes of codec | Annex-B` (one key picture). 0 and 0: screen unknown.
3. Panel → agent, binary: `u32 id | JPEG`. Only the id: "I cannot decode"; the agent then closes the socket. It also closes it after 5 s with no answer.

## Commit 1: `feat(panel): decode pictures for the agent`
1. `src/lib/decoder.ts`, pure: `unpack(buffer)`, `pack(id, jpeg)` and `crop(frame, screen)`.
   - `crop`: the screen turned to the frame's orientation, from the top left corner. If the screen is unknown, larger than the frame, or more than 64 px smaller on either side, the whole frame: the agent notices the size and does without it.
2. `src/lib/decoder.svelte.ts` or the same file, whichever stays clear: the socket.
   - Start it in `+page.svelte` next to `agent.start()`, only if `agent.isLocal`, `VideoDecoder` exists and H.264 is supported (`avc1.640033`). HEVC: `hev1.1.6.L150.90`, as `rust/web/video.js` asks.
   - Per picture: a new `VideoDecoder`, `configure({ codec, optimizeForLatency: true })` with **no** `description` (it is Annex-B), one `key` chunk, `await flush()`, draw the crop, JPEG at quality 0.9, close the frame and the decoder in `finally`.
   - Use `OffscreenCanvas.convertToBlob`, and a `<canvas>` where it does not exist. No `requestAnimationFrame`: the window may be hidden or minimized.
   - A failure of the decoder answers with the id alone, and it does not connect again until the page is loaded again. Any other close: again after 60 s, or as soon as `agent.online` turns true.
   - `stop()` in the clean-up of `onMount`.
3. Nothing goes to the console or to storage: these are pictures of a private screen.
4. `decoder.test.ts`: round trip of the format; a message too short; `crop` with 1184 × 2576 and 1170 × 2532, turned, unknown, larger than the frame, and in points (390 × 844).

## Commit 2: `docs: light captures`
Both READMEs, one line where the MCP is explained: with the app open, screenshots are light and work on slow networks; without it, or with `--full-screenshots`, they are the iPhone's original, several MB.

## Tests and done
```
cd panel && bun install --frozen-lockfile && bun test && bun run check && bun run build
cd rust && cargo test
```
Then the whole of it with a recording: `serve --port 18765 --replay FILE --devices 2` and its own `IOSRC_CONFIG` in the scratchpad. Never the installed app nor its ports.
- Browser on Fleet: the thumbnails show the recording and not the fake gradient. With Control open, the video does not stop at each capture.
- `GET /d/{id}/still` with the token from `/api/status`: JPEG. Close the browser and ask again: the fake PNG, with no error.
- The recording is HEVC. A browser without HEVC cannot decode it, and then the gradient is the right answer: say in the report which case you saw, and do not claim the other.
**Not here:** any control or notice on screen, the viewer's page, decoding for a panel opened from another machine.
