// One place decides what covers the picture. The AI card is apart: it never covers it.

/**
 * `state` is the video's; `info` the last answer about the iPhone, where absent means unknown;
 * `seen` whether "see the screen" was chosen for this lock; `picture` is "loading" or
 * "failed" while the still mode has none to show.
 */
export function veil({ state, info, seen, picture }) {
  if (state !== "live" && state !== "still") return state;
  const none = state === "still" && picture ? `still_${picture}` : null;
  if (info.locked !== true || seen) return none;
  if (info.unlock_failed) return "unlock_failed";
  return info.auto_unlock && info.unlock_supported !== false ? "locked" : none;
}

/** Whether taps and typed keys must stay out of the iPhone. */
export const blocks = (kind) => 
  ["paused", "locked", "unlock_failed", "still_loading", "still_failed"].includes(kind);
