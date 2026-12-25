// Pointer and physical keyboard, forwarded to the iPhone.
import { send } from "./remote.js";
import { $, covered, toggleFullscreen } from "./ui.js";

const canvas = $("#screen");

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
  send("touch", { type: "contact", ...press.start }, { first: true });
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
  // The on-screen keyboard stays up while you tap around the iPhone.
  if (document.activeElement?.id === "soft-keys") event.preventDefault();
  else document.activeElement?.blur(); // typing goes to the iPhone again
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

export function releaseKeys() {
  if (!held.size) return;
  held.clear();
  sendKeys();
}

// The only keys the viewer takes: none of them is forwarded to the iPhone.
const SHORTCUTS = {
  F1: () => ($("#help").open ? $("#help").close() : openHelp()),
  F2: () => $('[data-button="home"]').click(),
  F3: () => $("#search").click(),
  F4: () => $("#shot-save").click(),
  F8: () => $("#shot-copy").click(),
  F9: toggleFullscreen,
};

export function openHelp() {
  releaseKeys();
  $("#help").showModal();
}

// The page's own controls keep the keys they need.
function ownsKey(event) {
  if ($("#help").open) return true;
  if (event.target.closest("input, textarea")) return true;
  if (event.code === "Tab" && event.shiftKey) return true;
  // Arrows, Home and End move between tabs and between radios.
  if (event.target.closest('[role="tab"], [role="radio"]') && /^(Arrow|Home|End)/.test(event.code))
    return true;
  const control = event.target.closest("button, summary");
  return Boolean(control) && ["Enter", "Space", "Tab"].includes(event.code);
}

window.addEventListener("keydown", (event) => {
  const shortcut = SHORTCUTS[event.code];
  // Search belongs to the app: opened on its own, F3 stays the browser's.
  if (event.code === "F3" && $("#search").hidden) return;
  if (shortcut && !event.ctrlKey && !event.altKey && !event.metaKey) {
    event.preventDefault();
    if (!event.repeat && (event.code === "F1" || !$("#help").open)) shortcut();
    return;
  }
  const usage = USAGES[event.code];
  if (!usage || ownsKey(event) || covered()) return;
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

/** Control + Space switches the input source on iOS. */
export async function switchKeyboard() {
  held.clear();
  const CONTROL = 0xe0;
  const SPACE = 0x2c;
  send("key", { usages: [CONTROL] });
  send("key", { usages: [CONTROL, SPACE] }, { pause: 40 });
  return send("key", { usages: [] }, { pause: 50 });
}

for (const button of document.querySelectorAll("[data-button]")) {
  button.addEventListener("click", () => send("button", { name: button.dataset.button }));
}

$("#help-open").addEventListener("click", openHelp);

window.addEventListener("paste", (event) => {
  if (event.target.closest?.("input, textarea") || $("#help").open || covered()) return;
  const text = event.clipboardData.getData("text/plain");
  if (!text) return;
  event.preventDefault();
  held.clear(); // the server's paste releases every key
  send("clipboard", { text });
});
