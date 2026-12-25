// Status, messages and everything about how the page looks.
import { t } from "./i18n.js";
import { setupTabs } from "./tabs.js";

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

/** The header line and the "this iPhone" card. What the agent does not know is left out. */
export function showInfo({ ios, link, battery, auto_unlock: auto }) {
  const via = LINKS.includes(link) ? t(`link_${link}`) : "";
  const charge = Number.isFinite(battery) ? `${t("battery")} ${battery} %` : "";
  $("#meta").textContent = [ios && `iOS ${ios}`, via, charge].filter(Boolean).join(" · ");
  $("#connection").textContent = via || "—";
  $("#auto-unlock").textContent = typeof auto === "boolean" ? t(auto ? "on" : "off") : "—";
}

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

export function setupView() {
  setupTabs($(".tabs"));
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
  const controls = "header button, .dock button, .tools button, #ai-card button, #overlay button";
  for (const button of document.querySelectorAll(controls)) {
    button.addEventListener("mousedown", (event) => event.preventDefault());
  }
}
