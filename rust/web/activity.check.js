// Run with `bun web/activity.check.js`; not served.
import assert from "node:assert/strict";
import { ago, sentence, when } from "./activity.js";
import { TEXTS } from "./i18n.js";

const es = (entry) => sentence(entry, (key) => TEXTS[key].es);

assert.equal(es({ kind: "used", by: "ai" }), "La IA usó el iPhone");
assert.equal(es({ kind: "used", by: "person" }), "Usaste el iPhone");
assert.equal(es({ kind: "text", by: "person" }), "Escribiste un texto");
// Names come from outside: no replacement pattern is interpreted.
assert.equal(es({ kind: "app_opened", by: "ai", app: "$& <b>" }), "La IA abrió $& <b>");
assert.equal(es({ kind: "apps_moved", by: "ai" }), "La IA ordenó apps");
assert.equal(es({ kind: "took_control", by: "person" }), "Tomaste el control");
assert.equal(es({ kind: "locked", by: "person" }), "Bloqueaste el iPhone");
assert.equal(es({ kind: "secret", name: "PIN", outcome: "ok" }), "Secreto PIN escrito");
assert.equal(es({ kind: "secret", name: "PIN", outcome: "ai_busy" }), "Secreto PIN no se escribió");
assert.equal(es({ kind: "unlocked", by: "ai" }), "Se desbloqueó solo");
assert.equal(es({ kind: "unlocked", by: "person" }), "Lo desbloqueaste");
assert.equal(es({ kind: "unlock_failed", by: "ai" }), "No se pudo desbloquear");
assert.equal(es({ kind: "prompt", by: "ai", outcome: "ok" }), "La IA confirmó con el PIN");
assert.equal(es({ kind: "prompt", by: "person", outcome: "ok" }), "Confirmaste con el PIN");
assert.equal(es({ kind: "prompt", by: "ai", outcome: "prompt_unsure" }), "El PIN de una confirmación puede haberse escrito o no");
assert.equal(es({ kind: "prompt", by: "ai", outcome: "prompts_off" }), "No se escribió el PIN o no funcionó en una confirmación");
assert.equal(es({ kind: "connected", link: "usb" }), "Conectado por USB");
assert.equal(es({ kind: "disconnected" }), "Se perdió la conexión");
assert.equal(es({ kind: "something_new" }), null);
assert.equal(es({ kind: "constructor" }), null);

const now = new Date(2026, 5, 10, 12, 0).getTime();
assert.equal(when(new Date(2026, 5, 10, 9, 5).getTime(), now, "es"), "09:05");
assert.match(when(new Date(2026, 5, 9, 9, 5).getTime(), now, "es"), /9.*09:05/);
assert.equal(ago(now - 10_000, now, "es"), "ahora");
assert.equal(ago(now - 120_000, now, "es"), "hace 2 minutos");
assert.equal(ago(now - 3 * 3_600_000, now, "es"), "hace 3 horas");
assert.equal(ago(now - 48 * 3_600_000, now, "es"), "anteayer");
console.log("activity ok");
