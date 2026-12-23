// Screenshot, clipboard, rotation, keyboard language and restart.
import { switchKeyboard } from "./input.js";
import { request, send } from "./remote.js";
import { $, busy, done, failed } from "./ui.js";

// ---- screenshot ----

async function capture() {
  const response = await request("screenshot");
  if (!response) throw new Error("screenshot");
  return response.blob();
}

function fileName() {
  const stamp = new Date().toLocaleString("sv").replace(/\D/g, "");
  return `iphone-${stamp.slice(0, 8)}-${stamp.slice(8)}.png`;
}

async function save() {
  const link = document.createElement("a");
  link.href = URL.createObjectURL(await capture());
  link.download = fileName();
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 1000);
  done("Captura guardada.");
}

async function copy() {
  // The promise goes in the item so the click still counts when the PNG arrives.
  await navigator.clipboard.write([new ClipboardItem({ "image/png": capture() })]);
  done("Captura copiada en este equipo.");
}

function screenshot(id, work, message) {
  const button = $(id);
  button.addEventListener("click", () => busy(button, () => work().catch(() => failed(message))));
}

// ---- clipboard ----

function setupClipboard() {
  const form = $("#text-form");
  const input = $("#text");
  form.addEventListener("submit", (event) => {
    event.preventDefault();
    const text = input.value;
    if (!text) return input.focus();
    busy(form.querySelector("button"), async () => {
      // The server sets the iPhone pasteboard and presses Cmd+V. Kept on failure to retry.
      if (!(await send("clipboard", { text }))) return;
      if (input.value === text) input.value = "";
      done("Enviado al iPhone.");
    });
  });
  input.addEventListener("keydown", (event) => {
    if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) form.requestSubmit();
  });

  const fetchButton = $("#fetch-copied");
  const status = $("#copied-state");
  fetchButton.addEventListener("click", () =>
    busy(fetchButton, async () => {
      status.textContent = "Leyendo el iPhone…";
      $("#copied-result").hidden = true;
      const response = await request("clipboard");
      if (!response) {
        status.textContent = "No se pudo leer el iPhone. Vuelve a intentarlo.";
        return;
      }
      const { text } = await response.json();
      $("#copied").value = text ?? "";
      $("#copied-result").hidden = !text;
      status.textContent = text
        ? "Esto está copiado en el iPhone:"
        : "El portapapeles del iPhone no tiene texto.";
    }),
  );
  $("#copy-here").addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText($("#copied").value);
      done("Copiado en este equipo.");
    } catch {
      $("#copied").select();
      failed("No se pudo copiar solo: el texto quedó seleccionado, usa Ctrl+C.");
    }
  });
}

// ---- rotation ----

function setupRotation() {
  for (const direction of ["left", "right"]) {
    const button = $(`#rotate-${direction}`);
    button.addEventListener("click", () =>
      busy(button, async () => {
        if (!(await request("rotate", { direction }))) failed("No se pudo girar el iPhone.");
      }),
    );
  }
}

// ---- keyboard ----

function languageName(code) {
  try {
    return `${new Intl.DisplayNames(["es"], { type: "language" }).of(code)} · ${code}`;
  } catch {
    return code;
  }
}

let language = null;
let asking = false;

async function askLanguage() {
  if (asking) return;
  asking = true;
  $("#language").textContent = "Consultando…";
  $("#language-retry").hidden = true;
  const response = await request("language");
  language = response && (await response.json()).language;
  $("#language").textContent = language ? languageName(language) : "no disponible";
  $("#language-retry").hidden = Boolean(language);
  asking = false;
}

// ---- restart ----

function setupRestart() {
  const button = $("#restart");
  button.addEventListener("click", () =>
    busy(button, async () => {
      if (await request("restart", {})) done("Reiniciando la conexión…");
      else failed("No se pudo reiniciar. Si sigue así, abre de nuevo el visor.");
    }),
  );
}

// ---- light mode ----

const LIGHT = "iosrc-light";

function setupLight() {
  const button = $("#light");
  const show = (on) => button.setAttribute("aria-pressed", String(on));
  show(localStorage.getItem(LIGHT) === "1");
  // The agent forgets the choice when it restarts; the page is what remembers it.
  if (localStorage.getItem(LIGHT) === "1") request("quality", { light: true });
  button.addEventListener("click", () =>
    busy(button, async () => {
      const on = button.getAttribute("aria-pressed") !== "true";
      if (!(await request("quality", { light: on }))) return failed("No se pudo cambiar el modo.");
      localStorage.setItem(LIGHT, on ? "1" : "0");
      show(on);
      done(on ? "Modo ligero: imagen menos nítida y más fluida." : "Calidad normal.");
    }),
  );
}

export function setupTools() {
  setupLight();
  screenshot("#shot-save", save, "No se pudo tomar la captura.");
  screenshot("#shot-copy", copy, "No se pudo copiar la captura.");
  $("#shot-copy").hidden = !window.ClipboardItem;
  setupClipboard();
  setupRotation();
  setupRestart();
  $("#switch-keyboard").addEventListener("click", async () => {
    if (await switchKeyboard()) done("Cambio de teclado enviado.");
  });
  $("#language-retry").addEventListener("click", askLanguage);
  document.addEventListener("viewerstate", ({ detail }) => {
    // Without HEVC the page never goes live, but the rest still works.
    if ((detail === "live" || detail === "unsupported") && !language) askLanguage();
  });
}
