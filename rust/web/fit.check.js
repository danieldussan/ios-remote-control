// Run with `bun web/fit.check.js`; not served.
import assert from "node:assert/strict";
import { fit, screenSize } from "./fit.js";

const frame = [1184, 2576];
const screen = [1170, 2532];

assert.deepEqual(fit(frame, screen, 216, 1), { source: screen, target: [216, 467] });
// A dense display gets its own pixels; a zoomed one never more than the screen has.
assert.deepEqual(fit(frame, screen, 216, 2).target, [432, 935]);
assert.deepEqual(fit(frame, screen, 2000, 1).target, screen);
// Landscape video against a screenshot taken upright.
assert.deepEqual(fit([2576, 1184], screen, 2532, 1).source, [2532, 1170]);
// No screenshot yet, or a hidden canvas: the whole frame, as it comes.
assert.deepEqual(fit(frame, null, 0, 1), { source: frame, target: frame });
// The agent's size first; a still picture only when it has none, asked once.
const agent = (info) => {
  const asked = [];
  const get = async (path, options) => {
    asked.push(path);
    assert.ok(options.signal);
    if (path === "info") return { ok: true, json: async () => info };
    return { ok: true, blob: async () => "picture" };
  };
  return { asked, get };
};
const decode = async () => ({ width: 1170, height: 2532, close() {} });
const { signal } = new AbortController();
let fake = agent({ screen });
assert.deepEqual(await screenSize(fake.get, signal, decode), screen);
assert.deepEqual(fake.asked, ["info"]);
fake = agent({});
assert.deepEqual(await screenSize(fake.get, signal, decode), screen);
assert.deepEqual(fake.asked, ["info", "still"]);
// No picture, or cancelled: unknown.
const refused = async () => ({ ok: false });
assert.equal(await screenSize(refused, signal, decode), null);
const cancelled = async () => Promise.reject(new DOMException("", "AbortError"));
assert.equal(await screenSize(cancelled, signal, decode), null);
console.log("fit ok");
