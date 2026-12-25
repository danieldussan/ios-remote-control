// The on-screen keyboard of a phone or tablet: a hidden field whose changes go to the iPhone.
import { BACKSPACE, edits, steps } from "./keys.js";
import { send } from "./remote.js";
import { $, covered } from "./ui.js";

// Something to delete: without it Android reports nothing on Backspace.
const PAD = "....";
const field = $("#soft-keys");
const button = $("#keyboard-open");
let seen = PAD;

function reset() {
  field.value = seen = PAD;
  field.setSelectionRange(PAD.length, PAD.length);
}

function press(usages) {
  send("key", { usages }, { pause: 30 });
  send("key", { usages: [] }, { pause: 30 });
}

field.addEventListener("input", (event) => {
  if (covered()) return reset();
  const { deletes, insert } = edits(seen, field.value);
  seen = field.value;
  for (let i = 0; i < deletes; i++) press([BACKSPACE]);
  for (const step of steps(insert)) {
    if (step.usages) press(step.usages);
    else send("clipboard", { text: step.text });
  }
  // Rewriting the field while a word is being composed breaks the keyboard.
  if (!event.isComposing && (seen.length < PAD.length || seen.includes("\n"))) reset();
});

button.addEventListener("click", () => {
  if (document.activeElement === field) return field.blur();
  reset();
  field.focus();
});
field.addEventListener("focus", () => button.setAttribute("aria-pressed", "true"));
field.addEventListener("blur", () => button.setAttribute("aria-pressed", "false"));
