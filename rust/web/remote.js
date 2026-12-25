// What is sent to the iPhone: one request in flight and in order.
import { t } from "./i18n.js";
import { acts } from "./still.js";
import { failed, setState, showAiBusy } from "./ui.js";

export const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

const queue = [];
let sending = false;

/** `fetch` that notices an expired session and an AI holding the iPhone. */
export async function ask(path, body, signal) {
  const options = body
    ? {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify(body),
        signal,
      }
    : { signal };
  const response = await fetch(path, options).catch(() => null);
  if (response?.status === 401) setState("expired");
  if (response?.status === 423) showAiBusy(true);
  return response;
}

/** Resolves to null when there is no usable answer. */
export async function request(path, body) {
  const response = await ask(path, body);
  return response?.ok ? response : null;
}

/** Resolves to whether the iPhone got it. Only the newest point of a drag waits. */
export function send(path, body, { first = false, pause = 0 } = {}) {
  return new Promise((resolve) => {
    const last = queue.at(-1);
    if (body.type === "contact" && last?.body.type === "contact" && !last.first) {
      last.body = body;
      last.resolve.push(resolve);
    } else queue.push({ path, body, first, pause, resolve: [resolve] });
    pump();
  });
}

const settle = (item, ok) => item.resolve.forEach((resolve) => resolve(ok));

async function pump() {
  if (sending) return;
  sending = true;
  while (queue.length) {
    const item = queue.shift();
    if (item.pause) await sleep(item.pause);
    const started = performance.now();
    const response = await ask(item.path, item.body);
    const ok = Boolean(response?.ok);
    settle(item, ok);
    if (ok && acts(item.path, item.body)) document.dispatchEvent(new CustomEvent("acted"));
    if (!ok) {
      // Never replay: the server releases whatever stayed pressed.
      queue.splice(0).forEach((dropped) => settle(dropped, false));
      // On 423 the notice already says why.
      if (response?.status !== 423) failed(t("action_lost"));
    } else if (item.body.type === "contact") {
      await sleep(1000 / 60 - (performance.now() - started));
    }
  }
  sending = false;
}
