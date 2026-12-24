// What a soft keyboard changed, as things the iPhone understands.
const SHIFT = 0xe1;
export const BACKSPACE = 0x2a;
const NAMED = { " ": 0x2c, "\n": 0x28, 0: 0x27 };

/** Turns `before` into `after` with backspaces and then an insertion, as typing does. */
export function edits(before, after) {
  const [old, next] = [Array.from(before), Array.from(after)];
  let same = 0;
  while (same < old.length && old[same] === next[same]) same++;
  return { deletes: old.length - same, insert: next.slice(same).join("") };
}

// Only letters, digits, space and Enter sit on the same key in the iPhone's Latin layouts.
// ponytail: AZERTY/QWERTZ swap some letters; paste everything if such a user shows up.
function usage(char) {
  if (char in NAMED) return [NAMED[char]];
  if (/^[a-z]$/.test(char)) return [0x04 + char.charCodeAt(0) - 97];
  if (/^[A-Z]$/.test(char)) return [SHIFT, 0x04 + char.charCodeAt(0) - 65];
  if (/^[1-9]$/.test(char)) return [0x1e + Number(char) - 1];
}

/** `{usages}` to press, or `{text}` to paste for everything a key cannot say. */
export function steps(text) {
  const out = [];
  for (const char of text) {
    const usages = usage(char);
    if (usages) out.push({ usages });
    else if (out.at(-1)?.text) out.at(-1).text += char;
    else out.push({ text: char });
  }
  return out;
}
