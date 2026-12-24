// Status, messages and everything about how the page looks.
import { t } from "./i18n.js";

export const $ = (selector) => document.querySelector(selector);

// Input would be refused in these.
const OFFLINE = ["connecting", "reconnecting", "expired"];

export const state = () => document.body.dataset.state;

export function setState(next) {
  // Nothing brings an expired session back without reloading.
  if (state() === next || state() === "expired") return;
  document.body.dataset.state = next;
  $("#status").textContent = t(`state_${next}`);
  if (next !== "live") $("#overlay-text").textContent = t(`help_${next}`);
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

export const showAiBusy = (busy) => ($("#ai-card").hidden = !busy);

const LINKS = ["usb", "network", "replay"];
export const showLink = (link) =>
  ($("#link").textContent = LINKS.includes(link) ? t(`link_${link}`) : "");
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
  change.catch(() => failed(t("no_fullscreen")));
}

// Beside the iPhone on wide screens; closed under it on narrow ones.
function setupPanels() {
  const wide = matchMedia("(min-width: 761px)");
  const fit = () => {
    for (const panel of document.querySelectorAll("details.panel")) panel.open = wide.matches;
  };
  wide.addEventListener("change", fit);
  fit();
}

export function setupView() {
  setupPanels();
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
  const controls = "header button, .dock button, .panel button, #ai-card button, summary";
  for (const button of document.querySelectorAll(controls)) {
    button.addEventListener("mousedown", (event) => event.preventDefault());
  }
}
