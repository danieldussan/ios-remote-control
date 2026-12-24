// Entry point: wires the page.
import { t } from "./i18n.js";
import { request } from "./remote.js";
import { setupTools } from "./tools.js";
import "./typing.js";
import { $, failed, setupView, showLink, syncControls } from "./ui.js";
import { watch } from "./video.js";

setupView();
setupTools();
syncControls();
request("info").then(async (response) => response && showLink((await response.json()).link));
watch();

$("#reconnect").addEventListener("click", async () => {
  // Inside the app only the panel holds the new token, so the whole panel reloads.
  if (window.parent !== window && document.referrer) window.top.location.href = document.referrer;
  else if ((await fetch("info").catch(() => null))?.ok) location.reload();
  else failed(t("open_again"));
});

// Inside the app this bar is the only one: the panel hides its own and opens its settings for us.
// Nothing secret is sent, so any parent origin will do.
if (window.parent !== window) {
  addEventListener("message", ({ source, data }) => {
    if (source === window.parent && data?.iosrc === "device") $("#title").textContent = data.name;
  });
  for (const [id, iosrc] of [["#settings", "settings"], ["#ai", "ai"]]) {
    $(id).hidden = false;
    $(id).addEventListener("click", () => window.parent.postMessage({ iosrc }, "*"));
  }
  window.parent.postMessage({ iosrc: "ready" }, "*");
}
