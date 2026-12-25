// bun scripts/notices.ts OUT: licences of everything that ships. Needs cargo-about and panel/node_modules.
import { existsSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

/** An SPDX expression passes when one of its OR choices has no GPL or AGPL in it. */
export function allowed(license: string): boolean {
  if (!license) return false;
  return license.replace(/[()]/g, "").split(/\s+OR\s+/).some((choice) => !/(^|\s)A?GPL/i.test(choice));
}

function panelPackages(modules: string): string[] {
  return readdirSync(modules, { withFileTypes: true }).flatMap((entry) => {
    if (!entry.isDirectory() || entry.name.startsWith(".")) return [];
    const path = join(modules, entry.name);
    if (entry.name.startsWith("@")) return panelPackages(path);
    const nested = join(path, "node_modules");
    const inside = existsSync(nested) ? panelPackages(nested) : [];
    return existsSync(join(path, "package.json")) ? [path, ...inside] : inside;
  });
}

function panelNotices(root: string): string {
  const seen = new Map<string, string>();
  const refused: string[] = [];
  for (const path of panelPackages(join(root, "panel/node_modules"))) {
    const { name, version, license } = JSON.parse(readFileSync(join(path, "package.json"), "utf8"));
    const id = `${name} ${version}`;
    if (!allowed(typeof license === "string" ? license : "")) refused.push(`${id}: ${JSON.stringify(license)}`);
    const texts = readdirSync(path)
      .filter((file) => /^(licen[cs]e|notice|copying)/i.test(file))
      .map((file) => readFileSync(join(path, file), "utf8").trim());
    seen.set(id, [`## ${id} (${license})`, ...texts].join("\n\n"));
  }
  if (refused.length) throw new Error(`licences that cannot ship:\n${refused.join("\n")}`);
  return [...seen.keys()].sort().map((id) => seen.get(id)).join("\n\n");
}

/** Every `name-*.woff2` needs an `OFL-name.txt` beside it. */
export function fontNotices(dir: string): string {
  const files = readdirSync(dir);
  const families = files.flatMap((file) => /^OFL-(.+)\.txt$/.exec(file)?.[1] ?? []).sort();
  const bare = files.filter((file) => file.endsWith(".woff2") && !families.some((name) => file.startsWith(`${name}-`)));
  if (bare.length) throw new Error(`fonts without a licence:\n${bare.join("\n")}`);
  return families.map((name) => `## ${name} (OFL-1.1)\n\n${readFileSync(join(dir, `OFL-${name}.txt`), "utf8").trim()}`).join("\n\n");
}

function rustNotices(root: string, manifest: string): string {
  const about = Bun.spawnSync(
    ["cargo", "about", "generate", "--fail", "--locked", "-c", "scripts/about.toml", "-m", manifest, "scripts/about.hbs"],
    { cwd: root, stderr: "inherit" },
  );
  if (!about.success) throw new Error(`cargo about failed for ${manifest}`);
  return about.stdout.toString().trim();
}

if (import.meta.main) {
  const root = join(import.meta.dir, "..");
  const out = process.argv[2];
  if (!out) throw new Error("usage: notices.ts OUT");
  const parts = [
    "Ares Connect includes the third-party components listed below, each under its own licence.",
    "# Agent (Rust)",
    rustNotices(root, "rust/Cargo.toml"),
    "# Desktop app (Rust)",
    rustNotices(root, "desktop/src-tauri/Cargo.toml"),
    "# Panel (JavaScript)",
    panelNotices(root),
    "# Fonts",
    fontNotices(join(root, "panel/static/fonts")),
  ];
  writeFileSync(out, `${parts.join("\n\n")}\n`);
}
