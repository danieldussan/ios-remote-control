// Entry point: wires the page.
import { request } from "./remote.js";
import { setupTools } from "./tools.js";
import { setupView, showLink, syncControls } from "./ui.js";
import { watch } from "./video.js";

setupView();
setupTools();
syncControls();
request("info").then(async (response) => response && showLink((await response.json()).link));
watch();
