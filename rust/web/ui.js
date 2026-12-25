// Status, messages and everything about how the page looks.
import { forDevice, setModel, t } from "./i18n.js";
import { blocks, veil } from "./states.js";
import { setupTabs } from "./tabs.js";

export const $ = (selector) => document.querySelector(selector);

// Input would be refused in these.
const OFFLINE = ["connecting", "reconnecting", "expired"];

export const state = () => document.body.dataset.state;

export function setState(next) {
  // Nothing brings an expired session back without reloading.
  if (state() === next || state() === "expired") return;
  document.body.dataset.state = next;
  render();
  syncControls();
  document.dispatchEvent(new CustomEvent("viewerstate", { detail: next }));
}

// ---- what is known and what covers the picture ----

let info = {};
let seen = false;
let picture = null;
const inApp = window.parent !== window;

/** Whether the picture is covered and takes neither taps nor keys. */
export const covered = () => blocks(veil({ state: state(), info, seen, picture }));

function text(node, value) {
  // Both are live regions: writing the same text again would announce it again.
  if (node.textContent !== value) node.textContent = value;
}

/** Still mode without a picture yet: "loading", "failed" or null. */
export function setPicture(next) {
  if (picture === next) return;
  picture = next;
  render();
}

export function render() {
  const kind = veil({ state: state(), info, seen, picture });
  const locked = ["live", "still"].includes(state()) && info.locked === true;
  text($("#status"), t(locked ? "locked_chip" : `state_${state()}`));
  document.body.toggleAttribute("data-locked", locked);
  if (state() !== "live") $("#fps").textContent = "";
  $("#overlay").hidden = !kind;
  $("#overlay").classList.toggle("blocks", blocks(kind));
  if (kind) text($("#overlay-text"), t(`help_${kind}`));
  $("#reconnect").hidden = kind !== "expired";
  $("#resume").hidden = kind !== "paused";
  $("#unlock").hidden = kind !== "locked" || !inApp;
  $("#see-screen").hidden = kind !== "locked" && kind !== "unlock_failed";
  $("#still-retry").hidden = kind !== "still_failed";
  const pause = state() === "paused" ? "resume" : "pause";
  $("#pause-label").textContent = t(visiting() ? "back_to_still" : pause);
}

/** "See the screen": the veil stays away until the next lock. */
export function seeScreen() {
  seen = true;
  render();
}

const visiting = () => document.body.hasAttribute("data-visit");

export function syncControls() {
  for (const control of document.querySelectorAll("[data-live]")) {
    control.disabled = OFFLINE.includes(state()) || control.getAttribute("aria-busy") === "true";
  }
  $("#restart").disabled = state() === "expired";
  // On a visit to the video it is the way back, even where the video cannot be shown.
  const stuck = state() === "unsupported" && !visiting();
  $("#pause").disabled = state() === "expired" || stuck;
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

const LOW_BATTERY = 20;

function charge({ battery, charging }) {
  if (!Number.isFinite(battery)) return "";
  const low = battery <= LOW_BATTERY;
  const node = document.createElement("span");
  // Said in words too, not by the color alone.
  node.className = low ? "low" : "";
  node.textContent = `${t(low ? "battery_low" : "battery")} ${battery} %`;
  if (charging) node.textContent += `, ${t("charging")}`;
  return node;
}

/** The header line, the "this iPhone" card and the lock. What is unknown is left out. */
export function showInfo(next) {
  info = next;
  setModel(info.model);
  if (info.locked === false) seen = false;
  const { ios, link, auto_unlock: auto } = info;
  const via = LINKS.includes(link) ? t(`link_${link}`) : "";
  const parts = [ios && forDevice(`iOS ${ios}`), via, charge(info)].filter(Boolean);
  $("#meta").replaceChildren(...parts.flatMap((part, i) => (i ? [" · ", part] : [part])));
  $("#connection").textContent = via || "—";
  const offered = info.unlock_supported !== false;
  const chosen = typeof auto === "boolean" ? t(auto ? "on" : "off") : "—";
  $("#auto-unlock").textContent = offered ? chosen : t("unlock_unsupported");
  render();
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
  const controls = 
    "header button, .dock button, .tools button, #still-bar button, #ai-card button, #overlay button";
  for (const button of document.querySelectorAll(controls)) {
    button.addEventListener("mousedown", (event) => event.preventDefault());
  }
}
