// Entry point: wires the page.
import { request } from "./remote.js";
import { setupTools } from "./tools.js";
import { $, setupView, showLink, syncControls } from "./ui.js";
import { watch } from "./video.js";

setupView();
setupTools();
syncControls();
request("info").then(async (response) => response && showLink((await response.json()).link));
watch();

// Inside the app this bar is the only one: the panel hides its own and opens its settings for us.
// Nothing secret is sent, so any parent origin will do.
if (window.parent !== window) {
  addEventListener("message", ({ source, data }) => {
    if (source === window.parent && data?.iosrc === "device") $("#title").textContent = data.name;
  });
  $("#settings").hidden = false;
  $("#settings").addEventListener("click", () =>
    window.parent.postMessage({ iosrc: "settings" }, "*"),
  );
  window.parent.postMessage({ iosrc: "ready" }, "*");
}
