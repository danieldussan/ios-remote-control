// What was done with this iPhone, as told by the agent.
import { lang, t } from "./i18n.js";

const EVERY_MS = 5000;

const BY_ACTOR = ["used", "text", "app_opened", "apps_moved", "locked", "unlocked"];
const SIMPLE = ["took_control", "unlock_failed", "disconnected"];

/** The line of an entry, or null for a kind this page does not know. */
export function sentence(entry, text) {
  const { kind, by, app, name, outcome, link } = entry;
  // Replaced through functions: `app` and `name` come from outside.
  const fill = (key, value) => text(key).replace("{}", () => value);
  if (BY_ACTOR.includes(kind)) return fill(`log_${kind}_${by === "ai" ? "ai" : "person"}`, app);
  if (SIMPLE.includes(kind)) return text(`log_${kind}`);
  if (kind === "secret") return fill(outcome === "ok" ? "log_secret_ok" : "log_secret_failed", name);
  if (kind === "prompt") {
    if (outcome === "prompt_unsure") return text("log_prompt_unsure");
    return text(outcome === "ok" ? `log_prompt_ok_${by === "ai" ? "ai" : "person"}` : "log_prompt_failed");
  }
  if (kind === "connected") {
    const known = ["usb", "network", "replay"].includes(link);
    return fill("log_connected", known ? text(`link_${link}`) : "—");
  }
  return null;
}

const sameDay = (a, b) => new Date(a).toDateString() === new Date(b).toDateString();

/** The hour; the day too when it is not today. */
export function when(at, now, locale) {
  const day = sameDay(at, now) ? {} : { day: "numeric", month: "short" };
  return new Intl.DateTimeFormat(locale, { hour: "2-digit", minute: "2-digit", ...day }).format(at);
}

export function ago(at, now, locale) {
  const format = new Intl.RelativeTimeFormat(locale, { numeric: "auto" });
  const seconds = Math.max(0, Math.round((now - at) / 1000));
  if (seconds < 60) return format.format(0, "second");
  if (seconds < 3600) return format.format(-Math.floor(seconds / 60), "minute");
  if (seconds < 86_400) return format.format(-Math.floor(seconds / 3600), "hour");
  return format.format(-Math.floor(seconds / 86_400), "day");
}

function node(tag, content, className) {
  const element = document.createElement(tag);
  element.textContent = content;
  if (className) element.className = className;
  return element;
}

function row(entry, now) {
  const line = sentence(entry, t);
  if (line === null) return null;
  const time = node("time", when(entry.at, now, lang));
  time.dateTime = new Date(entry.at).toISOString();
  const item = document.createElement("li");
  item.append(time, node("span", entry.count > 1 ? `${line} × ${entry.count}` : line));
  return item;
}

/** `read` resolves to the response of `GET activity`, or null. */
export function setupActivity(read) {
  const panel = document.querySelector("#activity");
  const list = document.querySelector("#log");
  const status = document.querySelector("#log-state");
  const last = document.querySelector("#last-activity");
  let entries = null;
  let drawn = "";
  let asking = false;

  function draw(failed) {
    const now = Date.now();
    const rows = (entries ?? []).map((entry) => row(entry, now)).filter(Boolean);
    const message = failed ? "log_error" : !entries ? "log_loading" : !rows.length && "log_empty";
    status.textContent = message ? t(message) : "";
    status.hidden = !message;
    last.textContent = entries?.length ? ago(entries[0].at, now, lang) : "—";
    // Rebuilt only on a change, so a selection survives the polling.
    const next = rows.map((item) => item.textContent).join("\n");
    if (next !== drawn) list.replaceChildren(...rows);
    drawn = next;
  }

  async function ask() {
    if (asking || document.hidden || document.body.dataset.state === "expired") return;
    asking = true;
    try {
      const response = await read();
      if (response) entries = (await response.json()).entries;
      draw(!response);
    } catch {
      draw(true);
    }
    asking = false;
  }

  draw(false);
  ask();
  // ponytail: polls while the page is visible, not only on the tab: the card shows the last one.
  setInterval(ask, EVERY_MS);
  panel.addEventListener("shown", ask);
  document.addEventListener("visibilitychange", ask);
}
