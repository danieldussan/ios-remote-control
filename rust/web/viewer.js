const canvas = document.querySelector("#screen");
const context = canvas.getContext("2d");
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

const STATES = {
  connecting: "Conectando…",
  live: "En vivo",
  reconnecting: "Reconectando…",
  unsupported: "Este navegador no puede decodificar HEVC.",
  expired: "Sesión caducada: abre de nuevo el enlace del visor.",
};

function setState(state) {
  if (document.body.dataset.state === state) return;
  document.body.dataset.state = state;
  document.querySelector("#status").textContent = STATES[state];
}

let noticeTimer;
function notify(text) {
  const notice = document.querySelector("#notice");
  notice.textContent = text;
  notice.hidden = false;
  clearTimeout(noticeTimer);
  noticeTimer = setTimeout(() => (notice.hidden = true), 4000);
}

// ---- video ----

class Stop extends Error {
  constructor(state) {
    super(state);
    this.state = state;
  }
}

let lastFrame = 0;

async function codec(signal) {
  for (;;) {
    const response = await fetch("codec", { signal });
    if (response.ok) return response.json();
    if (response.status === 401) throw new Stop("expired");
    await sleep(300);
  }
}

function draw(frame) {
  if (canvas.width !== frame.displayWidth || canvas.height !== frame.displayHeight) {
    canvas.width = frame.displayWidth;
    canvas.height = frame.displayHeight;
  }
  context.drawImage(frame, 0, 0);
  frame.close();
  lastFrame = performance.now();
  setState("live");
}

// No description: the server sends Annex-B.
async function createDecoder(abort) {
  const config = { codec: (await codec(abort.signal)).codec, optimizeForLatency: true };
  if (!(await VideoDecoder.isConfigSupported(config)).supported) throw new Stop("unsupported");
  // A new subscription starts on a key frame, so reconnecting is the recovery.
  const decoder = new VideoDecoder({ output: draw, error: () => abort.abort() });
  decoder.configure(config);
  return decoder;
}

async function play(abort) {
  const response = await fetch("stream.bin", { signal: abort.signal });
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
          decoder = await createDecoder(abort);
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

async function watch() {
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
  if (document.body.dataset.state === "live" && performance.now() - lastFrame > 3000) {
    setState("reconnecting");
  }
}, 1000);

// ---- input ----

// One request in flight and in order; only the newest point of a drag waits.
const queue = [];
let sending = false;

function send(path, body, first = false) {
  const last = queue.at(-1);
  if (body.type === "contact" && last?.body.type === "contact" && !last.first) last.body = body;
  else queue.push({ path, body, first });
  pump();
}

async function pump() {
  if (sending) return;
  sending = true;
  while (queue.length) {
    const { path, body } = queue.shift();
    const started = performance.now();
    const response = await fetch(path, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify(body),
    }).catch(() => null);
    if (!response?.ok) {
      // Never replay: the server releases whatever stayed pressed.
      queue.length = 0;
      notify("El iPhone no recibió la acción.");
    } else if (body.type === "contact") {
      await sleep(1000 / 60 - (performance.now() - started));
    }
  }
  sending = false;
}

const HOLD_MS = 300;
const SLOP_PX = 8;
let press = null;

function point(event) {
  const box = canvas.getBoundingClientRect();
  const scale = (value) => Math.round(Math.min(Math.max(value, 0), 1) * 65535);
  return {
    x: scale((event.clientX - box.left) / box.width),
    y: scale((event.clientY - box.top) / box.height),
  };
}

function startDrag() {
  if (!press || press.dragging) return;
  press.dragging = true;
  send("touch", { type: "contact", ...press.start }, true);
}

function endPress(event, cancelled) {
  if (press?.id !== event.pointerId) return;
  clearTimeout(press.timer);
  if (cancelled) send("touch", { type: "release", ...press.last });
  else if (press.dragging) {
    send("touch", { type: "contact", ...point(event) });
    send("touch", { type: "release", ...point(event) });
  } else send("touch", { type: "tap", ...press.start });
  press = null;
}

canvas.addEventListener("pointerdown", (event) => {
  if (press || !event.isPrimary || event.button !== 0) return;
  canvas.setPointerCapture(event.pointerId);
  document.activeElement?.blur(); // typing goes to the iPhone again
  const start = point(event);
  press = {
    id: event.pointerId,
    clientX: event.clientX,
    clientY: event.clientY,
    start,
    last: start,
    dragging: false,
    // Held still: a long press on the iPhone.
    timer: setTimeout(startDrag, HOLD_MS),
  };
});

