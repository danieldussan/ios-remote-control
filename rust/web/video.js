// The live picture: reads the stream, decodes it and draws it.
import { sleep } from "./remote.js";
import { $, setState, showFps, state } from "./ui.js";

const canvas = $("#screen");
const context = canvas.getContext("2d");

class Stop extends Error {
  constructor(state) {
    super(state);
    this.state = state;
  }
}

let lastFrame = 0;
let frames = 0;

async function codec(signal) {
  for (;;) {
    const response = await fetch("codec", { signal });
    if (response.ok) return response.json();
    if (response.status === 401) throw new Stop("expired");
    await sleep(300);
  }
}

function draw(frame) {
  frames++;
  if (canvas.width !== frame.displayWidth || canvas.height !== frame.displayHeight) {
    canvas.width = frame.displayWidth;
    canvas.height = frame.displayHeight;
    canvas.style.setProperty("--ratio", frame.displayWidth / frame.displayHeight);
  }
  context.drawImage(frame, 0, 0);
  frame.close();
  lastFrame = performance.now();
  setState("live");
}

// No description: the server sends Annex-B.
async function createDecoder(abort, h264) {
  const config = { codec: (await codec(abort.signal)).codec, optimizeForLatency: true };
  if (!(await VideoDecoder.isConfigSupported(config)).supported) {
    if (!h264 || !config.codec.startsWith("hev1")) throw new Stop("unsupported");
    // HEVC still in flight while the agent switches. A recording never does, hence the message.
    setState("unsupported");
    return null;
  }
  // A new subscription starts on a key frame, so reconnecting is the recovery.
  const decoder = new VideoDecoder({ output: draw, error: () => abort.abort() });
  decoder.configure(config);
  return decoder;
}

// Without HEVC the agent is asked for H.264 along with the stream.
async function needsH264() {
  const hevc = await VideoDecoder.isConfigSupported({ codec: "hev1.1.6.L150.90" });
  return !hevc.supported;
}

async function play(abort) {
  const h264 = await needsH264();
  const response = await fetch(h264 ? "stream.bin?h264=1" : "stream.bin", { signal: abort.signal });
  if (response.status === 401) throw new Stop("expired");
  if (!response.ok) throw new Error("stream");
  const reader = response.body.getReader();
  let buffer = new Uint8Array(0);
  let decoder = null;
  let timestamp = 0;
  try {
    for (;;) {
      const { value, done } = await reader.read();
      if (done) return;
      const joined = new Uint8Array(buffer.length + value.length);
      joined.set(buffer);
      joined.set(value, buffer.length);
      buffer = joined;
      // u32 length (type + payload), u8 type, payload
      while (buffer.length >= 4) {
        const size = new DataView(buffer.buffer, buffer.byteOffset).getUint32(0);
        if (buffer.length < 4 + size) break;
        const type = buffer[4];
        const data = buffer.subarray(5, 4 + size);
        buffer = buffer.subarray(4 + size);
        if (type === 2) {
          if (decoder?.state === "configured") decoder.close();
          decoder = await createDecoder(abort, h264);
        }
        if (!decoder) continue;
        decoder.decode(
          new EncodedVideoChunk({
            type: type === 1 ? "delta" : "key",
            timestamp: timestamp++,
            data,
          }),
        );
      }
    }
  } finally {
    if (decoder?.state === "configured") decoder.close();
    abort.abort();
  }
}

export async function watch() {
  if (!("VideoDecoder" in window)) return setState("unsupported");
  for (;;) {
    try {
      await play(new AbortController());
    } catch (error) {
      if (error instanceof Stop) return setState(error.state);
    }
    setState("reconnecting");
    await sleep(1000);
  }
}

// A healthy stream keeps sending, even with a still screen.
setInterval(() => {
  showFps(frames);
  frames = 0;
  if (state() === "live" && performance.now() - lastFrame > 3000) setState("reconnecting");
}, 1000);
