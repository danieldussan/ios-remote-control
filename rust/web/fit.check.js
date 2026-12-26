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
// The agent's size first, then the remembered one; a still picture only with neither.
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
const shelf = (stored) => {
  const items = new Map(stored === undefined ? [] : [["screen", stored]]);
  return {
    items,
    getItem: (key) => items.get(key) ?? null,
    setItem: (key, value) => items.set(key, value),
  };
};
const size = (get, store = shelf()) => screenSize(get, signal, store, "screen", decode);
const decode = async () => ({ width: 1170, height: 2532, close() {} });
const { signal } = new AbortController();
let fake = agent({ screen });
let store = shelf("[1, 2]");
assert.deepEqual(await size(fake.get, store), screen);
assert.deepEqual(fake.asked, ["info"]);
assert.equal(store.items.get("screen"), JSON.stringify(screen));
fake = agent({});
assert.deepEqual(await size(fake.get, store), screen);
assert.deepEqual(fake.asked, ["info"]);
for (const garbage of [undefined, "nope", "[1170]", "[0, 2532]", "[1.5, 2]", '["1", "2"]', "{}"]) {
  fake = agent({});
  store = shelf(garbage);
  assert.deepEqual(await size(fake.get, store), screen);
  assert.deepEqual(fake.asked, ["info", "still"], String(garbage));
  assert.equal(store.items.get("screen"), JSON.stringify(screen));
}
// A store that throws counts as empty.
const broken = () => {
  throw new Error("SecurityError");
};
fake = agent({});
assert.deepEqual(await size(fake.get, { getItem: broken, setItem: broken }), screen);
assert.deepEqual(fake.asked, ["info", "still"]);
// No picture, or cancelled: unknown, and nothing is stored.
const refused = async () => ({ ok: false });
const cancelled = async () => Promise.reject(new DOMException("", "AbortError"));
for (const get of [refused, cancelled]) {
  store = shelf();
  assert.equal(await size(get, store), null);
  assert.equal(store.items.size, 0);
}
console.log("fit ok");
