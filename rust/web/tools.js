// Screenshot, clipboard, keyboard language and restart.
import { setupActivity } from "./activity.js";
import { lang, t } from "./i18n.js";
import { releaseKeys, switchKeyboard } from "./input.js";
import { request, send, sleep } from "./remote.js";
import { markOf, marker, storedLevel } from "./states.js";
import { nextTab } from "./tabs.js";
import { $, busy, done, failed, seeScreen, showAiBusy, showInfo, state } from "./ui.js";
import { pause, resume } from "./video.js";

// ---- screenshot ----

async function capture() {
  const response = await request("screenshot");
  if (!response) throw new Error("screenshot");
  return response.blob();
}

function fileName() {
  const stamp = new Date().toLocaleString("sv").replace(/\D/g, "");
  return `iphone-${stamp.slice(0, 8)}-${stamp.slice(8)}.png`;
}

async function save() {
  const link = document.createElement("a");
  link.href = URL.createObjectURL(await capture());
  link.download = fileName();
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 1000);
  done(t("shot_saved"));
}

async function copy() {
  // The promise goes in the item so the click still counts when the PNG arrives.
  await navigator.clipboard.write([new ClipboardItem({ "image/png": capture() })]);
  done(t("shot_copied"));
}

function screenshot(id, work, message) {
  const button = $(id);
  button.addEventListener("click", () => busy(button, () => work().catch(() => failed(message))));
}

// ---- clipboard ----

function setupClipboard() {
  const form = $("#text-form");
  const input = $("#text");
  form.addEventListener("submit", (event) => {
    event.preventDefault();
    const text = input.value;
    if (!text) return input.focus();
    busy(form.querySelector("button"), async () => {
      // The server sets the iPhone pasteboard and presses Cmd+V. Kept on failure to retry.
      if (!(await send("clipboard", { text }))) return;
      if (input.value === text) input.value = "";
      done(t("sent"));
    });
  });
  input.addEventListener("keydown", (event) => {
    if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) form.requestSubmit();
  });

  const fetchButton = $("#fetch-copied");
  const status = $("#copied-state");
  fetchButton.addEventListener("click", () =>
    busy(fetchButton, async () => {
      status.textContent = t("reading");
      $("#copied-result").hidden = true;
      const response = await request("clipboard");
      if (!response) {
        status.textContent = t("read_failed");
        return;
      }
      const { text } = await response.json();
      $("#copied").value = text ?? "";
      $("#copied-result").hidden = !text;
      status.textContent = text ? t("is_copied") : t("no_text");
    }),
  );
  $("#copy-here").addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText($("#copied").value);
      done(t("copied_here"));
    } catch {
      $("#copied").select();
      failed(t("select_copy"));
    }
  });
}

// ---- keyboard ----

function languageName(code) {
  try {
    return `${new Intl.DisplayNames([lang], { type: "language" }).of(code)} · ${code}`;
  } catch {
    return code;
  }
}

let language = null;
let asking = false;

async function askLanguage() {
  if (asking) return;
  asking = true;
  $("#language").textContent = t("asking");
  $("#language-retry").hidden = true;
  const response = await request("language");
  language = response && (await response.json()).language;
  $("#language").textContent = language ? languageName(language) : t("unavailable");
  $("#language-retry").hidden = Boolean(language);
  asking = false;
}

// ---- restart ----

function setupRestart() {
  const button = $("#restart");
  button.addEventListener("click", () =>
    busy(button, async () => {
      if (await request("restart", {})) done(t("restarting"));
      else failed(t("restart_failed"));
    }),
  );
}

// ---- an AI using the iPhone ----

async function askInfo() {
  if (document.hidden || state() === "expired") return;
  const current = mark.ask();
  const response = await request("info");
  if (!response) return;
  const info = await response.json();
  showInfo(info);
  const fresh = current(info);
  if (fresh) showLevel(markOf(fresh), fresh.level);
  showAiBusy(info.busy === "ai");
}

