// Entry point: wires the page.
import { t } from "./i18n.js";
import { releaseKeys } from "./input.js";
import { ask } from "./remote.js";
import { setupStill } from "./still.js";
import { setupTools } from "./tools.js";
import "./typing.js";
import { $, done, failed, render, setPicture, setState, setupView, state, syncControls } from "./ui.js";
import { stop, watch } from "./video.js";

setupView();
const refresh = () => {
  render();
  syncControls();
};
// Neither video nor still picture until the agent says which: the first `info` decides.
const page = { $, t, ask, watch, stop, state, setState, refresh, setPicture, done, failed, releaseKeys };
setupTools(setupStill(page));
syncControls();

$("#reconnect").addEventListener("click", async () => {
  // Inside the app only the panel holds the new token, so the whole panel reloads.
  if (window.parent !== window && document.referrer) window.top.location.href = document.referrer;
  else if ((await fetch("info").catch(() => null))?.ok) location.reload();
  else failed(t("open_again"));
});

// Inside the app the panel owns search, secrets and settings: this page only asks for them.
// Nothing secret is sent, so any parent origin will do.
if (window.parent !== window) {
  addEventListener("message", ({ source, data }) => {
    if (source === window.parent && data?.iosrc === "device") $("#title").textContent = data.name;
  });
  for (const node of document.querySelectorAll(".in-app")) node.hidden = false;
  for (const [id, iosrc] of [["#search", "palette"], ["#secret", "secret"], ["#settings", "settings"]])
    $(id).addEventListener("click", () => window.parent.postMessage({ iosrc }, "*"));
  window.parent.postMessage({ iosrc: "ready" }, "*");
}
