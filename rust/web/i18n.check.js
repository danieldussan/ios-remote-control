// Run with `bun web/i18n.check.js`; not served.
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { detectLang, setModel, t, TEXTS } from "./i18n.js";

for (const [key, texts] of Object.entries(TEXTS)) {
  assert.deepEqual(Object.keys(texts).sort(), ["en", "es", "pt"], key);
  assert.ok(Object.values(texts).every((text) => text.trim()), key);
}

const here = new URL(".", import.meta.url);
const used = /(?:data-i18n(?:-label)?=|\bt\()"([\w-]+)"/g;
for (const file of readdirSync(here).filter((name) => /\.(html|js)$/.test(name))) {
  if (file === "i18n.check.js") continue;
  for (const [, key] of readFileSync(new URL(file, here), "utf8").matchAll(used))
    assert.ok(Object.hasOwn(TEXTS, key), `${file}: ${key}`);
}
for (const state of ["connecting", "live", "reconnecting", "unsupported", "expired", "paused"])
  assert.ok(TEXTS[`state_${state}`], state);

assert.equal(detectLang("pt-BR"), "pt");
assert.equal(detectLang("en-US"), "en");
assert.equal(detectLang("fr-FR"), "es");
assert.equal(detectLang(undefined), "es");
assert.match(t("this_iphone"), /iPhone/);
setModel("iPad12,1");
assert.match(t("this_iphone"), /iPad$/);
setModel(undefined);
assert.match(t("this_iphone"), /iPhone/);
console.log("i18n ok");

// An undefined color renders as nothing, so every `var()` must exist.
const css = ["viewer.css", "layout.css"].map((name) => readFileSync(new URL(name, here), "utf8"));
const tokens = readFileSync(new URL("../../panel/src/lib/tokens.css", here), "utf8");
const defined = new Set([tokens, ...css].join().match(/--[\w-]+(?=:)/g));
for (const [, name] of css.join().matchAll(/var\((--[\w-]+)/g)) assert.ok(defined.has(name), name);
console.log("css ok");
