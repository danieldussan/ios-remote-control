// Run with `bun web/tabs.check.js`; not served.
import assert from "node:assert/strict";
import { nextTab } from "./tabs.js";

assert.equal(nextTab("ArrowRight", 0, 3), 1);
assert.equal(nextTab("ArrowRight", 2, 3), 0);
assert.equal(nextTab("ArrowLeft", 0, 3), 2);
assert.equal(nextTab("ArrowDown", 1, 2), 0);
assert.equal(nextTab("ArrowUp", 0, 3), 2);
assert.equal(nextTab("Home", 2, 3), 0);
assert.equal(nextTab("End", 0, 3), 2);
assert.equal(nextTab("Enter", 1, 3), null);
console.log("tabs ok");