function setupAiNotice() {
  askInfo();
  setInterval(askInfo, 3000);
  document.addEventListener("visibilitychange", askInfo);
  const button = $("#take");
  button.addEventListener("click", () =>
    busy(button, async () => {
      if (!(await request("take", {}))) return failed(t("take_failed"));
      showAiBusy(false);
      done(t("taken"));
    }),
  );
}

// ---- pause and lock ----

function setupVeil() {
  $("#pause").addEventListener("click", () => {
    if (state() === "paused") return resume();
    releaseKeys();
    pause();
  });
  $("#resume").addEventListener("click", resume);
  $("#see-screen").addEventListener("click", seeScreen);
  // The panel calls the agent and shows the result: this page never handles a PIN.
  const unlock = $("#unlock");
  unlock.addEventListener("click", () =>
    busy(unlock, () => {
      window.parent.postMessage({ iosrc: "unlock" }, "*");
      return sleep(3000);
    }),
  );
}

// ---- video level ----

const mark = marker();
// One change at a time, in the order chosen.
let changing = Promise.resolve();

const radios = () => [...document.querySelectorAll("#quality [role=radio]")];

// What the last `info` said is in use.
let inUse = null;

/** Marks the choice. What is unknown leaves the mark as it was. */
function showLevel(choice, level = inUse) {
  const all = radios();
  const chosen = all.find((radio) => radio.dataset.level === choice);
  if (!chosen) return;
  for (const radio of all) {
    radio.setAttribute("aria-checked", String(radio === chosen));
    radio.tabIndex = radio === chosen ? 0 : -1;
  }
  inUse = level;
  // Its line stays when empty, so nothing moves. Not a live region: it changes by itself.
  const now = choice === "auto" && level;
  $("#level-now").textContent = now ? `${t("level_now")}: ${t(`level_${level}`)}` : "\u00a0";
}

function setupQuality() {
  const key = `iosrc-level:${location.pathname}`;
  const choose = (radio, level) => {
    const settle = mark.choose();
    // Not `busy`: disabling the radio would drop the keyboard focus.
    radio?.setAttribute("aria-busy", "true");
    changing = changing.then(async () => {
      const sent = await request("quality", { level }).catch(() => null);
      settle();
      radio?.removeAttribute("aria-busy");
      if (!sent) return failed(t("mode_failed"));
      localStorage.setItem(key, level);
      showLevel(level, level === "auto" ? inUse : level);
    });
  };
  const group = $("#quality");
  group.addEventListener("click", (event) => {
    const radio = event.target.closest("[role=radio]");
    if (radio) choose(radio, radio.dataset.level);
  });
  group.addEventListener("keydown", (event) => {
    const all = radios();
    const next = nextTab(event.code, all.indexOf(event.target), all.length);
    if (next === null || event.ctrlKey || event.altKey || event.metaKey) return;
    event.preventDefault();
    all[next].focus();
    all[next].click();
  });
  // The agent forgets the choice when it restarts; the page is what remembers it.
  const stored = storedLevel(localStorage.getItem(key), localStorage.getItem("iosrc-light"));
  if (stored) choose(null, stored);
}

export function setupTools() {
  setupQuality();
  setupAiNotice();
  setupVeil();
  setupActivity(() => request("activity"));
  screenshot("#shot-save", save, t("shot_failed"));
  screenshot("#shot", save, t("shot_failed"));
  screenshot("#shot-copy", copy, t("shot_copy_failed"));
  $("#shot-copy").hidden = !window.ClipboardItem;
  setupClipboard();
  setupRestart();
  $("#switch-keyboard").addEventListener("click", async () => {
    if (await switchKeyboard()) done(t("keyboard_sent"));
  });
  $("#language-retry").addEventListener("click", askLanguage);
  document.addEventListener("viewerstate", ({ detail }) => {
    // Without HEVC the page never goes live, but the rest still works.
    if ((detail === "live" || detail === "unsupported") && !language) askLanguage();
  });
}
