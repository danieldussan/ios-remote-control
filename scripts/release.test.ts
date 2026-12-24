import { afterAll, describe, expect, test } from "bun:test";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { collect, manifest, matrix, preflight } from "./release";

const tmp = mkdtempSync(join(tmpdir(), "release-"));
afterAll(() => rmSync(tmp, { recursive: true }));

function write(path: string, text = path) {
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, text);
}

function repo(name: string, { version = "1.2.3", panel = "1.2.3", pubkey = "a-real-key" } = {}) {
  const root = join(tmp, name);
  write(join(root, "desktop/src-tauri/tauri.conf.json"), JSON.stringify({ version, plugins: { updater: { pubkey } } }));
  write(join(root, "desktop/src-tauri/Cargo.toml"), `[package]\nversion = "${version}"\n`);
  write(join(root, "rust/Cargo.toml"), `[package]\nversion = "${version}"\n`);
  write(join(root, "panel/package.json"), JSON.stringify({ version: panel }));
  return root;
}

describe("preflight", () => {
  test("a matching tag and a filled key pass", () => {
    expect(preflight(repo("ok"), "v1.2.3")).toEqual([]);
    expect(preflight(repo("ok2"))).toEqual([]);
  });
  test("a version that differs from the tag fails", () => {
    expect(preflight(repo("tag"), "v1.2.4").join()).toContain("v1.2.4");
    expect(preflight(repo("panel", { panel: "1.0.0" })).join()).toContain("panel/package.json");
  });
  test("the placeholder key fails", () => {
    expect(preflight(repo("key", { pubkey: "REPLACE_ME_UPDATER_PUBLIC_KEY" })).join()).toContain("pubkey");
  });
});

test("only the enabled platforms are built", () => {
  expect(matrix().include.map((p) => p.name)).toEqual(["linux", "windows"]);
});

test("a manual run also builds the platforms still to be tried", () => {
  expect(matrix(true).include.map((p) => p.name)).toEqual(["linux", "windows", "darwin"]);
});

test("collect gives the bundles their public names", async () => {
  const root = join(tmp, "collect");
  const release = join(root, "desktop/src-tauri/target/release");
  write(join(release, "bundle/deb/Ares Connect_1.2.3_amd64.deb"));
  write(join(release, "bundle/appimage/Ares Connect_1.2.3_amd64.AppImage"));
  write(join(release, "bundle/appimage/Ares Connect_1.2.3_amd64.AppImage.sig"));
  write(join(release, "ares-connect"));
  write(join(release, "ares-connect-agent"));
  write(join(root, "desktop/src-tauri/binaries/ares-connect-agent-x86_64-unknown-linux-gnu"));
  write(join(root, "desktop/src-tauri/icons/32x32.png"));
  const out = join(root, "out");
  await collect(root, "linux", out);
  expect(readdirSync(out).sort()).toEqual([
    "ares-connect-agent-x86_64-unknown-linux-gnu",
    "ares-connect-linux-x86_64.AppImage",
    "ares-connect-linux-x86_64.AppImage.sig",
    "ares-connect-linux-x86_64.deb",
    "ares-connect-linux-x86_64.tar.gz",
  ]);
  const list = Bun.spawnSync(["tar", "-tzf", join(out, "ares-connect-linux-x86_64.tar.gz")]).stdout.toString();
  for (const file of ["ares-connect\n", "ares-connect-agent\n", "icons/32x32.png"]) expect(list).toContain(file);
});

describe("manifest", () => {
  const built = (name: string) => {
    const dir = join(tmp, name);
    for (const f of ["ares-connect-linux-x86_64.AppImage", "ares-connect-windows-x86_64.exe", "install-mcp.sh"]) {
      write(join(dir, f));
    }
    write(join(dir, "ares-connect-linux-x86_64.AppImage.sig"), "linux-signature\n");
    write(join(dir, "ares-connect-windows-x86_64.exe.sig"), "windows-signature");
    return dir;
  };

  test("latest.json lists what was built, each url with its file", () => {
    const dir = built("manifest");
    manifest(dir, "1.2.3", "notes");
    const latest = JSON.parse(readFileSync(join(dir, "latest.json"), "utf8"));
    expect(latest.version).toBe("1.2.3");
    expect(latest.notes).toBe("notes");
    expect(Number.isNaN(Date.parse(latest.pub_date))).toBe(false);
    expect(Object.keys(latest.platforms)).toEqual(["linux-x86_64", "windows-x86_64"]);
    expect(latest.platforms["linux-x86_64"].signature).toBe("linux-signature");
    for (const { url } of Object.values<{ url: string }>(latest.platforms)) {
      expect(url).toStartWith("https://github.com/danieldussan/ares-connect-releases/releases/download/v1.2.3/");
      expect(existsSync(join(dir, url.split("/").pop()!))).toBe(true);
    }
  });

  test("SHA256SUMS covers every file but itself", () => {
    const dir = built("sums");
    manifest(dir, "1.2.3", "notes");
    const lines = readFileSync(join(dir, "SHA256SUMS"), "utf8").trim().split("\n");
    const names = lines.map((line) => line.split("  ")[1]);
    expect(names.sort()).toEqual(readdirSync(dir).filter((f) => f !== "SHA256SUMS").sort());
    const hash = createHash("sha256").update(readFileSync(join(dir, "install-mcp.sh"))).digest("hex");
    expect(lines).toContain(`${hash}  install-mcp.sh`);
  });

  test("an installer without its signature stops the release", () => {
    const dir = built("unsigned");
    rmSync(join(dir, "ares-connect-windows-x86_64.exe.sig"));
    expect(() => manifest(dir, "1.2.3", "notes")).toThrow("windows-x86_64");
  });
});
