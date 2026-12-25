// Screenshot, clipboard, keyboard language and restart.
import { setupActivity } from "./activity.js";
import { lang, t } from "./i18n.js";
import { releaseKeys, switchKeyboard } from "./input.js";
import { request, send, sleep } from "./remote.js";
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

async function askInfo(modes) {
  if (document.hidden || state() === "expired") return;
  const response = await request("info");
  if (!response) return;
  const info = await response.json();
  modes.info(info);
  showInfo(info);
  showAiBusy(info.busy === "ai");
}

function setupAiNotice(modes) {
  const ask = () => askInfo(modes);
  ask();
  setInterval(ask, 3000);
  document.addEventListener("visibilitychange", ask);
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

function setupVeil(modes) {
  $("#pause").addEventListener("click", () => {
    if (modes.back()) return;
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

// ---- light mode ----

const LIGHT = "iosrc-light";

function setupLight() {
  const button = $("#light");
  const show = (on) => button.setAttribute("aria-checked", String(on));
  show(localStorage.getItem(LIGHT) === "1");
  // The agent forgets the choice when it restarts; the page is what remembers it.
  if (localStorage.getItem(LIGHT) === "1") request("quality", { light: true });
  button.addEventListener("click", () =>
    busy(button, async () => {
      const on = button.getAttribute("aria-checked") !== "true";
      if (!(await request("quality", { light: on }))) return failed(t("mode_failed"));
      localStorage.setItem(LIGHT, on ? "1" : "0");
      show(on);
      done(on ? t("light_on") : t("light_off"));
    }),
  );
}

export function setupTools(modes) {
  setupAiNotice(modes);
  setupVeil(modes);
  setupActivity(() => request("activity"));
  setupLight();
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
    if (["live", "still", "unsupported"].includes(detail) && !language) askLanguage();
  });
}
