// Status, messages and everything about how the page looks.
export const $ = (selector) => document.querySelector(selector);

const STATES = {
  connecting: "Conectando…",
  live: "En vivo",
  reconnecting: "Reconectando…",
  unsupported: "Este navegador no puede decodificar HEVC.",
  expired: "Sesión caducada: abre de nuevo el enlace del visor.",
};
// Input would be refused in these.
const OFFLINE = ["connecting", "reconnecting", "expired"];

export const state = () => document.body.dataset.state;

export function setState(next) {
  // Nothing brings an expired session back without reloading.
  if (state() === next || state() === "expired") return;
  document.body.dataset.state = next;
  $("#status").textContent = STATES[next];
  $("#overlay").textContent = STATES[next];
  syncControls();
  document.dispatchEvent(new CustomEvent("viewerstate", { detail: next }));
}

export function syncControls() {
  for (const control of document.querySelectorAll("[data-live]")) {
    control.disabled = OFFLINE.includes(state()) || control.getAttribute("aria-busy") === "true";
  }
  $("#restart").disabled = state() === "expired";
}

/** Disables `button` while `work` runs, so it cannot be fired twice. */
export async function busy(button, work) {
  if (button.getAttribute("aria-busy") === "true") return;
  button.setAttribute("aria-busy", "true");
  button.disabled = true;
  try {
    await work();
  } finally {
    button.removeAttribute("aria-busy");
    button.disabled = false;
    syncControls();
  }
}

const timers = {};
function toast(id, text) {
  const box = $(id);
  box.textContent = text;
  clearTimeout(timers[id]);
  timers[id] = setTimeout(() => (box.textContent = ""), 4000);
}
export const done = (text) => toast("#done", text);
export const failed = (text) => toast("#failed", text);

const LINKS = { usb: "USB", network: "Tailscale", replay: "Grabación" };
export const showLink = (link) => ($("#link").textContent = LINKS[link] ?? "");
export const showFps = (fps) => ($("#fps").textContent = state() === "live" ? `${fps} fps` : "");

// ---- zoom and fullscreen ----

const ZOOMS = [0.5, 0.75, 1, 1.25, 1.5, 2];
let level = ZOOMS.indexOf(1);

function zoom(next) {
  level = Math.min(Math.max(next, 0), ZOOMS.length - 1);
  $(".stage").style.setProperty("--zoom", ZOOMS[level]);
  $("#zoom").textContent = `${ZOOMS[level] * 100} %`;
  $("#zoom-out").disabled = level === 0;
  $("#zoom-in").disabled = level === ZOOMS.length - 1;
}

export function toggleFullscreen() {
  const change = document.fullscreenElement
    ? document.exitFullscreen()
    : document.documentElement.requestFullscreen();
  change.catch(() => failed("El navegador no permitió la pantalla completa."));
}

export function setupView() {
  $("#zoom-out").addEventListener("click", () => zoom(level - 1));
  $("#zoom-in").addEventListener("click", () => zoom(level + 1));
  $("#zoom-fit").addEventListener("click", () => zoom(ZOOMS.indexOf(1)));
  const full = $("#fullscreen");
  full.hidden = !document.fullscreenEnabled;
  full.addEventListener("click", toggleFullscreen);
  document.addEventListener("fullscreenchange", () =>
    full.setAttribute("aria-pressed", String(Boolean(document.fullscreenElement))),
  );
  // Buttons never take the focus from the iPhone keyboard. Keyboard users still reach them.
  for (const button of document.querySelectorAll("header button, .dock button, .panel button")) {
    button.addEventListener("mousedown", (event) => event.preventDefault());
  }
}
