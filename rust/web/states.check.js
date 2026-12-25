// Run with `bun web/states.check.js`; not served.
import assert from "node:assert/strict";
import { blocks, markOf, veil, marker, storedLevel } from "./states.js";

const locked = { locked: true, auto_unlock: true };
const on = (state, info = {}, seen = false) => veil({ state, info, seen });

// session expired > unsupported > paused > reconnecting > locked > nothing
for (const state of ["expired", "unsupported", "paused", "reconnecting", "connecting"])
  assert.equal(on(state, locked), state);
assert.equal(on("live", locked), "locked");
assert.equal(on("live"), null);
// Unknown is not locked, and without auto unlock the owner unlocks by hand.
assert.equal(on("live", { auto_unlock: true }), null);
assert.equal(on("live", { locked: true, auto_unlock: false }), null);
assert.equal(on("live", { locked: true, auto_unlock: true, unlock_supported: false }), null);
assert.equal(on("live", { locked: false, auto_unlock: true, unlock_failed: true }), null);
assert.equal(on("live", { ...locked, unlock_failed: true }), "unlock_failed");
// "Ver pantalla".
assert.equal(on("live", locked, true), null);
assert.equal(on("live", { ...locked, unlock_failed: true }, true), null);

// What is covered takes no taps and no keys; a lost picture behaves as it always did.
for (const kind of ["paused", "locked", "unlock_failed"]) assert.ok(blocks(kind), kind);
for (const kind of [null, "connecting", "reconnecting"]) assert.ok(!blocks(kind), String(kind));
console.log("states ok");

// ---- the video level ----
assert.equal(storedLevel(null, null), null);
assert.equal(storedLevel(null, "1"), "light");
assert.equal(storedLevel(null, "0"), null);
assert.equal(storedLevel("normal", "1"), "normal");
assert.equal(storedLevel("auto", "1"), "auto");
// The agent is already in automatic: nothing is sent.
assert.equal(storedLevel(null, null), null);
assert.equal(markOf({ auto: true, level: "light" }), "auto");
assert.equal(markOf({ auto: false, level: "light" }), "light");
assert.equal(storedLevel("ultra", null), null);
{
  const mark = marker();
  assert.equal(mark.ask()("light"), "light");
  const before = mark.ask();
  const settle = mark.choose();
  const during = mark.ask();
  assert.equal(mark.ask()("normal"), null);
  settle();
  // Neither can say what was in use after the change.
  assert.equal(before("normal"), null);
  assert.equal(during("normal"), null);
  assert.equal(mark.ask()("light"), "light");
}
console.log("level ok");
