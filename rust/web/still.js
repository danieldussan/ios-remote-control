// Control on a still picture: when it is asked, and how the page shows it. Imports
// nothing that needs a page, so the scheduling is checked without one.

const AFTER_ACTION_MS = 900;
const RETRY_MS = 5000;
const RETRY_MAX_MS = 60_000;
// A tap on a picture this old may land on something else.
const OLD_MS = 60_000;

/** Whether an input the iPhone got can have changed its screen. */
export const acts = (path, body) => body.type !== "contact" && !(path === "key" && !body.usages.length);

export function age(ms) {
  const seconds = Math.max(0, Math.round(ms / 1000));
  if (seconds < 60) return `${seconds} s`;
  if (seconds < 3600) return `${Math.floor(seconds / 60)} min`;
  return `${Math.floor(seconds / 3600)} h`;
}

/**
 * One request at a time. `changed(status, event)` carries an event only when a request
 * ends: `byHand` if a person asked for it, `broke` if it is the first one to fail.
 */
export function stills({ get, decode, draw, changed, now, later, cancel }) {
  const status = { busy: false, at: null, failed: false };
  let active = false;
  let flight = null;
  let again = null; // what was asked while one was on its way
  let acting;
  let retry;
  let failures = 0;

  async function refresh(byHand = false) {
    if (!active) return;
    if (flight) {
      again = { byHand: byHand || Boolean(again?.byHand) };
      return;
    }
    cancel(retry);
    const abort = new AbortController();
    flight = abort;
    const at = now();
    status.busy = true;
    changed(status);
    const response = await get(abort.signal);
    const picture = response?.ok ? await decode(response).catch(() => null) : null;
    if (flight !== abort) return;
    if (response?.status === 401) return stop();
    flight = null;
    const broke = !picture && !status.failed;
    status.busy = false;
    status.failed = !picture;
    if (picture) {
      draw(picture);
      status.at = at;
      failures = 0;
    } else if (response?.status === 504) {
      // The iPhone stopped sending: asking again is for the person to decide.
      again = null;
    } else {
      retry = later(() => refresh(), Math.min(RETRY_MS * 2 ** failures++, RETRY_MAX_MS));
    }
    changed(status, { byHand, broke });
    const next = again;
    again = null;
    if (next) refresh(next.byHand);
  }

  function acted() {
    if (!active) return;
    cancel(acting);
    acting = later(() => refresh(), AFTER_ACTION_MS);
  }

  function start() {
    active = true;
    failures = 0;
    status.at = null;
    status.failed = false;
    refresh();
  }

  function stop() {
    active = false;
    flight?.abort();
    flight = null;
    again = null;
    status.busy = false;
    cancel(acting);
    cancel(retry);
  }

  return { status, refresh, acted, start, stop };
}

/**
 * Switches between video and still picture as the iPhone's setting says. `page` is what
 * it needs from the rest: `{ $, t, ask, watch, stop, state, setState, refresh, setPicture,
 * done, failed, releaseKeys }`.
 */
export function setupStill(page) {
  const { $, t, state } = page;
  const canvas = $("#screen");
  let saver;
  let locked;
  let mode = null;
  let visiting = false; // "see the video", for this visit only

  const shot = stills({
    get: (signal) => page.ask("still", undefined, signal),
    decode: async (response) => createImageBitmap(await response.blob()),
    draw(image) {
      // At its own size: taps are measured against the box, so they need no change.
      canvas.width = image.width;
      canvas.height = image.height;
      canvas.style.setProperty("--ratio", image.width / image.height);
      canvas.getContext("2d").drawImage(image, 0, 0);
      image.close();
    },
    changed(status, event) {
      page.setPicture(status.at !== null ? null : status.failed && !status.busy ? "failed" : "loading");
      paint();
      if (!event) return;
      // A screen reader hears what was asked by hand and what stopped working.
      if (status.failed) {
        if (event.byHand || event.broke) page.failed(t("still_lost"));
      } else if (event.byHand) page.done(t("still_updated"));
    },
    now: Date.now,
    later: setTimeout.bind(globalThis),
    cancel: clearTimeout.bind(globalThis),
  });

  function paint() {
    const { busy, at, failed } = shot.status;
    const on = mode === "still" && state() === "still";
    const passed = at === null ? 0 : Date.now() - at;
    document.body.toggleAttribute("data-old", on && at !== null && (failed || passed > OLD_MS));
    document.body.toggleAttribute("data-busy", on && busy);
    const shown = at === null ? "" : t("still_ago").replace("{}", age(passed));
    $("#age").textContent = !on ? "" : busy ? t("still_updating") : shown;
  }

  function enter(next) {
    document.body.toggleAttribute("data-visit", visiting);
    if (next !== mode) {
      mode = next;
      if (mode === "still") {
        page.stop();
        page.setState("still");
        shot.start();
      } else {
        shot.stop();
        page.setPicture(null);
        paint();
        page.watch();
      }
    }
    page.refresh();
  }

  document.addEventListener("acted", shot.acted);
  for (const id of ["#still-refresh", "#still-retry"])
    $(id).addEventListener("click", () => shot.refresh(true));
  $("#still-video").addEventListener("click", () => {
    visiting = true;
    enter("video");
  });
  setInterval(paint, 1000);

  return {
    /** Each answer about the iPhone; the first one decides how the page opens. */
    info(info) {
      const unlocked = locked === true && info.locked === false;
      locked = info.locked;
      const wanted = info.data_saver === true;
      if (wanted !== saver) {
        saver = wanted;
        visiting = false;
        enter(saver ? "still" : "video");
      } else if (unlocked) shot.acted();
    },
    /** Whether there was a visit to the video to go back from. */
    back() {
      if (!visiting) return false;
      visiting = false;
      page.releaseKeys();
      enter("still");
      return true;
    },
  };
}