canvas.addEventListener("pointermove", (event) => {
  if (press?.id !== event.pointerId) return;
  press.last = point(event);
  const moved = Math.hypot(event.clientX - press.clientX, event.clientY - press.clientY);
  if (!press.dragging && moved <= SLOP_PX) return;
  startDrag();
  send("touch", { type: "contact", ...press.last });
});

canvas.addEventListener("pointerup", (event) => endPress(event, false));
canvas.addEventListener("pointercancel", (event) => endPress(event, true));

// ---- keyboard ----

// Physical key -> HID keyboard usage: the iPhone applies its own hardware layout.
const range = (prefix, keys, first) => keys.split("").map((key, i) => [prefix + key, first + i]);
const USAGES = Object.fromEntries([
  ...range("Key", "ABCDEFGHIJKLMNOPQRSTUVWXYZ", 0x04),
  ...range("Digit", "1234567890", 0x1e),
  ...range("Numpad", "1234567890", 0x59),
  ...["Enter", "Escape", "Backspace", "Tab", "Space", "Minus", "Equal"].map((k, i) => [
    k,
    0x28 + i,
  ]),
  ...["BracketLeft", "BracketRight", "Backslash"].map((k, i) => [k, 0x2f + i]),
  ...["Semicolon", "Quote", "Backquote", "Comma", "Period", "Slash"].map((k, i) => [k, 0x33 + i]),
  ...["Home", "PageUp", "Delete", "End", "PageDown"].map((k, i) => [k, 0x4a + i]),
  ...["ArrowRight", "ArrowLeft", "ArrowDown", "ArrowUp"].map((k, i) => [k, 0x4f + i]),
  ["NumpadEnter", 0x28],
  ["IntlBackslash", 0x64],
  // Ctrl acts as Command, so Ctrl+C / Ctrl+A work on the iPhone.
  ["ControlLeft", 0xe3],
  ["ControlRight", 0xe7],
  ["MetaLeft", 0xe3],
  ["MetaRight", 0xe7],
  ["ShiftLeft", 0xe1],
  ["ShiftRight", 0xe5],
  ["AltLeft", 0xe2],
  ["AltRight", 0xe6],
]);
const held = new Set();
const sendKeys = () => send("key", { usages: [...held] });

function releaseKeys() {
  if (!held.size) return;
  held.clear();
  sendKeys();
}

// The page's own controls keep the keys they need.
function ownsKey(event) {
  if (event.target.closest("input, textarea")) return true;
  if (event.code === "Tab" && event.shiftKey) return true;
  return Boolean(event.target.closest("button")) && ["Enter", "Space", "Tab"].includes(event.code);
}

window.addEventListener("keydown", (event) => {
  const usage = USAGES[event.code];
  if (!usage || ownsKey(event)) return;
  // Left to the browser so it fires "paste" with this computer's clipboard.
  if (event.code === "KeyV" && (event.ctrlKey || event.metaKey)) return;
  event.preventDefault();
  if (event.repeat) return;
  held.add(usage);
  sendKeys();
});

window.addEventListener("keyup", (event) => {
  if (held.delete(USAGES[event.code])) sendKeys();
});
window.addEventListener("blur", releaseKeys);

window.addEventListener("paste", (event) => {
  if (event.target.closest?.("input, textarea")) return;
  const text = event.clipboardData.getData("text/plain");
  if (!text) return;
  event.preventDefault();
  held.clear(); // the server's paste releases every key
  send("clipboard", { text });
});

// ---- controls ----

for (const button of document.querySelectorAll(".bar button")) {
  button.addEventListener("mousedown", (event) => event.preventDefault());
}

for (const button of document.querySelectorAll("[data-button]")) {
  button.addEventListener("click", () => send("button", { name: button.dataset.button }));
}

document.querySelector("#text-form").addEventListener("submit", (event) => {
  event.preventDefault();
  const input = document.querySelector("#text");
  // The server sets the iPhone pasteboard and presses Cmd+V.
  if (input.value) send("clipboard", { text: input.value });
  input.value = "";
});

document.querySelector("#shot").addEventListener("click", async (event) => {
  const button = event.currentTarget;
  button.disabled = true;
  button.textContent = "Capturando…";
  try {
    const response = await fetch("screenshot");
    if (!response.ok) throw new Error("screenshot");
    const link = document.createElement("a");
    link.href = URL.createObjectURL(await response.blob());
    link.download = "iphone.png";
    link.click();
    setTimeout(() => URL.revokeObjectURL(link.href), 1000);
  } catch {
    notify("No se pudo tomar la captura.");
  } finally {
    button.disabled = false;
    button.textContent = "Captura";
  }
});

watch();
