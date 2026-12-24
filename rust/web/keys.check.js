// Run with `bun web/keys.check.js`; not served.
import assert from "node:assert/strict";
import { edits, steps } from "./keys.js";

assert.deepEqual(edits("ab", "abc"), { deletes: 0, insert: "c" });
assert.deepEqual(edits("abc", "ab"), { deletes: 1, insert: "" });
// Android replaces the whole word when a suggestion is taken.
assert.deepEqual(edits("..ola", "..hola "), { deletes: 3, insert: "hola " });
assert.deepEqual(edits("a😀", "a"), { deletes: 1, insert: "" });

assert.deepEqual(steps("a1 \n"), [
  { usages: [0x04] },
  { usages: [0x1e] },
  { usages: [0x2c] },
  { usages: [0x28] },
]);
assert.deepEqual(steps("B"), [{ usages: [0xe1, 0x05] }]);
// Whatever depends on the iPhone layout is pasted, in one piece.
assert.deepEqual(steps("ñ, a"), [{ text: "ñ," }, { usages: [0x2c] }, { usages: [0x04] }]);
console.log("keys ok");
