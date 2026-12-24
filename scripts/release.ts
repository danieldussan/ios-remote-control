// Release steps of .github/workflows/release.yml:
//   bun scripts/release.ts check [TAG] | matrix [--test] | collect PLATFORM OUT | manifest DIR VERSION NOTES
import { createHash } from "node:crypto";
import { appendFileSync, copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";

const RELEASES = "https://github.com/danieldussan/ares-connect-releases/releases";
const APP = "desktop/src-tauri";

/** The one place that says what is released. Add a platform here once a person has tested it. */
const ENABLED = ["linux", "windows"] as const;
/** Built only by a manual run, so that somebody can try them. Never published. */
const TRIAL = ["darwin"] as const;

const PLATFORMS = {
  linux: {
    os: "ubuntu-24.04",
    bundles: "deb,appimage",
    triple: "x86_64-unknown-linux-gnu",
    target: "linux-x86_64",
    updater: "ares-connect-linux-x86_64.AppImage",
    files: { "deb/.deb": "ares-connect-linux-x86_64.deb", "appimage/.AppImage": "ares-connect-linux-x86_64.AppImage" },
  },
  windows: {
    os: "windows-latest",
    bundles: "nsis",
    triple: "x86_64-pc-windows-msvc",
    target: "windows-x86_64",
    updater: "ares-connect-windows-x86_64.exe",
    files: { "nsis/.exe": "ares-connect-windows-x86_64.exe" },
  },
  darwin: {
    os: "macos-latest",
    bundles: "app,dmg",
    triple: "aarch64-apple-darwin",
    target: "darwin-aarch64",
    updater: "ares-connect-darwin-aarch64.app.tar.gz",
    files: { "dmg/.dmg": "ares-connect-darwin-aarch64.dmg", "macos/.app.tar.gz": "ares-connect-darwin-aarch64.app.tar.gz" },
  },
};
export type Platform = keyof typeof PLATFORMS;

export function matrix(test = false) {
  const names = test ? [...ENABLED, ...TRIAL] : ENABLED;
  return { include: names.map((name) => ({ name, os: PLATFORMS[name].os, bundles: PLATFORMS[name].bundles })) };
}

/** What would make the release wrong, before anything is compiled. */
export function preflight(root: string, tag?: string): string[] {
  const read = (file: string) => readFileSync(join(root, file), "utf8");
  const app = JSON.parse(read(`${APP}/tauri.conf.json`));
  const cargo = (file: string) => (Bun.TOML.parse(read(file)) as { package: { version: string } }).package.version;
  const versions = {
    [`${APP}/tauri.conf.json`]: app.version,
    [`${APP}/Cargo.toml`]: cargo(`${APP}/Cargo.toml`),
    "rust/Cargo.toml": cargo("rust/Cargo.toml"),
    "panel/package.json": JSON.parse(read("panel/package.json")).version,
  };
  const want = tag ?? `v${app.version}`;
  const problems = Object.entries(versions)
    .filter(([, version]) => `v${version}` !== want)
    .map(([file, version]) => `${file} is ${version}, the release is ${want}`);
  const pubkey: string = app.plugins?.updater?.pubkey ?? "";
  if (!pubkey || pubkey.startsWith("REPLACE_ME")) {
    problems.push(`the updater pubkey is not filled in ${APP}/tauri.conf.json (plugins.updater.pubkey)`);
  }
  return problems;
}

/** Copies the build of this machine into `out` under the public names. */
export async function collect(root: string, platform: Platform, out: string) {
  const { files, triple } = PLATFORMS[platform];
  const release = join(root, APP, "target/release");
  mkdirSync(out, { recursive: true });

  const exe = platform === "windows" ? ".exe" : "";
  const agent = `ares-connect-agent-${triple}${exe}`;
  copyFileSync(join(root, APP, "binaries", agent), join(out, agent));

  for (const [source, name] of Object.entries(files)) {
    const [folder, suffix] = source.split("/") as [string, string];
    const dir = join(release, "bundle", folder);
    const found = readdirSync(dir).filter((file) => file.endsWith(suffix));
    if (found.length !== 1) throw new Error(`${dir}: expected one ${suffix}, found ${found.length}`);
    const built = join(dir, found[0]!);
    copyFileSync(built, join(out, name));
    if (existsSync(`${built}.sig`)) copyFileSync(`${built}.sig`, join(out, `${name}.sig`));
  }

  // What install-linux.sh downloads: app, agent and icons.
  if (platform === "linux") {
    const tar = Bun.spawn(
      ["tar", "-czf", resolve(out, "ares-connect-linux-x86_64.tar.gz"), "-C", release, "ares-connect", "ares-connect-agent", "-C", resolve(root, APP), "icons"],
      { stderr: "inherit" },
    );
    if ((await tar.exited) !== 0) throw new Error("tar failed");
  }
}

/** Writes latest.json and SHA256SUMS over everything in `dir`. */
export function manifest(dir: string, version: string, notes: string) {
  const platforms: Record<string, { url: string; signature: string }> = {};
  for (const { target, updater } of Object.values(PLATFORMS)) {
    const file = join(dir, updater);
    const signed = existsSync(`${file}.sig`);
    if (!existsSync(file) && !signed) continue;
    // Tauri rejects the whole latest.json if one entry is incomplete.
    if (!existsSync(file) || !signed) throw new Error(`${target}: ${updater} and its .sig go together`);
    platforms[target] = { url: `${RELEASES}/download/v${version}/${updater}`, signature: readFileSync(`${file}.sig`, "utf8").trim() };
  }
  if (Object.keys(platforms).length === 0) throw new Error(`nothing to update from in ${dir}`);
  writeFileSync(join(dir, "latest.json"), JSON.stringify({ version, notes, pub_date: new Date().toISOString(), platforms }, null, 2));

  const sums = readdirSync(dir)
    .filter((file) => file !== "SHA256SUMS")
    .sort()
    .map((file) => `${createHash("sha256").update(readFileSync(join(dir, file))).digest("hex")}  ${file}\n`);
  writeFileSync(join(dir, "SHA256SUMS"), sums.join(""));
}

async function main([command, ...args]: string[]) {
  const root = join(import.meta.dir, "..");
  if (command === "check") {
    const problems = preflight(root, args[0]);
    if (problems.length) throw new Error(problems.join("\n"));
  } else if (command === "matrix") {
    const line = `matrix=${JSON.stringify(matrix(args[0] === "--test"))}\n`;
    if (process.env.GITHUB_OUTPUT) appendFileSync(process.env.GITHUB_OUTPUT, line);
    process.stdout.write(line);
  } else if (command === "collect" && args.length === 2 && args[0]! in PLATFORMS) {
    await collect(root, args[0] as Platform, args[1]!);
  } else if (command === "manifest" && args.length === 3) {
    manifest(args[0]!, args[1]!, readFileSync(args[2]!, "utf8").trim());
  } else {
    throw new Error("usage: release.ts check [TAG] | matrix [--test] | collect PLATFORM OUT | manifest DIR VERSION NOTES");
  }
}

if (import.meta.main) {
  await main(process.argv.slice(2)).catch((error: Error) => {
    console.error(error.message);
    process.exit(1);
  });
}
