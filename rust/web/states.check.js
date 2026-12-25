// Run with `bun web/states.check.js`; not served.
import assert from "node:assert/strict";
import { blocks, veil } from "./states.js";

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

// A still picture is covered like the video, and takes input when nothing covers it.
assert.equal(on("still"), null);
assert.equal(on("still", locked), "locked");
assert.equal(on("still", { ...locked, unlock_failed: true }), "unlock_failed");
assert.equal(on("still", locked, true), null);
// Before the first picture there is nothing to tap on.
assert.equal(veil({ state: "still", info: {}, seen: false, picture: "loading" }), "still_loading");
assert.equal(veil({ state: "still", info: {}, seen: false, picture: "failed" }), "still_failed");
assert.equal(veil({ state: "still", info: locked, seen: false, picture: "loading" }), "locked");
assert.equal(veil({ state: "live", info: {}, seen: false, picture: "loading" }), null);
for (const kind of ["still_loading", "still_failed"]) assert.ok(blocks(kind), kind);

// What is covered takes no taps and no keys; a lost picture behaves as it always did.
for (const kind of ["paused", "locked", "unlock_failed"]) assert.ok(blocks(kind), kind);
for (const kind of [null, "connecting", "reconnecting"]) assert.ok(!blocks(kind), String(kind));
console.log("states ok");
