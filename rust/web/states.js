// One place decides what covers the picture. The AI card is apart: it never covers it.

/**
 * `state` is the video's; `info` the last answer about the iPhone, where absent means unknown;
 * `seen` whether "see the screen" was chosen for this lock.
 */
export function veil({ state, info, seen }) {
  if (state !== "live") return state;
  if (info.locked !== true || seen) return null;
  if (info.unlock_failed) return "unlock_failed";
  return info.auto_unlock && info.unlock_supported !== false ? "locked" : null;
}

/** Whether taps and typed keys must stay out of the iPhone. */
export const blocks = (kind) => ["paused", "locked", "unlock_failed"].includes(kind);

// ---- the video level ----

/** The choice an `info` shows: the level, unless the agent is choosing it. */
export const markOf = ({ auto, level }) => (auto ? "auto" : level);

/**
 * Keeps the mark from going back: what `info` says counts only if no choice was being
 * made between asking for it and reading it.
 */
export function marker() {
  let pending = 0;
  let version = 0;
  return {
    ask() {
      const at = version;
      return (level) => (pending || at !== version ? null : level);
    },
    choose() {
      pending++;
      version++;
      return () => {
        pending--;
        version++;
      };
    },
  };
}
