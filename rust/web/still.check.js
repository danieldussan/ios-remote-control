// Run with `bun web/still.check.js`; not served.
import assert from "node:assert/strict";
import { acts, age, stills } from "./still.js";

function fake() {
  let time = 0;
  let timers = [];
  const asked = [];
  const drawn = [];
  const events = [];
  const shot = stills({
    get: (signal) => new Promise((resolve) => asked.push({ signal, resolve })),
    decode: async (response) => response.picture,
    draw: (picture) => drawn.push(picture),
    changed: (status, event) => event && events.push(event),
    now: () => time,
    later: (work, ms) => {
      const timer = { work, at: time + ms };
      timers.push(timer);
      return timer;
    },
    cancel: (timer) => (timers = timers.filter((other) => other !== timer)),
  });
  const tick = async () => new Promise((resolve) => setImmediate(resolve));
  return {
    shot,
    asked,
    drawn,
    events,
    async pass(ms) {
      time += ms;
      const due = timers.filter((timer) => timer.at <= time);
      timers = timers.filter((timer) => timer.at > time);
      for (const timer of due) timer.work();
      await tick();
    },
    async answer(response) {
      asked.at(-1).resolve(response);
      await tick();
    },
  };
}
const ok = (picture) => ({ ok: true, status: 200, picture });
const failure = (status) => ({ ok: false, status });

// Nothing is asked before it is started, nor on actions.
let page = fake();
page.shot.acted();
page.shot.refresh(true);
await page.pass(5000);
assert.equal(page.asked.length, 0);

// Five quick actions give one picture, 900 ms after the last one.
page.shot.start();
await page.answer(ok("first"));
for (let i = 0; i < 5; i++) {
  page.shot.acted();
  await page.pass(100);
}
assert.equal(page.asked.length, 1);
await page.pass(800);
assert.equal(page.asked.length, 2);

// Actions and clicks while one is on its way: exactly one more.
page.shot.acted();
await page.pass(900);
page.shot.refresh(true);
page.shot.refresh();
assert.equal(page.asked.length, 2);
await page.answer(ok("second"));
assert.equal(page.asked.length, 3);
await page.answer(ok("third"));
assert.equal(page.asked.length, 3);
assert.deepEqual(page.drawn, ["first", "second", "third"]);
assert.equal(page.events.at(-1).byHand, true);

// A failure keeps the picture and its age, is told once and retried with growing pauses.
const taken = page.shot.status.at;
await page.pass(1000);
page.shot.refresh();
await page.answer(failure(503));
assert.equal(page.shot.status.failed, true);
assert.equal(page.shot.status.at, taken);
assert.equal(page.drawn.length, 3);
assert.equal(page.events.at(-1).broke, true);
await page.pass(5000);
assert.equal(page.asked.length, 5);
await page.answer(null);
assert.equal(page.events.at(-1).broke, false);
await page.pass(5000);
assert.equal(page.asked.length, 5);
await page.pass(5000);
assert.equal(page.asked.length, 6);

// The iPhone stopped sending: nothing by itself, not even what was waiting.
page.shot.refresh();
await page.answer(failure(504));
await page.pass(600_000);
assert.equal(page.asked.length, 6);
page.shot.refresh(true);
assert.equal(page.asked.length, 7);

// Stopping cancels the request, the timers and whatever arrives late.
page.shot.acted();
page.shot.stop();
assert.ok(page.asked.at(-1).signal.aborted);
await page.answer(ok("late"));
await page.pass(600_000);
assert.equal(page.asked.length, 7);
assert.equal(page.drawn.length, 3);

// An expired session ends it.
page = fake();
page.shot.start();
await page.answer(failure(401));
await page.pass(600_000);
assert.equal(page.asked.length, 1);

// Letting go of keys and points in the middle of a drag are not actions.
assert.ok(!acts("touch", { type: "contact" }));
assert.ok(!acts("key", { usages: [] }));
assert.ok(acts("key", { usages: [4] }));
assert.ok(acts("touch", { type: "tap" }));
assert.ok(acts("touch", { type: "release" }));
assert.ok(acts("button", { name: "home" }));

assert.deepEqual([age(-5), age(12_400), age(90_000), age(7_300_000)], ["0 s", "12 s", "1 min", "2 h"]);
console.log("still ok");
