// Run with `bun web/fit.check.js`; not served.
import assert from "node:assert/strict";
import { fit } from "./fit.js";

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
console.log("fit ok");
